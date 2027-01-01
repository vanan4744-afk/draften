//! Versioned `.drf` ZIP-bundle format, automatic migrations, checksum verification,
//! future-version overwrite guard, and atomic save with `.bak` backup.

use crate::limits::{check_json_depth, LimitError, SecurityLimits};
use chrono::{DateTime, Utc};
use dc_doc::{
    Document, DocumentMetadata, Layer, LayerId, PaperOrientation, PaperSize, ProjectionAngle,
    CURRENT_SCHEMA_VERSION, MIN_READER_VERSION,
};
use dc_math::{DisplayUnit, FloatingOrigin};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const APP_NAME: &str = "Draften";
pub const MANIFEST_ENTRY: &str = "manifest.json";
pub const SCENE_ENTRY: &str = "scene.json";
pub const CHECKSUMS_ENTRY: &str = "checksums.json";

#[derive(Debug, Error)]
pub enum IoError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("JSON parse/serialize error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("security limit violated: {0}")]
    Limit(#[from] LimitError),
    #[error("missing required archive entry: {0}")]
    MissingEntry(String),
    #[error("checksum mismatch for '{entry}' (expected {expected}, got {actual})")]
    ChecksumMismatch {
        entry: String,
        expected: String,
        actual: String,
    },
    #[error("unsupported legacy schema version {0} (minimum supported: 0)")]
    UnsupportedSchemaVersion(u32),
    #[error(
        "refusing to overwrite '{path}' because its schema version ({file_version}) is newer than supported ({supported_version})"
    )]
    RefuseOverwriteNewerVersion {
        path: String,
        file_version: u32,
        supported_version: u32,
    },
    #[error("atomic persist failed: {0}")]
    Persist(String),
    #[error("invalid target path: {0}")]
    InvalidPath(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub app_name: String,
    pub app_version: String,
    pub schema_version: u32,
    pub min_reader_version: u32,
    pub internal_unit: String,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
}

impl Manifest {
    pub fn for_document(doc: &Document) -> Self {
        Self {
            app_name: APP_NAME.to_owned(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            schema_version: CURRENT_SCHEMA_VERSION,
            min_reader_version: MIN_READER_VERSION,
            internal_unit: "mm".to_owned(),
            created_at: doc.metadata.created_at,
            modified_at: doc.metadata.modified_at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checksums {
    pub sha256: BTreeMap<String, String>,
}

/// Result of opening a `.drf` file.
#[derive(Debug, Clone)]
pub struct LoadedDocument {
    pub document: Document,
    pub manifest: Manifest,
    pub migrated_from_version: Option<u32>,
    /// True when the file came from a newer schema version than this build writes;
    /// callers should display a warning and keep it read-only.
    pub read_only_newer_version: bool,
}

/// Compute lowercase hex SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Legacy `schema_version = 0` scene structure used to verify automatic migration.
#[derive(Debug, Deserialize)]
struct LegacySceneV0 {
    title: String,
    #[serde(default)]
    entities: BTreeMap<dc_doc::EntityId, dc_doc::Entity>,
    #[serde(default)]
    layers: BTreeMap<LayerId, Layer>,
}

/// Migrate a parsed JSON scene payload from `from_version` up to `CURRENT_SCHEMA_VERSION`.
pub fn migrate_scene_bytes(
    from_version: u32,
    scene_bytes: &[u8],
) -> Result<(Document, Option<u32>), IoError> {
    if from_version == CURRENT_SCHEMA_VERSION {
        let doc: Document = serde_json::from_slice(scene_bytes)?;
        return Ok((doc, None));
    }

    if from_version == 0 {
        let legacy: LegacySceneV0 = serde_json::from_slice(scene_bytes)?;
        let now = Utc::now();
        let (layers, active_layer_id) = if legacy.layers.is_empty() {
            let default_id = LayerId::new();
            let mut map = BTreeMap::new();
            map.insert(default_id, Layer::default_layer(default_id));
            (map, default_id)
        } else {
            let first_id = legacy
                .layers
                .keys()
                .next()
                .copied()
                .unwrap_or_else(LayerId::new);
            (legacy.layers, first_id)
        };

        let doc = Document {
            metadata: DocumentMetadata {
                title: legacy.title,
                author: String::new(),
                schema_version: CURRENT_SCHEMA_VERSION,
                created_at: now,
                modified_at: now,
                display_unit: DisplayUnit::Mm,
                paper_size: PaperSize::A3,
                paper_orientation: PaperOrientation::Landscape,
                projection_angle: ProjectionAngle::FirstAngleIsoSni,
                layout_mode: dc_doc::LayoutMode::default(),
                paper_layout: dc_doc::PaperLayout::default(),
            },
            origin: FloatingOrigin::default(),
            active_layer_id,
            layers,
            entities: legacy.entities,
            blocks: std::collections::BTreeMap::new(),
            feature_dag: dc_doc::FeatureDag::new(),
        };
        return Ok((doc, Some(0)));
    }

    Err(IoError::UnsupportedSchemaVersion(from_version))
}

/// Encode a `Document` into a `.drf` ZIP byte buffer with SHA-256 checksums.
pub fn encode_dcore(
    doc: &Document,
    schema_version_override: Option<u32>,
) -> Result<Vec<u8>, IoError> {
    let mut manifest = Manifest::for_document(doc);
    if let Some(ver) = schema_version_override {
        manifest.schema_version = ver;
    }

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    let scene_bytes = serde_json::to_vec_pretty(doc)?;

    let mut sha_map = BTreeMap::new();
    sha_map.insert(MANIFEST_ENTRY.to_owned(), sha256_hex(&manifest_bytes));
    sha_map.insert(SCENE_ENTRY.to_owned(), sha256_hex(&scene_bytes));
    let checksums = Checksums { sha256: sha_map };
    let checksums_bytes = serde_json::to_vec_pretty(&checksums)?;

    let mut buf = Vec::new();
    {
        let mut zip = ZipWriter::new(Cursor::new(&mut buf));
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        zip.start_file(MANIFEST_ENTRY, opts)?;
        zip.write_all(&manifest_bytes)?;

        zip.start_file(SCENE_ENTRY, opts)?;
        zip.write_all(&scene_bytes)?;

        zip.start_file(CHECKSUMS_ENTRY, opts)?;
        zip.write_all(&checksums_bytes)?;

        zip.finish()?;
    }
    Ok(buf)
}

/// Read an entry safely with an explicit uncompressed byte limit (zip-bomb defense).
fn read_bounded_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    limits: SecurityLimits,
) -> Result<Vec<u8>, IoError> {
    let file = match archive.by_name(name) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => {
            return Err(IoError::MissingEntry(name.to_owned()));
        }
        Err(other) => return Err(IoError::Zip(other)),
    };

    if file.size() > limits.max_entry_uncompressed_bytes {
        return Err(LimitError::EntryTooLarge {
            entry: name.to_owned(),
            max: limits.max_entry_uncompressed_bytes,
        }
        .into());
    }

    let mut bytes = Vec::new();
    let max_read = limits.max_entry_uncompressed_bytes.saturating_add(1);
    file.take(max_read).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limits.max_entry_uncompressed_bytes {
        return Err(LimitError::EntryTooLarge {
            entry: name.to_owned(),
            max: limits.max_entry_uncompressed_bytes,
        }
        .into());
    }
    check_json_depth(&bytes, limits.max_json_depth)?;
    Ok(bytes)
}

/// Safely decode and verify a `.drf` ZIP archive from any reader.
pub fn load_dcore_from_bytes(
    bytes: &[u8],
    limits: SecurityLimits,
) -> Result<LoadedDocument, IoError> {
    if bytes.len() as u64 > limits.max_archive_bytes {
        return Err(LimitError::ArchiveTooLarge {
            actual: bytes.len() as u64,
            max: limits.max_archive_bytes,
        }
        .into());
    }

    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    if archive.len() > limits.max_archive_entries {
        return Err(LimitError::TooManyEntries {
            actual: archive.len(),
            max: limits.max_archive_entries,
        }
        .into());
    }

    let manifest_bytes = read_bounded_entry(&mut archive, MANIFEST_ENTRY, limits)?;
    let scene_bytes = read_bounded_entry(&mut archive, SCENE_ENTRY, limits)?;
    let checksums_bytes = read_bounded_entry(&mut archive, CHECKSUMS_ENTRY, limits)?;

    let checksums: Checksums = serde_json::from_slice(&checksums_bytes)?;
    verify_checksum(MANIFEST_ENTRY, &manifest_bytes, &checksums)?;
    verify_checksum(SCENE_ENTRY, &scene_bytes, &checksums)?;

    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)?;
    if manifest.schema_version > CURRENT_SCHEMA_VERSION {
        // Attempt best-effort read-only inspection only if scene still parses as compatible;
        // otherwise return UnsupportedSchemaVersion clearly.
        let doc: Document = serde_json::from_slice(&scene_bytes)
            .map_err(|_| IoError::UnsupportedSchemaVersion(manifest.schema_version))?;
        return Ok(LoadedDocument {
            document: doc,
            manifest,
            migrated_from_version: None,
            read_only_newer_version: true,
        });
    }

    let (doc, migrated_from) = migrate_scene_bytes(manifest.schema_version, &scene_bytes)?;
    if doc.entity_count() > limits.max_entities {
        return Err(LimitError::TooManyEntities {
            actual: doc.entity_count(),
            max: limits.max_entities,
        }
        .into());
    }

    Ok(LoadedDocument {
        document: doc,
        manifest,
        migrated_from_version: migrated_from,
        read_only_newer_version: false,
    })
}

fn verify_checksum(entry: &str, bytes: &[u8], checksums: &Checksums) -> Result<(), IoError> {
    let expected = checksums
        .sha256
        .get(entry)
        .ok_or_else(|| IoError::MissingEntry(format!("checksums.sha256.{entry}")))?;
    let actual = sha256_hex(bytes);
    if &actual != expected {
        return Err(IoError::ChecksumMismatch {
            entry: entry.to_owned(),
            expected: expected.clone(),
            actual,
        });
    }
    Ok(())
}

/// Peek only the `schema_version` of an existing `.drf` file on disk.
fn peek_schema_version(path: &Path, limits: SecurityLimits) -> Result<Option<u32>, IoError> {
    if !path.exists() {
        return Ok(None);
    }
    let meta = fs::metadata(path)?;
    if meta.len() > limits.max_archive_bytes {
        return Ok(None);
    }
    let file = File::open(path)?;
    let Ok(mut archive) = ZipArchive::new(file) else {
        return Ok(None);
    };
    let Ok(manifest_bytes) = read_bounded_entry(&mut archive, MANIFEST_ENTRY, limits) else {
        return Ok(None);
    };
    let Ok(manifest) = serde_json::from_slice::<Manifest>(&manifest_bytes) else {
        return Ok(None);
    };
    Ok(Some(manifest.schema_version))
}

/// Load a `.drf` file from disk with full security limits and checksum verification.
pub fn load_dcore(path: &Path, limits: SecurityLimits) -> Result<LoadedDocument, IoError> {
    let meta = fs::metadata(path)?;
    if meta.len() > limits.max_archive_bytes {
        return Err(LimitError::ArchiveTooLarge {
            actual: meta.len(),
            max: limits.max_archive_bytes,
        }
        .into());
    }
    let file = File::open(path)?;
    let mut buf = Vec::new();
    file.take(limits.max_archive_bytes.saturating_add(1))
        .read_to_end(&mut buf)?;
    load_dcore_from_bytes(&buf, limits)
}

/// Returns the `.bak` sibling backup path for a `.drf` file.
pub fn backup_path_for(target: &Path) -> PathBuf {
    let mut os = target.as_os_str().to_os_string();
    os.push(".bak");
    PathBuf::from(os)
}

/// Atomically save `doc` to `target`:
/// 1. Refuse overwriting if an existing file has a newer `schema_version`.
/// 2. Encode `.drf` bundle with SHA-256 checksums.
/// 3. Write to a temporary file inside the **same directory**, flush, and `sync_all()`.
/// 4. If `target` exists, copy it to `<target>.bak`.
/// 5. Atomically rename/persist the temp file over `target`.
pub fn save_dcore_atomic(doc: &Document, target: &Path) -> Result<PathBuf, IoError> {
    let limits = SecurityLimits::default();
    if let Some(existing_ver) = peek_schema_version(target, limits)? {
        if existing_ver > CURRENT_SCHEMA_VERSION {
            return Err(IoError::RefuseOverwriteNewerVersion {
                path: target.display().to_string(),
                file_version: existing_ver,
                supported_version: CURRENT_SCHEMA_VERSION,
            });
        }
    }

    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;

    let bytes = encode_dcore(doc, None)?;
    // Re-check integrity before committing to disk.
    let _ = load_dcore_from_bytes(&bytes, limits)?;

    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(&bytes)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;

    if target.exists() {
        let bak = backup_path_for(target);
        fs::copy(target, &bak)?;
    }

    tmp.persist(target)
        .map_err(|e| IoError::Persist(e.error.to_string()))?;
    Ok(target.to_path_buf())
}
