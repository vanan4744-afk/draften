//! Strict untrusted-input limits for Draften file parsers (`AGENTS.md` §4.6).

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LimitError {
    #[error("archive exceeds maximum allowed size ({actual} > {max} bytes)")]
    ArchiveTooLarge { actual: u64, max: u64 },
    #[error("archive entry '{entry}' exceeds maximum allowed size ({max} bytes)")]
    EntryTooLarge { entry: String, max: u64 },
    #[error("archive contains too many entries ({actual} > {max})")]
    TooManyEntries { actual: usize, max: usize },
    #[error("JSON nesting depth exceeds maximum allowed ({max})")]
    NestingTooDeep { max: usize },
    #[error("document entity count exceeds maximum allowed ({actual} > {max})")]
    TooManyEntities { actual: usize, max: usize },
}

/// Configurable hard bounds enforced when reading `.dcore` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityLimits {
    pub max_archive_bytes: u64,
    pub max_entry_uncompressed_bytes: u64,
    pub max_archive_entries: usize,
    pub max_json_depth: usize,
    pub max_entities: usize,
}

impl Default for SecurityLimits {
    fn default() -> Self {
        Self {
            max_archive_bytes: 256 * 1024 * 1024,           // 256 MiB
            max_entry_uncompressed_bytes: 64 * 1024 * 1024, // 64 MiB per JSON entry
            max_archive_entries: 64,
            max_json_depth: 64,
            max_entities: 2_000_000,
        }
    }
}

/// Fast, non-allocating UTF-8 JSON bracket depth scanner to reject deeply nested payloads
/// before invoking `serde_json`.
pub fn check_json_depth(bytes: &[u8], max_depth: usize) -> Result<(), LimitError> {
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut escape = false;

    for &b in bytes {
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' | b'[' => {
                depth = depth.saturating_add(1);
                if depth > max_depth {
                    return Err(LimitError::NestingTooDeep { max: max_depth });
                }
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    Ok(())
}
