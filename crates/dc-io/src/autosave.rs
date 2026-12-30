//! Autosave and crash-recovery helpers backed by atomic `.dcore` snapshots.

use crate::format::{load_dcore, save_dcore_atomic, IoError, LoadedDocument};
use crate::limits::SecurityLimits;
use chrono::Utc;
use dc_doc::Document;
use std::fs;
use std::path::{Path, PathBuf};

const AUTOSAVE_PREFIX: &str = "autosave_";
const AUTOSAVE_EXT: &str = "dcore";

/// Write an atomic autosave snapshot into `recovery_dir`.
pub fn write_autosave(
    doc: &Document,
    recovery_dir: &Path,
    doc_slug: &str,
) -> Result<PathBuf, IoError> {
    fs::create_dir_all(recovery_dir)?;
    let safe_slug: String = doc_slug
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let ts = Utc::now().format("%Y%m%d_%H%M%S_%3f");
    let filename = format!("{AUTOSAVE_PREFIX}{safe_slug}_{ts}.{AUTOSAVE_EXT}");
    let target = recovery_dir.join(filename);
    save_dcore_atomic(doc, &target)
}

/// List available recovery files sorted newest-first.
pub fn list_recovery_files(recovery_dir: &Path) -> Result<Vec<PathBuf>, IoError> {
    if !recovery_dir.exists() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(recovery_dir)? {
        let path = item?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with(AUTOSAVE_PREFIX) && name.ends_with(AUTOSAVE_EXT) && path.is_file() {
            entries.push(path);
        }
    }
    entries.sort_by(|a, b| b.cmp(a));
    Ok(entries)
}

/// Recover the newest valid autosave file from `recovery_dir`.
pub fn recover_latest(
    recovery_dir: &Path,
    limits: SecurityLimits,
) -> Result<Option<(PathBuf, LoadedDocument)>, IoError> {
    for path in list_recovery_files(recovery_dir)? {
        if let Ok(loaded) = load_dcore(&path, limits) {
            return Ok(Some((path, loaded)));
        }
    }
    Ok(None)
}

/// Remove autosave files after a clean save/close.
pub fn clear_autosave(recovery_dir: &Path) -> Result<usize, IoError> {
    let mut removed = 0usize;
    for path in list_recovery_files(recovery_dir)? {
        if fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}
