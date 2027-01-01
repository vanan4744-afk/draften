//! Draften versioned native file I/O (`.drf`), migrations, atomic save, and security guards.

pub mod autosave;
pub mod dwg_bridge;
pub mod dxf;
pub mod format;
pub mod limits;
pub mod pdf;
pub mod svg;

pub use autosave::{clear_autosave, list_recovery_files, recover_latest, write_autosave};
pub use dwg_bridge::{
    export_dwg_via_bridge, import_dwg_via_bridge, probe_libredwg, DwgBridgeStatus, DwgError,
};
pub use dxf::{export_dxf, import_dxf, DxfError};
pub use format::{
    backup_path_for, encode_dcore, load_dcore, load_dcore_from_bytes, migrate_scene_bytes,
    save_dcore_atomic, sha256_hex, Checksums, IoError, LoadedDocument, Manifest, APP_NAME,
    CHECKSUMS_ENTRY, MANIFEST_ENTRY, SCENE_ENTRY,
};
pub use limits::{check_json_depth, LimitError, SecurityLimits};
pub use pdf::{export_pdf, PdfError};
pub use svg::{export_svg, import_svg, validate_svg_security, SvgError};

#[cfg(test)]
mod tests {
    use super::*;
    use dc_doc::{Document, EntityId, EntityKind, RationaleNote, CURRENT_SCHEMA_VERSION};
    use dc_math::{DisplayUnit, Point2};
    use std::fs;
    use std::io::{Cursor, Write};
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn sample_doc() -> Result<Document, Box<dyn std::error::Error>> {
        let mut doc = Document::new("Bracket Rev A");
        doc.metadata.display_unit = DisplayUnit::Mm;
        let layer_id = doc.active_layer_id;
        doc.insert_entity_raw(
            EntityId::new(),
            layer_id,
            EntityKind::Line2D {
                start: Point2::new(0.0, 0.0)?,
                end: Point2::new(120.5, 45.25)?,
            },
            Some(RationaleNote {
                reason: "Clearance baut M8".to_owned(),
                standard_ref: Some("ISO 273".to_owned()),
                warn_on_change: true,
            }),
        )?;
        doc.insert_entity_raw(
            EntityId::new(),
            layer_id,
            EntityKind::Circle2D {
                center: Point2::new(60.0, 22.5)?,
                radius_mm: 4.5,
            },
            None,
        )?;
        Ok(doc)
    }

    #[test]
    fn atomic_save_roundtrip_and_backup_work() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempdir()?;
        let path = dir.path().join("project.drf");
        let doc = sample_doc()?;

        save_dcore_atomic(&doc, &path)?;
        assert!(path.exists());
        assert!(!backup_path_for(&path).exists());

        let loaded = load_dcore(&path, SecurityLimits::default())?;
        assert_eq!(loaded.document.entity_count(), 2);
        assert_eq!(loaded.manifest.app_name, "Draften");
        assert_eq!(loaded.manifest.schema_version, CURRENT_SCHEMA_VERSION);
        assert!(!loaded.read_only_newer_version);
        assert_eq!(loaded.migrated_from_version, None);

        // Second save creates .bak preserving previous version
        let mut doc2 = doc.clone();
        doc2.metadata.title = "Bracket Rev B".to_owned();
        save_dcore_atomic(&doc2, &path)?;
        assert!(backup_path_for(&path).exists());

        let loaded_new = load_dcore(&path, SecurityLimits::default())?;
        let loaded_bak = load_dcore(&backup_path_for(&path), SecurityLimits::default())?;
        assert_eq!(loaded_new.document.metadata.title, "Bracket Rev B");
        assert_eq!(loaded_bak.document.metadata.title, "Bracket Rev A");
        Ok(())
    }

    #[test]
    fn refuses_to_overwrite_newer_schema_version() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempdir()?;
        let path = dir.path().join("future.drf");
        let doc = sample_doc()?;

        let future_bytes = encode_dcore(&doc, Some(CURRENT_SCHEMA_VERSION + 5))?;
        fs::write(&path, &future_bytes)?;

        // Opening succeeds as read-only newer version
        let loaded = load_dcore(&path, SecurityLimits::default())?;
        assert!(loaded.read_only_newer_version);
        assert_eq!(loaded.manifest.schema_version, CURRENT_SCHEMA_VERSION + 5);

        // Saving over it MUST be rejected
        let err = save_dcore_atomic(&doc, &path)
            .err()
            .ok_or("expected error")?;
        assert!(matches!(err, IoError::RefuseOverwriteNewerVersion { .. }));
        Ok(())
    }

    #[test]
    fn legacy_v0_bundle_migrates_automatically_to_v1() -> Result<(), Box<dyn std::error::Error>> {
        let legacy_scene = serde_json::json!({
            "title": "Legacy Drawing v0"
        });
        let scene_bytes = serde_json::to_vec(&legacy_scene)?;
        let manifest = serde_json::json!({
            "app_name": "Draften",
            "app_version": "0.0.1",
            "schema_version": 0,
            "min_reader_version": 0,
            "internal_unit": "mm",
            "created_at": "2026-01-01T00:00:00Z",
            "modified_at": "2026-01-01T00:00:00Z"
        });
        let manifest_bytes = serde_json::to_vec(&manifest)?;
        let mut map = std::collections::BTreeMap::new();
        map.insert(MANIFEST_ENTRY.to_owned(), sha256_hex(&manifest_bytes));
        map.insert(SCENE_ENTRY.to_owned(), sha256_hex(&scene_bytes));
        let checksums_bytes = serde_json::to_vec(&Checksums { sha256: map })?;

        let mut buf = Vec::new();
        {
            let mut zip = ZipWriter::new(Cursor::new(&mut buf));
            let opts = SimpleFileOptions::default();
            zip.start_file(MANIFEST_ENTRY, opts)?;
            zip.write_all(&manifest_bytes)?;
            zip.start_file(SCENE_ENTRY, opts)?;
            zip.write_all(&scene_bytes)?;
            zip.start_file(CHECKSUMS_ENTRY, opts)?;
            zip.write_all(&checksums_bytes)?;
            zip.finish()?;
        }

        let loaded = load_dcore_from_bytes(&buf, SecurityLimits::default())?;
        assert_eq!(loaded.migrated_from_version, Some(0));
        assert_eq!(
            loaded.document.metadata.schema_version,
            CURRENT_SCHEMA_VERSION
        );
        assert_eq!(loaded.document.metadata.title, "Legacy Drawing v0");
        assert_eq!(loaded.document.layer_count(), 1);
        Ok(())
    }

    #[test]
    fn corrupt_and_tampered_inputs_fail_safely_without_panic(
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Random garbage bytes
        assert!(
            load_dcore_from_bytes(b"not a zip file at all", SecurityLimits::default()).is_err()
        );

        // Tampered JSON nesting bomb
        let deep = "[".repeat(100) + &"]".repeat(100);
        assert!(matches!(
            check_json_depth(deep.as_bytes(), 32),
            Err(LimitError::NestingTooDeep { max: 32 })
        ));

        // Archive exceeding max size
        let tiny_limits = SecurityLimits {
            max_archive_bytes: 10,
            ..SecurityLimits::default()
        };
        let doc = sample_doc()?;
        let bytes = encode_dcore(&doc, None)?;
        assert!(matches!(
            load_dcore_from_bytes(&bytes, tiny_limits),
            Err(IoError::Limit(LimitError::ArchiveTooLarge { .. }))
        ));
        Ok(())
    }

    #[test]
    fn autosave_and_recovery_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempdir()?;
        let doc = sample_doc()?;
        let saved_path = write_autosave(&doc, dir.path(), "My Part 01")?;
        assert!(saved_path.exists());

        let (rec_path, loaded) = recover_latest(dir.path(), SecurityLimits::default())?
            .ok_or("expected recovery file")?;
        assert_eq!(rec_path, saved_path);
        assert_eq!(loaded.document.entity_count(), 2);

        let cleared = clear_autosave(dir.path())?;
        assert_eq!(cleared, 1);
        assert!(list_recovery_files(dir.path())?.is_empty());
        Ok(())
    }
}
