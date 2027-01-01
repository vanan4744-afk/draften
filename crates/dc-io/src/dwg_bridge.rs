//! Optional external subprocess bridge for DWG via LibreDWG (`dwg2dxf` / `dxf2dwg`).
//!
//! Strictly license-isolated (`AGENTS.md` §5): zero GPL code is linked into Draften core.
//! Users install LibreDWG separately on their machine if they want DWG conversion.

use crate::dxf::{export_dxf, import_dxf, DxfError};
use crate::limits::SecurityLimits;
use dc_doc::Document;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tempfile::tempdir;
use thiserror::Error;

const BRIDGE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DwgBridgeStatus {
    pub available: bool,
    pub dwg2dxf_path: Option<String>,
    pub dxf2dwg_path: Option<String>,
    pub license_note: &'static str,
    pub message_id: String,
    pub message_en: String,
}

#[derive(Debug, Error)]
pub enum DwgError {
    #[error("LibreDWG external tool '{tool}' is not installed on this device. Install LibreDWG separately (optional GPL-3.0 bridge) or use DXF/SVG.")]
    ToolNotInstalled { tool: &'static str },
    #[error("DWG bridge timed out after {secs}s")]
    TimedOut { secs: u64 },
    #[error("DWG bridge failed: {0}")]
    ProcessFailed(String),
    #[error("input file exceeds allowed size limit")]
    InputTooLarge,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("DXF conversion error: {0}")]
    Dxf(#[from] DxfError),
}

fn find_on_path(bin_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{bin_name}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

/// Inspect whether optional LibreDWG CLI binaries are available on the user's machine.
pub fn probe_libredwg() -> DwgBridgeStatus {
    let dwg2dxf = find_on_path("dwg2dxf");
    let dxf2dwg = find_on_path("dxf2dwg");
    let available = dwg2dxf.is_some() || dxf2dwg.is_some();

    let (message_id, message_en) = if available {
        (
            "Bridge LibreDWG terdeteksi (proses eksternal terpisah).".to_owned(),
            "LibreDWG bridge detected (isolated external subprocess).".to_owned(),
        )
    } else {
        (
            "LibreDWG belum terpasang di perangkat ini. Impor/ekspor DWG bersifat opsional (unduh LibreDWG terpisah) — gunakan DXF/SVG/PDF yang berjalan penuh offline.".to_owned(),
            "LibreDWG is not installed on this device. DWG import/export is optional (install LibreDWG separately) — DXF/SVG/PDF work 100% offline.".to_owned(),
        )
    };

    DwgBridgeStatus {
        available,
        dwg2dxf_path: dwg2dxf.map(|p| p.display().to_string()),
        dxf2dwg_path: dxf2dwg.map(|p| p.display().to_string()),
        license_note: "LibreDWG (GPL-3.0) runs only as an optional external CLI subprocess; zero GPL code is linked into Draften core.",
        message_id,
        message_en,
    }
}

fn run_with_timeout(cmd: &mut Command, timeout: Duration) -> Result<(), DwgError> {
    let mut child = cmd.spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            return Err(DwgError::ProcessFailed(format!("exit status {status}")));
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(DwgError::TimedOut {
                secs: timeout.as_secs(),
            });
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Import a DWG file by converting it to temporary ASCII DXF via external `dwg2dxf`
/// and feeding the result through Draften's hardened `import_dxf` parser.
pub fn import_dwg_via_bridge(
    dwg_path: &Path,
    limits: SecurityLimits,
) -> Result<Document, DwgError> {
    let bin = find_on_path("dwg2dxf").ok_or(DwgError::ToolNotInstalled { tool: "dwg2dxf" })?;
    let meta = fs::metadata(dwg_path)?;
    if meta.len() > limits.max_archive_bytes {
        return Err(DwgError::InputTooLarge);
    }
    let tmp = tempdir()?;
    let out_dxf = tmp.path().join("converted.dxf");
    let mut cmd = Command::new(bin);
    cmd.arg("-o").arg(&out_dxf).arg(dwg_path);
    run_with_timeout(&mut cmd, BRIDGE_TIMEOUT)?;
    let dxf_bytes = fs::read(&out_dxf)?;
    Ok(import_dxf(&dxf_bytes, limits)?)
}

/// Export a Draften `Document` to DWG by writing temporary ASCII DXF and invoking `dxf2dwg`.
pub fn export_dwg_via_bridge(doc: &Document, target_path: &Path) -> Result<PathBuf, DwgError> {
    let bin = find_on_path("dxf2dwg").ok_or(DwgError::ToolNotInstalled { tool: "dxf2dwg" })?;
    let tmp = tempdir()?;
    let in_dxf = tmp.path().join("source.dxf");
    let out_dwg = tmp.path().join("output.dwg");
    fs::write(&in_dxf, export_dxf(doc).as_bytes())?;
    let mut cmd = Command::new(bin);
    cmd.arg("-o").arg(&out_dwg).arg(&in_dxf);
    run_with_timeout(&mut cmd, BRIDGE_TIMEOUT)?;
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(&out_dwg, target_path)?;
    Ok(target_path.to_path_buf())
}
