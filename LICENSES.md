# LICENSES.md — Daftar Dependensi, Lisensi, & Risiko Hukum Draften

> Status: **Tahap 3C-UX — 0 dependensi crate/npm baru pada build default; `Open CASCADE 7.6.3` (LGPL-2.1 + OCCT Exception) & `oneTBB` (Apache-2.0) terverifikasi lewat tautan dinamis opsional `--features occt` di Linux lokal (`12/12` tes) & job CI `occt-bridge-check`.**  
> File ini wajib diperbarui setiap kali crate, paket npm, library C++, atau bridge eksternal ditambahkan.

## 1. Kebijakan Lisensi Inti Draften
- Pendekatan pengembangan: **clean-room** (tidak menyalin kode, ikon, teks bantuan, maupun format rahasia pihak lain).
- Dependensi inti wajib permisif (**MIT / Apache-2.0 / BSD-2/3 / ISC / Zlib / MPL-2.0**) atau **LGPL dengan tautan dinamis** yang disetujui eksplisit.
- **Kode GPL/AGPL dilarang ditautkan atau disalin ke inti aplikasi** kecuali pengguna secara eksplisit setuju aplikasi ikut GPL/AGPL.

## 2. Dependensi Inti yang Direncanakan & Dipakai

| Komponen | Lisensi (Target/Umum) | Penggunaan | Status / Catatan Risiko |
|---|---|---|---|
| **Rust Cargo crates (Tahap 1A)** — `serde 1.0.230`, `serde_json 1.0.157`, `thiserror 2.0.27`, `uuid 1.30.0`, `sha2 0.10.9`, `zip 2.6.1`, `chrono 0.4.46`, `tempfile 3.27.0` | MIT / Apache-2.0 (`zip`: MIT) | Inti dokumen, Command Bus, atomic save, checksum | Aktif & terkompilasi di Tahap 1A (verifikasi otomatis lanjutan via `cargo-deny` di CI Tahap 1C). |
| **wgpu `24.0.5`** (optional feature `native-wgpu` di `dc-render`) | MIT / Apache-2.0 | Renderer GPU (Vulkan, Metal, DirectX 12) | Terkompilasi di Tahap 1C (`cargo check -p dc-render --features native-wgpu`). |
| **Tauri v2** (`apps/desktop/src-tauri`) | MIT / Apache-2.0 | Shell desktop & Android WebView | Scaffold & IPC selesai di Tahap 1C; build desktop `v0.2.0`–`v0.2.2` sukses di CI Linux/Windows/macOS x64 & arm64. |
| **tauri-plugin-dialog `2`** (`apps/desktop/src-tauri`) | MIT / Apache-2.0 | Dialog file OS native (Open/Save `.drf`, Import/Export DXF/SVG/PDF/DWG) | Ditambahkan di hotfix `v0.2.1` (menghapus semua path hardcoded). |
| **`@tauri-apps/api 2.13.0` & `@tauri-apps/plugin-dialog 2.9.0`** (`apps/desktop`) | MIT / Apache-2.0 | IPC `invoke`, event `listen`, & dialog `open`/`save` langsung via `window.__TAURI_INTERNALS__` | Ditambahkan di hotfix `v0.2.2` (`npm audit`: 0 vulnerabilities). |
| **TypeScript `^5.7.2` / Vite `6.4.6`** (devDependencies `apps/desktop`) | Apache-2.0 / MIT | Build & UI shell Tahap 1B (tanpa runtime JS eksternal) | Aktif di Tahap 1B (`npm audit`: 0 vulnerabilities). |
| **dc-solver, dc-render & dc-server** (internal workspace crates) | — | Solver constraint 2D `f64` clean-room, ekstraksi RTE `f32`/`DRFM` biner, & bridge HTTP/JSON `std::net` lokal | Aktif di Tahap 1B–3C-1; **0 dependensi crate eksternal baru**. |
| **Open CASCADE Technology (OCCT `7.6.3`) + oneTBB** | **LGPL-2.1 + OCCT Exception** (`libtbb`: Apache-2.0) | Kernel geometri B-Rep 3D (`native/occt-bridge` via `crates/dc-kernel-ffi --features occt`) | **Teruji nyata di Tahap 3C-1 (Linux lokal & job CI `occt-bridge-check`) lewat tautan dinamis (`libdraften_occt_bridge.so` → `libTK*.so`).** Build default tetap bebas OCCT. Saat mendistribusikan installer yang mem-bundel OCCT, wajib tautan dinamis (`.dll`/`.so`/`.dylib`) + teks LGPL-2.1 & instruksi relink. Android fase awal memakai fallback analitik/CSG murni Rust. |
| **Python (embedding opsional / subprocess)** | PSF License | Skrip, plugin, & otomasi pengguna | Tahap 3D; jalankan dengan sandbox izin eksplisit & batas waktu/memori. |
| **Draften Code-CAD DSL (rencana)** | Clean-room internal | Pemodelan berbasis kode parametrik | Tahap 3D; **clean-room 100%** (hanya mengacu konsep skrip parametrik umum, dilarang menyalin kode/grammar GPL OpenSCAD). |
| **OS Keychain crate** (mis. `keyring`) | MIT / Apache-2.0 | Penyimpanan aman API key AI opsional | Tahap 9; tanpa hardcode secret. |

## 3. Bridge Proses Eksternal Opsional (Isolasi Lisensi — Bagian 7F)

> Disetujui pengguna (2026-12-30): diunduh terpisah oleh pengguna, tidak dibundel diam-diam ke dalam inti. Catatan hukum: komunikasi lewat proses terpisah (CLI/file) **mengurangi risiko** penularan lisensi, tetapi bukan jaminan mutlak di semua yurisdiksi.

| Fitur Berat | Kandidat Tool Gratis | Lisensi | Risiko / Batasan / Status |
|---|---|---|---|
| **DWG** (format berpemilik) | **LibreDWG** | **GPL-3.0** | Disetujui sebagai bridge opsional; dukungan versi DWG terbaru tidak selalu 100% penuh. Alternatif: **ODA File Converter** (gratis tetapi **freeware tertutup**, butuh persetujuan terpisah). |
| **FEA / Termal** | **CalculiX** | **GPL-2.0** | Disetujui sebagai bridge opsional. Tidak tersedia sebagai biner eksternal standar di Android. |
| **CFD** | **OpenFOAM** | **GPL-3.0** | Disetujui sebagai bridge opsional; kebutuhan RAM/disk tinggi. Tidak tersedia di Android native. |
| **Slicing 3D** | **PrusaSlicer** / **CuraEngine** | **AGPL-3.0** | Disetujui sebagai bridge opsional. Perhatikan kewajiban AGPL jika dijalankan sebagai layanan jaringan. |
| **Render Sinematik** | **Blender** | **GPL-2.0+** | Disetujui sebagai bridge opsional. Tidak tersedia di Android native. |

## 4. Proyek Referensi yang **DILARANG** Disalin Kodenya (Risiko GPL)
- **LibreCAD** (GPL-2.0) — hanya acuan fungsional.
- **OpenSCAD** (GPL-2.0) — hanya acuan konsep pemodelan berbasis kode.
- **MendyCAD** / **FreeCAD** (LGPL/GPL komponen terkait) — tidak boleh menyalin kode GPL.

## 5. Potensi Risiko Paten, Format, & Merek Dagang
1. **Format DWG**: format biner berpemilik dengan sejarah perlindungan merek dagang; hindari menyebut merek pihak lain sebagai nama produk/fitur dan cantumkan batasan kompatibilitas secara jujur.
2. **Merek dagang nama kerja `Draften`** (sebelumnya `DraftCore`, diganti karena bentrok dengan layanan komersial aktif `https://draftcore.ai/`): pencarian web awal (`"Draften" CAD trademark software`, 2026-12-30) tidak menampilkan konflik CAD langsung, namun **wajib dilakukan pengecekan resmi merek dagang di DJKI Indonesia, USPTO, dan EUIPO** sebelum rilis publik.
3. **Standar teknik (ISO, DIN, ANSI, JIS, SNI)**: tidak boleh menyalin isi teks standar berhak cipta ke dalam aplikasi; hanya implementasikan tabel dimensi publik/parameter umum yang sah dan cantumkan rujukan nomor standar.
4. **Sertifikat penandatanganan kode**: installer Windows/macOS tanpa sertifikat berbayar tetap gratis tetapi memicu peringatan OS; APK Android menggunakan keystore self-signed gratis milik pengguna.
