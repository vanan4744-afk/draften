//! Regression guard: forbids hardcoded local user paths (`/home/` or `C:\`)
//! anywhere inside `apps/desktop/src/` so packaged installers stay portable.

use std::fs;
use std::path::{Path, PathBuf};

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), std::io::Error> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn desktop_src_contains_no_hardcoded_home_or_windows_drive_paths(
) -> Result<(), Box<dyn std::error::Error>> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src_dir = manifest_dir.join("../../apps/desktop/src");
    assert!(
        src_dir.is_dir(),
        "expected frontend src dir at {}",
        src_dir.display()
    );

    let mut files = Vec::new();
    collect_files(&src_dir, &mut files)?;
    assert!(
        !files.is_empty(),
        "expected source files in apps/desktop/src"
    );

    let mut violations = Vec::new();
    for file in files {
        let content = fs::read_to_string(&file)?;
        for (idx, line) in content.lines().enumerate() {
            let lower = line.to_ascii_lowercase();
            if lower.contains("/home/") || lower.contains("c:\\") {
                violations.push(format!("{}:{}: {}", file.display(), idx + 1, line.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Hardcoded OS paths found in apps/desktop/src:\n{}",
        violations.join("\n")
    );
    Ok(())
}
