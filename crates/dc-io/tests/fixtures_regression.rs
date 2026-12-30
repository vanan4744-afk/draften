use dc_doc::CURRENT_SCHEMA_VERSION;
use dc_io::{load_dcore, SecurityLimits};
use std::path::Path;

#[test]
fn committed_v0_and_v1_fixtures_load_and_migrate_cleanly() -> Result<(), Box<dyn std::error::Error>>
{
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixtures_dir = manifest_dir.join("../../tests/fixtures");

    let v0 = load_dcore(
        &fixtures_dir.join("sample_v0.dcore"),
        SecurityLimits::default(),
    )?;
    assert_eq!(v0.migrated_from_version, Some(0));
    assert_eq!(v0.document.metadata.schema_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(v0.document.metadata.title, "Fixture Legacy Drawing v0");
    assert_eq!(v0.document.layer_count(), 1);

    let v1 = load_dcore(
        &fixtures_dir.join("sample_v1.dcore"),
        SecurityLimits::default(),
    )?;
    assert_eq!(v1.migrated_from_version, None);
    assert!(!v1.read_only_newer_version);
    assert_eq!(v1.manifest.app_name, "Draften");
    assert_eq!(v1.document.entity_count(), 2);
    assert_eq!(v1.document.metadata.title, "Fixture Canonical Drawing v1");
    Ok(())
}
