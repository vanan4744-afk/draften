//! Optional build script linking `libdraften_occt_bridge` dynamically ONLY when
//! `--features occt` is active (`AGENTS.md` §4.7). Default builds remain 100% pure Rust.

fn main() {
    println!("cargo:rerun-if-env-changed=DRAFTEN_OCCT_BRIDGE_LIB_DIR");
    if std::env::var_os("CARGO_FEATURE_OCCT").is_none() {
        return;
    }
    if let Ok(dir) = std::env::var("DRAFTEN_OCCT_BRIDGE_LIB_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            println!("cargo:rustc-link-search=native={trimmed}");
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            println!("cargo:rustc-link-arg=-Wl,-rpath,{trimmed}");
        }
    }
    println!("cargo:rustc-link-lib=dylib=draften_occt_bridge");
}
