# AGENTS.md — Aturan Wajib Proyek Draften

Setiap agen dan sesi pengembangan **wajib** mematuhi seluruh aturan berikut tanpa pengecualian.

## 1. Manajemen Konteks (Wajib)
- Di **awal setiap sesi, tahap, dan subtahap**, baca ulang `PLAN.md`, `FEATURE_MATRIX.md`, dan `AGENTS.md`.
- Di **akhir setiap tahap/subtahap**, perbarui ketiganya: status fitur, keputusan arsitektur & alasannya, bukti uji, dan batasan yang tersisa.
- Jika instruksi baru bertentangan dengan dokumen ini, **tanyakan kepada pengguna** sebelum bertindak.

## 2. Kejujuran & Kualitas Kode
- **Dilarang** membuat tombol palsu, data tiruan/mock sebagai hasil jadi, atau fungsi kosong lalu menandainya `selesai`/`teruji`.
- **Dilarang** menurunkan target performa (Bagian 7D) atau menghapus fitur dari `FEATURE_MATRIX.md` tanpa persetujuan pengguna.
- Jika suatu build, tes, atau pengujian platform gagal/tidak tersedia (mis. perangkat macOS/Windows/Android fisik), **katakan terus terang**.
- Tulis kode modular, ringkas, tanpa duplikasi, dan ubah hanya bagian yang diperlukan.

## 3. Disiplin Tahapan & Gerbang Persetujuan
- Jangan lanjut ke tahap atau subtahap berikutnya sebelum:
  1. Build lolos.
  2. Semua tes otomatis (termasuk tes regresi tahap sebelumnya) lolos.
  3. UI diuji secara nyata (dan screenshot/bukti disertakan bila relevan).
  4. Laporan ringkas disampaikan: fitur selesai, bukti tes & screenshot, platform yang benar-benar diuji, dan batasan tersisa.
  5. **Pengguna memberi persetujuan eksplisit.**

## 4. Invarian Arsitektur Wajib
1. **Presisi `f64`:** semua geometri, koordinat, dan perhitungan inti memakai `f64`. `f32` hanya untuk data tampilan GPU setelah dikurangi floating origin offset.
2. **Satu Satuan Internal:** milimeter (`mm`). Tampilan bebas dikonversi (`mm/cm/m/in/ft`) tanpa memodifikasi geometri.
3. **Toleransi Terpusat:** semua konstanta toleransi didefinisikan hanya di `crates/dc-math/src/tolerance.rs`.
4. **Unified Command Bus:** **semua** mutasi dokumen (UI, CLI, macro, skrip Python, plugin, AI) wajib lewat `CommandBus::execute`. Tidak boleh ada jalan pintas.
5. **Format Native `.drf`:** selalu berversi, migrasi otomatis dari versi lama, simpan contoh file setiap versi di `tests/fixtures/`, tolak menimpa versi lebih baru, dan wajib **atomic save** + backup/autosave.
6. **Keamanan File:** semua file luar & plugin dianggap tidak tepercaya. Dilarang `unwrap()`/`panic!` pada parser input luar. Wajib validasi batas ukuran, kedalaman, memori, dan waktu; SVG bebas skrip/resource luar.
7. **Isolasi Kernel 3D (`GeometryKernel`):** mulai Tahap 3, semua operasi B-Rep/solid 3D wajib dipisahkan di balik trait `GeometryKernel` (`crates/dc-kernel-ffi`). Crate inti Rust tetap mempertahankan `unsafe_code = "forbid"` (kode `unsafe` FFI hanya boleh berada di `dc-kernel-ffi`), dan build default wajib tetap ringan tanpa ketergantungan wajib ke OCCT (OCCT ditautkan dinamis di balik feature flag, dengan fallback Android yang jujur).
8. **Constraint Solver 2D Clean-Room (`crates/dc-solver`):** solver sketsa 2D geometrik & dimensional wajib ditulis clean-room di `crates/dc-solver` memakai `f64` dan bebas kode GPL/AGPL.
9. **Persistent Topological Naming (`TopoRef` + `BRepTools_History`):** sebelum fitur solid 3D parametrik pertama diterapkan, wajib tersedia sistem penamaan topologi persisten berbasis `TopoRef` dan `BRepTools_History` agar referensi tepi/muka tidak rusak saat dimensi diubah.
10. **Document DAG dengan *Incremental Recomputation*:** pohon fitur dan dependensi di `dc-doc` wajib direpresentasikan sebagai *Directed Acyclic Graph* (DAG) dengan evaluasi ulang inkremental (hanya menghitung ulang node terdampak).
11. **Keamanan FFI C++ (`try/catch` + `BRepCheck_Analyzer`):** seluruh batas `extern "C"` pada `native/occt-bridge` wajib membungkus eksekusi dalam `try/catch` (dilarang exception melintasi FFI) dan memvalidasi hasil B-Rep dengan `BRepCheck_Analyzer`.
12. **Jalur Mesh 3D Biner (*Zero-JSON*) & GPU Nyata:** data tessellation/mesh 3D dari inti Rust ke renderer desktop wajib memakai buffer biner (*zero-JSON*), dan build desktop wajib mengaktifkan renderer GPU nyata (`wgpu`), bukan hanya fallback Canvas 2D.
13. **Golden Geometry Regression Tests:** setiap fitur 3D inti wajib disertai tes regresi geometri acuan (*golden tests*) yang memverifikasi volume, luas permukaan, sifat *manifold*, dan ketahanan terhadap uji edit dimensi 3× berturut-turut.

## 5. Orisinalitas, Lisensi & Biaya Gratis
- **Clean-room total:** jangan menyalin kode, ikon, gambar, teks bantuan, format rahasia, atau desain khas produk pihak lain.
- **Jangan memasukkan kode GPL/AGPL** (mis. LibreCAD, OpenSCAD, MendyCAD, LibreDWG, CalculiX, OpenFOAM, PrusaSlicer, Blender) ke inti aplikasi tanpa persetujuan tertulis pengguna. Tool tersebut hanya boleh dipakai lewat bridge proses eksternal opsional.
- Catat setiap dependensi baru dan lisensinya di `LICENSES.md`.
- Utamakan alat/library/layanan gratis; minta persetujuan sebelum memakai apa pun yang berbayar.

## 6. Aturan AI (Opsional)
- Seluruh fungsi CAD inti harus tetap berjalan 100% tanpa AI.
- AI hanya satu tab (`AI`) di ribbon. Tanpa key/koneksi, tampilkan `"Hubungkan AI untuk memakai fitur ini"`.
- Nama model tidak boleh di-hardcode; diambil dari pengaturan.
- API key hanya disimpan di keychain OS — **tidak pernah** ditulis ke log, source code, atau file proyek `.drf`.
- Selalu minta persetujuan pengguna sebelum mengirim data/foto ke internet, selalu tampilkan pratinjau sebelum mengubah model, dan semua aksi AI harus bisa di-undo lewat Command Bus.

## 7. Standar UI & Ikon
- Ikuti tata letak & suasana default dari gambar referensi pengguna (clean-room).
- Warna ribbon, area grafik, grid, panel, teks, dan highlight harus selalu berupa token terpisah.
- Ikon orisinal: maksimal **5 warna semantik**, hanya 2–4 tool utama per panel yang berwarna, sisanya netral monokrom, dan bisa dimatikan pengguna.
- Sediakan Bahasa Indonesia (default) dan English untuk semua string UI baru.

## 8. GitHub Actions & Release
- Kunci versi setiap action (SHA atau tag immutable) dan pakai izin (`permissions`) minimum.
- Release hanya dibuat dari tag `v*` / `workflow_dispatch` setelah seluruh tes lolos, sebagai draft terlebih dahulu, lengkap dengan checksum SHA-256.
- Jangan pernah menyimpan keystore, sertifikat, atau API secret di repositori.
- Repositori resmi: `vanan4744-afk/draften` (telah diganti nama dari `-DraftCore` pada 2027-01-01; folder lokal VM tetap `/home/antigravity/vanan4744-afk/-DraftCore` sampai environment di-clone ulang).
