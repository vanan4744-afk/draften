# Fuzzing & Corrupt-File Corpus — Draften

## Sudah aktif & berjalan otomatis di CI
- `crates/dc-io/tests/corrupt_corpus.rs`:
  - 12 skenario korpus file rusak & serangan batas (`empty`, `random garbage`, `truncated ZIP`, `missing entry`, `SHA-256 tamper`, `JSON nesting bomb`, `invalid UTF-8`, `>64 entry bomb`, `path traversal`, `future schema v99`, `max_entities`, `max_entry_uncompressed_bytes`).
  - Fuzzer mutasi deterministik **1.000 iterasi** (bit-flip, truncation, splice, overwrite) berbasis `sample_v1.drf`.

Jalankan lokal:
```bash
cargo test -p dc-io --test corrupt_corpus
```

## Perluasan Tahap 2+ (`cargo-fuzz` / libFuzzer)
Saat parser eksternal baru ditambahkan (DXF, SVG, PDF, STEP/IGES), tambahkan fuzz target `cargo-fuzz` (nightly Rust) di folder ini dan jalankan pada corpus di `tests/fixtures/`.
