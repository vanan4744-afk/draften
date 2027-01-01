//! Corrupt-file security corpus & deterministic mutation fuzzing for `.drf` parser.
//!
//! Mandatory invariant (`AGENTS.md` §4.6): ALL untrusted/corrupted inputs MUST
//! fail cleanly with `Err(...)`, NEVER panic or crash.

use dc_doc::{Document, CURRENT_SCHEMA_VERSION};
use dc_io::{
    encode_dcore, load_dcore_from_bytes, sha256_hex, Checksums, IoError, LimitError,
    SecurityLimits, CHECKSUMS_ENTRY, MANIFEST_ENTRY, SCENE_ENTRY,
};
use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn build_zip(entries: &[(&str, &[u8])]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut buf = Vec::new();
    {
        let mut zip = ZipWriter::new(Cursor::new(&mut buf));
        let opts = SimpleFileOptions::default();
        for (name, data) in entries {
            zip.start_file(*name, opts)?;
            zip.write_all(data)?;
        }
        zip.finish()?;
    }
    Ok(buf)
}

#[test]
fn corrupt_corpus_rejects_every_malformed_bundle_cleanly() -> Result<(), Box<dyn std::error::Error>>
{
    let limits = SecurityLimits::default();

    // 1. Empty payload
    assert!(load_dcore_from_bytes(b"", limits).is_err());

    // 2. Random non-ZIP bytes
    assert!(load_dcore_from_bytes(b"\x00\xffPK\x03\x04corrupted!", limits).is_err());

    // 3. Valid fixture truncated at multiple offsets
    let fixture_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/sample_v1.drf");
    let valid_bytes = std::fs::read(fixture_path)?;
    for cut in [
        1,
        16,
        valid_bytes.len() / 3,
        valid_bytes.len() / 2,
        valid_bytes.len() - 4,
    ] {
        assert!(load_dcore_from_bytes(&valid_bytes[..cut], limits).is_err());
    }

    // 4. Missing required entries
    let only_manifest = build_zip(&[(MANIFEST_ENTRY, b"{}")])?;
    assert!(matches!(
        load_dcore_from_bytes(&only_manifest, limits),
        Err(IoError::MissingEntry(_))
    ));

    // 5. Checksum mismatch (tampered scene)
    let doc = Document::new("Tamper Target");
    let manifest_bytes = serde_json::to_vec(&dc_io::Manifest::for_document(&doc))?;
    let real_scene = serde_json::to_vec(&doc)?;
    let mut tampered_scene = real_scene.clone();
    if let Some(last) = tampered_scene.last_mut() {
        *last = b' ';
    }
    let mut sha = BTreeMap::new();
    sha.insert(MANIFEST_ENTRY.to_owned(), sha256_hex(&manifest_bytes));
    sha.insert(SCENE_ENTRY.to_owned(), sha256_hex(&real_scene));
    let checksums_bytes = serde_json::to_vec(&Checksums { sha256: sha })?;
    let tampered_zip = build_zip(&[
        (MANIFEST_ENTRY, &manifest_bytes),
        (SCENE_ENTRY, &tampered_scene),
        (CHECKSUMS_ENTRY, &checksums_bytes),
    ])?;
    assert!(matches!(
        load_dcore_from_bytes(&tampered_zip, limits),
        Err(IoError::ChecksumMismatch { .. })
    ));

    // 6. Deep JSON nesting bomb inside ZIP
    let bomb = ("[".repeat(120) + &"]".repeat(120)).into_bytes();
    let bomb_zip = build_zip(&[
        (MANIFEST_ENTRY, &bomb),
        (SCENE_ENTRY, b"{}"),
        (CHECKSUMS_ENTRY, b"{}"),
    ])?;
    assert!(matches!(
        load_dcore_from_bytes(&bomb_zip, limits),
        Err(IoError::Limit(LimitError::NestingTooDeep { .. }))
    ));

    // 7. Invalid UTF-8 scene JSON with valid checksum
    let bad_utf8: &[u8] = &[0xff, 0xfe, 0x80, 0x00];
    let mut sha_utf8 = BTreeMap::new();
    sha_utf8.insert(MANIFEST_ENTRY.to_owned(), sha256_hex(&manifest_bytes));
    sha_utf8.insert(SCENE_ENTRY.to_owned(), sha256_hex(bad_utf8));
    let chk_utf8 = serde_json::to_vec(&Checksums { sha256: sha_utf8 })?;
    let utf8_zip = build_zip(&[
        (MANIFEST_ENTRY, &manifest_bytes),
        (SCENE_ENTRY, bad_utf8),
        (CHECKSUMS_ENTRY, &chk_utf8),
    ])?;
    assert!(load_dcore_from_bytes(&utf8_zip, limits).is_err());

    // 8. Too many ZIP entries bomb (> 64)
    let mut owned_names = Vec::new();
    for i in 0..70 {
        owned_names.push(format!("junk_{i}.txt"));
    }
    let refs: Vec<(&str, &[u8])> = owned_names
        .iter()
        .map(|s| (s.as_str(), b"x".as_slice()))
        .collect();
    let many_zip = build_zip(&refs)?;
    assert!(matches!(
        load_dcore_from_bytes(&many_zip, limits),
        Err(IoError::Limit(LimitError::TooManyEntries { .. }))
    ));

    // 9. Path-traversal entry name (cannot be written outside; rejected as missing manifest)
    let trav_zip = build_zip(&[("../../etc/passwd", b"nope")])?;
    assert!(load_dcore_from_bytes(&trav_zip, limits).is_err());

    // 10. Unsupported future schema with incompatible payload fails safely
    let mut future_manifest = dc_io::Manifest::for_document(&doc);
    future_manifest.schema_version = CURRENT_SCHEMA_VERSION + 99;
    let fm_bytes = serde_json::to_vec(&future_manifest)?;
    let bad_future_scene = b"{\"future_incompatible\":true}";
    let mut sha_f = BTreeMap::new();
    sha_f.insert(MANIFEST_ENTRY.to_owned(), sha256_hex(&fm_bytes));
    sha_f.insert(SCENE_ENTRY.to_owned(), sha256_hex(bad_future_scene));
    let chk_f = serde_json::to_vec(&Checksums { sha256: sha_f })?;
    let future_zip = build_zip(&[
        (MANIFEST_ENTRY, &fm_bytes),
        (SCENE_ENTRY, bad_future_scene),
        (CHECKSUMS_ENTRY, &chk_f),
    ])?;
    assert!(matches!(
        load_dcore_from_bytes(&future_zip, limits),
        Err(IoError::UnsupportedSchemaVersion(_))
    ));

    // 11. Valid archive exceeding custom max_entities limit
    let tiny_entity_limit = SecurityLimits {
        max_entities: 1,
        ..limits
    };
    assert!(matches!(
        load_dcore_from_bytes(&valid_bytes, tiny_entity_limit),
        Err(IoError::Limit(LimitError::TooManyEntities { .. }))
    ));

    // 12. Oversized uncompressed entry check
    let tiny_entry_limit = SecurityLimits {
        max_entry_uncompressed_bytes: 32,
        ..limits
    };
    let big_bytes = encode_dcore(&doc, None)?;
    assert!(matches!(
        load_dcore_from_bytes(&big_bytes, tiny_entry_limit),
        Err(IoError::Limit(LimitError::EntryTooLarge { .. }))
    ));

    Ok(())
}

/// Deterministic PRNG (xorshift64) so mutation fuzzing is 100% reproducible in CI.
struct XorShift64(u64);
impl XorShift64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

#[test]
fn deterministic_mutation_fuzz_1000_iterations_never_panics(
) -> Result<(), Box<dyn std::error::Error>> {
    let fixture_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/sample_v1.drf");
    let seed_bytes = std::fs::read(fixture_path)?;
    let limits = SecurityLimits::default();
    let mut rng = XorShift64(0xD4AF_7E41_5EED_0001);

    for _ in 0..1_000 {
        let mut mutated = seed_bytes.clone();
        let op = rng.next_u64() % 4;
        match op {
            0 => {
                // Bit flip at random offset
                let idx = (rng.next_u64() as usize) % mutated.len();
                let bit = 1u8 << (rng.next_u64() % 8);
                mutated[idx] ^= bit;
            }
            1 => {
                // Random truncation
                let new_len = (rng.next_u64() as usize) % mutated.len();
                mutated.truncate(new_len);
            }
            2 => {
                // Random byte splice
                let idx = (rng.next_u64() as usize) % mutated.len();
                let byte = (rng.next_u64() & 0xff) as u8;
                mutated.insert(idx, byte);
            }
            _ => {
                // Multi-byte overwrite
                let start = (rng.next_u64() as usize) % mutated.len();
                let count = ((rng.next_u64() % 12) + 1) as usize;
                for offset in 0..count {
                    let pos = (start + offset) % mutated.len();
                    mutated[pos] = (rng.next_u64() & 0xff) as u8;
                }
            }
        }
        // We accept either Ok (rare benign metadata byte) or Err, NEVER a panic!
        let _ = load_dcore_from_bytes(&mutated, limits);
    }
    Ok(())
}
