//! Generates permanent regression fixture files under `tests/fixtures/`.
//! Run with: `cargo run -p dc-io --example gen_fixtures`

use dc_doc::{Document, EntityId, EntityKind, RationaleNote};
use dc_io::{encode_dcore, sha256_hex, Checksums, CHECKSUMS_ENTRY, MANIFEST_ENTRY, SCENE_ENTRY};
use dc_math::Point2;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let fixtures_dir = Path::new("tests/fixtures");
    fs::create_dir_all(fixtures_dir)?;

    // Fixture 1: Legacy v0 bundle (for permanent v0 -> v1 migration testing)
    let v0_scene = serde_json::json!({
        "title": "Fixture Legacy Drawing v0"
    });
    let scene_bytes = serde_json::to_vec_pretty(&v0_scene)?;
    let v0_manifest = serde_json::json!({
        "app_name": "Draften",
        "app_version": "0.0.1",
        "schema_version": 0,
        "min_reader_version": 0,
        "internal_unit": "mm",
        "created_at": "2026-01-01T00:00:00Z",
        "modified_at": "2026-01-01T00:00:00Z"
    });
    let manifest_bytes = serde_json::to_vec_pretty(&v0_manifest)?;
    let mut sha = BTreeMap::new();
    sha.insert(MANIFEST_ENTRY.to_owned(), sha256_hex(&manifest_bytes));
    sha.insert(SCENE_ENTRY.to_owned(), sha256_hex(&scene_bytes));
    let checksums_bytes = serde_json::to_vec_pretty(&Checksums { sha256: sha })?;

    let mut v0_buf = Vec::new();
    {
        let mut zip = ZipWriter::new(Cursor::new(&mut v0_buf));
        let opts = SimpleFileOptions::default();
        zip.start_file(MANIFEST_ENTRY, opts)?;
        zip.write_all(&manifest_bytes)?;
        zip.start_file(SCENE_ENTRY, opts)?;
        zip.write_all(&scene_bytes)?;
        zip.start_file(CHECKSUMS_ENTRY, opts)?;
        zip.write_all(&checksums_bytes)?;
        zip.finish()?;
    }
    fs::write(fixtures_dir.join("sample_v0.dcore"), v0_buf)?;

    // Fixture 2: Canonical v1 bundle (for permanent backwards-compatibility testing)
    let mut doc = Document::new("Fixture Canonical Drawing v1");
    let layer_id = doc.active_layer_id;
    doc.insert_entity_raw(
        EntityId::new(),
        layer_id,
        EntityKind::Line2D {
            start: Point2::new(0.0, 0.0)?,
            end: Point2::new(100.0, 50.0)?,
        },
        Some(RationaleNote {
            reason: "Datum dasar pelat".to_owned(),
            standard_ref: Some("SNI ISO 128".to_owned()),
            warn_on_change: true,
        }),
    )?;
    doc.insert_entity_raw(
        EntityId::new(),
        layer_id,
        EntityKind::Circle2D {
            center: Point2::new(50.0, 25.0)?,
            radius_mm: 8.5,
        },
        None,
    )?;
    let v1_bytes = encode_dcore(&doc, None)?;
    fs::write(fixtures_dir.join("sample_v1.dcore"), v1_bytes)?;

    println!("Generated tests/fixtures/sample_v0.dcore and sample_v1.dcore");
    Ok(())
}
