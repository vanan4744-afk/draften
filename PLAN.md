# PLAN.md — Arsitektur & Rencana Pengembangan Draften

> Status: **Rilis `v0.3.0` — Tahap 3A–3C-1 (CI `53226193970` hijau 4/4 job incl. `occt-bridge-check`) & Tahap 3C-UX (Mesin Papan Gambar `0.001×–10.000×`, 3 Profil Ruang Kerja, DAG Rollback/Suppress & WebGL2 Studio 3D) selesai & teruji lokal (61 tes workspace + 12 tes OCCT 7.6.3 asli + Playwright E2E 6 screenshot) — Menerbitkan Draft Release `v0.3.0` untuk uji fisik desktop.**  
> Tanggal penyusunan: 2026-12-30  
> Repositori: `vanan4744-afk/draften` (visibilitas: `PUBLIC`, GitHub Releases gratis tersedia; diganti nama dari `-DraftCore` pada 2027-01-01).

---

## 1. Nama Aplikasi, Peringatan Merek Dagang, & Usulan Alternatif

Nama kerja aplikasi resmi diganti dari `DraftCore` menjadi **`Draften`** (2026-12-30) agar tidak bentrok dengan layanan komersial `https://draftcore.ai/`.

> **Peringatan merek dagang (tetap berlaku):** Meskipun pencarian web awal (`"Draften" CAD trademark software`) tidak menemukan benturan langsung, tetap wajib mengecek merek dagang resmi (DJKI Indonesia, USPTO, EUIPO) sebelum rilis publik. Nama ekstensi file native tetap `.drf` (terverifikasi di `AGENTS.md`).

Alternatif cadangan sebelumnya yang terdokumentasi: **GarisInti**, **SkemaLab**, **Konstrak**, **VectorGrid**, **FormaCore**.

---

## 2. Analisis Tampilan Default (Berdasarkan Gambar Referensi Pengguna)

Dari gambar UI default yang dilampirkan (`photo-20261230-213307-q7ac41.jpg`), berikut konsep umum tata letak & suasana warna yang diadaptasi secara **clean-room** (tanpa menyalin ikon, nama, font berlisensi, atau desain khas produk pihak lain):

| Elemen | Karakter Visual & Tata Letak Default | Nilai Warna Awal (Dapat Diubah Terpisah) |
|---|---|---|
| **Top Bar / Header** | Bilah atas tipis gelap dengan tombol Undo/Redo, kotak `"Search command"`, dropdown `"Workspace: 3D Modeling"`, dan kontrol jendela (`−`, `□`, `×`). | `#3A3A3C` (teks/ikon `#E5E5EA`, input `#4A4A4E`, dropdown `#FFFFFF`/`#1C1C1E`) |
| **Ribbon Strip** | Bilah horizontal terang bersih di bawah header untuk tab & panel tool (saat kosong tetap minimalis/tenang). | `#F3F3F3` (garis pembatas `#D1D1D6`) |
| **Bingkai Dock Samping** | Margin/panel kiri-kanan abu-abu netral terang yang dapat dibuka/tutup (properti, pohon fitur, layer). | Frame `#D6D6D8`, permukaan panel `#F0F0F2` |
| **Area Grafik (Viewport)** | Kanvas tengah terang **putih gading / krem lembut** bergaya kertas gambar teknik, grid isometrik tipis (garis mayor & minor). | Kanvas `#FFFDF2`, grid minor `#E7E3CE`, grid mayor `#CFC9B0` |
| **ViewCube (kanan atas)** | Kubus navigasi sudut pandang isometrik abu-abu kebiruan (`TOP`, `FRONT`, `RIGHT`) dengan bayangan tipis. | `#DCE2E8` / `#C4CDD6` (buatan sendiri via renderer) |
| **Triad Sumbu (kiri bawah)** | Indikator UCS/koordinat `X`, `Y`, `Z` di sudut kiri bawah viewport. | `Z` biru-teal `#3D6E82`, `Y` merah-kecokelatan `#8B5A5A`, `X` abu-slate `#546A7B` |
| **Command Line (bawah)** | Strip riwayat ringkas + baris input perintah putih bersih tepat di bawah area grafik. | Header `#E8E8EA`, input `#FFFFFF`, teks `#1C1C1E` |
| **Highlight & Aksen** | Dipisah dari warna panel/grid agar mudah diatur pengguna. | `#2B6CB0` (terang), `#4DA3FF` (gelap) |

Catatan tema & aksesibilitas:
- Warna **Ribbon, Area Grafik, Grid, Panel, Teks, dan Highlight** disimpan sebagai token terpisah (CSS variables + struct konfigurasi GPU/wgpu).
- Tema bawaan: **Terang (Default — mengikuti suasana gambar)**, **Gelap**, dan **Kustom** (simpan/muat JSON lokal).
- Dua mode antarmuka yang berbagi file proyek yang sama: **Sederhana** (2D ringan, panel minimal) dan **Lengkap** (3D, assembly, CAM, CAE, seluruh ribbon).
- Bahasa UI: **Bahasa Indonesia** (default) dan **English** (berbasis file i18n JSON).
- Dukungan sentuh & stylus (Android): target sentuh memadai, gestur pan/pinch/rotate, penolakan telapak tangan bila didukung WebView/OS.

### Strategi Ikon Berwarna (Bagian 8C)
- Seluruh ikon SVG dibuat **orisinal** (garis geometris sederhana, grid 24×24).
- Hanya **2–4 tool paling sering dipakai per panel** yang diberi warna; sisanya netral monokrom (`currentColor`).
- Maksimal **5 warna semantik** di seluruh aplikasi:
  1. **Biru (`#2563EB`)** — Pembuatan geometri (Line, Circle, Sketch, Extrude).
  2. **Hijau (`#16A34A`)** — Constraint, snap, presisi, & verifikasi.
  3. **Oranye (`#D97706`)** — Modifikasi & transformasi (Move, Trim, Fillet, Mirror).
  4. **Ungu (`#7C3AED`)** — Anotasi, dimensi, & gambar teknik (bukan aksen background gelap).
  5. **Merah (`#DC2626`)** — Hapus, error, clash, & peringatan kritis.
- Pengguna dapat menambah, mengganti, atau mematikan warna ikon kapan saja lewat Pengaturan.

---

## 3. Arsitektur Sistem

```text
┌────────────────────────────────────────────────────────────────────────┐
│                        UI Shell (Tauri v2 + TS)                        │
│  Ribbon | Search Cmd | ViewCube | Panel Properti/Tree | Cmd Line | AI  │
│  Mode: Sederhana / Lengkap | i18n: ID / EN | Touch & Stylus (Android)  │
└───────────────────────────────────┬────────────────────────────────────┘
                                    │ IPC / Typed Messages (CommandEnvelope)
┌───────────────────────────────────▼────────────────────────────────────┐
│                     Rust Core Engine (draften-core)                    │
│  • Unified Command Bus (satu-satunya jalur mutasi dokumen)             │
│  • Undo/Redo Transaction Log & Macro Recorder                          │
│  • Preview / Accept / Cancel Sandbox State                             │
│  • Document Model (f64, satuan internal mm, Floating Origin)           │
│  • Versioned Native File Format (.drf) + Atomic Save + AutoSave      │
│  • Strict File Validator & Limits (anti-bomb / corrupt-safe)           │
│  • Plugin/Bridge Orchestrator (proses eksternal + sandbox izin)        │
│  • AI Adapter Interface (opsional; OS Keychain; zero hardcode model)   │
└───────┬───────────────────────────┬───────────────────────────┬────────┘
        │                           │                           │
┌───────▼──────────┐    ┌───────────▼───────────┐    ┌──────────▼────────┐
│  Renderer Engine │    │  Geometry Kernel FFI  │    │  External Bridges │
│  wgpu (Vulkan /  │    │  C++ / Open CASCADE   │    │  (Proses terpisah │
│  Metal / DX12)   │    │  (LGPL-2.1, tahap 3+) │    │  opsional, bebas  │
│  f64 -> RTE f32  │    │  via C ABI wrapper    │    │  link GPL ke inti)│
│  BVH / Instancing│    │  + Solver Constraint  │    │  LibreDWG,        │
│  60 fps target   │    │  + Python Sandbox     │    │  CalculiX,        │
└──────────────────┘    └───────────────────────┘    │  OpenFOAM,        │
                                                     │  PrusaSlicer,     │
                                                     │  Blender          │
                                                     └───────────────────┘
```

### Struktur Repositori (Monorepo)

```text
draften/
├── PLAN.md
├── FEATURE_MATRIX.md
├── AGENTS.md
├── LICENSES.md
├── .github/workflows/
│   ├── ci.yml                # Build, unit/integration test, clippy, fmt (tahap 1A)
│   └── release.yml           # Build & draft release multi-platform (tahap 1C)
├── crates/
│   ├── dc-math/              # f64 primitif, FloatingOrigin, toleransi terpusat, konversi unit (mm internal)
│   ├── dc-doc/               # Entitas 2D/3D, layer, blok, metadata (Jejak Alasan), skema versi & migrasi
│   ├── dc-cmd/               # Unified Command Bus, Undo/Redo, transaksi, preview, macro log
│   ├── dc-io/                # Format .drf, atomic save, backup/autosave, parser aman (DXF/SVG/STL/dll.)
│   ├── dc-render/            # Pipeline wgpu (RTE f32, instancing, picking, ViewCube, UCS triad)
│   ├── dc-kernel-ffi/        # C ABI stub (tahap 1) -> Open CASCADE bridge (tahap 3+)
│   ├── dc-bridge/            # Runner proses eksternal aman + timeout + sandbox plugin
│   ├── dc-ai/                # Adapter AI multi-penyedia + penyimpanan OS keychain + privacy consent
│   └── dc-bench/             # Skrip & data benchmark otomatis (cold start, 50k garis, 1k/5k part, RAM)
├── native/
│   └── occt-bridge/          # C++20 wrapper untuk Open CASCADE (mulai tahap 3)
├── apps/
│   └── desktop/              # TypeScript + Vite + Tauri v2 (Windows, macOS, Linux, Android)
│       ├── src/              # Komponen UI clean-room, ribbon, command line, theme tokens, i18n
│       └── src-tauri/        # Integrasi Rust core, OS keychain, updater bertanda tangan, file dialog
├── scripts/
│   └── fuzz/                 # Korpus file rusak & harness fuzzing parser
└── tests/
    └── fixtures/             # Contoh file .drf v1, v2, ... untuk uji migrasi mundur permanen
```

---

## 4. Keputusan Teknologi & Hasil Cek Lingkungan Saat Ini

Hasil inspeksi environment devbox (Linux Ubuntu 24.04) pada 2026-12-30:
- `node v22.23.5` / `npm 12.2.2` — **tersedia**
- `rustc 1.100.0` / `cargo 1.100.0` — **tersedia**
- `g++ 13.3.0` / `cmake 3.28.3` — **tersedia**
- `python3 3.12.16` — **tersedia**
- `gh 2.103.3` — **tersedia**
- Open CASCADE (`occt`) — **belum terpasang** (baru diperlukan di tahap 3; tahap 1–2 fokus fondasi & 2D).

| Lapisan | Teknologi | Alasan Utama |
|---|---|---|
| Inti dokumen, presisi, command bus, IO | **Rust** | Aman memori, cepat, deterministik `f64`, cross-platform (Windows/macOS/Linux/Android). |
| Kernel geometri 3D (tahap 3+) | **C++20 + Open CASCADE (OCCT)** | Kernel B-Rep open-source paling matang; lisensi LGPL-2.1 dengan exception (harus di-link dinamis / dipatuhi ketentuan LGPL). |
| Render GPU | **wgpu** (Vulkan, Metal, DX12) | Lintas platform native, mendukung instancing & compute shader untuk 50k garis dan ribuan part. |
| UI & Shell desktop/mobile | **TypeScript + Vite + Vanilla CSS + Tauri v2** | Ringan dibanding Electron, mendukung Android APK, hemat RAM (target kosong < 500 MB), kontrol penuh atas token warna & UI clean-room. |
| Skrip, macro, plugin | **Python** (tahap 3+, diisolasi/sandbox) atau **Lua/Rhai** untuk skrip ringan aman di inti | Python diminta pengguna untuk ekosistem plugin/otomasi; dijalankan dengan izin eksplisit & batas waktu/memori. |
| Bridge berat (opsional) | Proses eksternal CLI | Isolasi lisensi GPL/AGPL & stabilitas memori (lihat Bagian 7F). |

---

## 5. Kontrak Fondasi Wajib (Sejak Tahap 1A)

### 5.1 Presisi, Satuan, dan Koordinat (7A)
- **Semua data geometri & kalkulasi inti memakai `f64`.**
- **`f32` hanya digunakan di buffer GPU**, dihitung sebagai `pos_f32 = (pos_f64 - origin_offset_f64) as f32` (**Relative-to-Eye / Floating Origin**).
- Uji wajib dengan koordinat UTM skala jutaan meter (mis. `E = 785_432.125 m`, `N = 9_215_678.500 m`) tanpa jitter saat zoom dekat.
- **Satu satuan internal: milimeter (`mm`).** Konversi tampilan (`mm`, `cm`, `m`, `in`, `ft`) hanya di lapisan format/input UI, tidak pernah memodifikasi geometri.
- **Toleransi geometri tunggal** di `crates/dc-math/src/tolerance.rs`:
  - `LINEAR_EPS_MM = 1e-6`
  - `ANGULAR_EPS_RAD = 1e-9`
  - `MERGE_TOL_MM = 1e-4`
  - `SKETCH_SOLVER_TOL = 1e-8`
- Kertas standar **A4–A0** dan proyeksi **sudut pertama (ISO/SNI)** & **sudut ketiga (ANSI)** disimpan sebagai enum & konstanta layout di `dc-doc`.

### 5.2 Unified Command Bus (7B)
- Setiap perubahan state dokumen (dari ribbon, command line, shortcut, macro, skrip Python, plugin, maupun AI) **wajib** melalui `CommandBus::execute(CommandEnvelope)`.
- `CommandEnvelope` berisi: `id`, `source` (`Ui | Cli | Script | Plugin | Ai | Macro | Remote`), `timestamp`, `name`, `args`, `transaction_group`, dan flag `preview`.
- Mendukung:
  - **Undo/Redo** tanpa batas buatan (dibatasi ruang disk/memori yang bisa dikonfigurasi).
  - **Preview Transaction**: menerapkan perubahan pada snapshot/branch sementara; pengguna bisa memilih **Accept** atau **Cancel/Rollback**. Wajib untuk semua aksi AI.
  - **Macro Recording**: serialisasi urutan perintah deterministik.
  - **Fondasi Kolaborasi**: log perintah bernomor urut siap disinkronkan di tahap 10.

### 5.3 Format File Native `.drf` (7C)
- Wadah deterministik: folder ZIP/SQLite ringan atau berkas JSON terstruktur/bincode+checksum (diputuskan: **SQLite atau ZIP-bundle berisi `manifest.json` + `schema_version` + `document.json` / blob biner + `sha256`**, agar mudah diinspeksi, dimigrasi, dan menyimpan aset/point cloud tanpa memuat semua ke RAM).
  - Untuk tahap 1A awal: format ZIP-bundle `.drf` (`manifest.json` dengan `schema_version: 1`, `app_version`, `min_reader_version`, `units: "mm"`, `origin_offset`, `created_at`, plus `scene.json` dan `checksums.json`).
- **Migrasi otomatis**: rantai fungsi `migrate_vN_to_vN1`. Contoh file setiap versi disimpan permanen di `tests/fixtures/`.
- **Perlindungan versi lebih baru**: jika `file.schema_version > SUPPORTED_SCHEMA_VERSION`, buka read-only / tampilkan error jelas dan **tolak menimpa file diam-diam**.
- **Atomic Save**: tulis ke file sementara di direktori yang sama (`.<nama>.<pid>.tmp`), lakukan `fsync`, verifikasi checksum, lalu `rename` atomik ke file target. Simpan backup (`.bak`) dan autosave berkala untuk pemulihan crash.

### 5.4 Keamanan File (7E)
- Semua input eksternal dianggap **tidak tepercaya**.
- Batas keras (dapat dikonfigurasi): ukuran maksimum file, kedalaman rekursi/nesting, jumlah entitas, alokasi memori, dan timeout parsing.
- SVG: larangan mutlak `<script>`, event handler `on*`, dan resource eksternal (`http://`, `file://`, data URI tidak aman).
- Parser yang gagal mengembalikan `Result<_, ParseError>` yang ramah pengguna — **dilarang `unwrap()` / panic** pada data luar.
- Harness fuzzing & korpus file rusak dijalankan di CI (mulai tahap 1C dan diperluas di setiap parser baru).

### 5.5 Benchmark & Target Uji Beban (7D)
Perangkat acuan: CPU 4 core, RAM 16 GB, GPU terintegrasi, 1080p.
- Cold start ≤ **3 detik**
- 2D: **50.000 garis**, pan/zoom **60 fps** (p95 frame time ≤ 16,7 ms)
- 3D: **1.000 part** orbit **60 fps**; **5.000 part** ≥ **30 fps**
- RAM: proyek kosong ≤ **500 MB**; 5.000 part ≤ **4 GB**; nol kebocoran setelah buka-tutup 20×
- Android: diukur di perangkat nyata (akan diberi target terpisah setelah pengukuran pertama; dilaporkan jujur jika perangkat belum tersedia).

---

## 6. Strategi Plugin / Bridge Eksternal & AI Opsional (7F, 4, 8F)

- **Plugin/Bridge opsional** dijalankan sebagai **proses terpisah** via CLI/file sementara (tanpa menautkan kode GPL/AGPL ke inti Rust/C++):
  - **DWG**: `LibreDWG` (GPL-3.0) atau `ODA File Converter` (freeware tertutup, syarat distribusi ketat — butuh persetujuan pengguna).
  - **FEA**: `CalculiX` (GPL-2.0).
  - **CFD**: `OpenFOAM` (GPL-3.0).
  - **Slicing 3D**: `PrusaSlicer` / `CuraEngine` (AGPL-3.0).
  - **Render Sinematik**: `Blender` (GPL-2.0+).
  - Di **Android** (dibatasi eksekusi biner eksternal), fitur ditandai tidak tersedia secara jelas atau ditawarkan via server lokal milik pengguna.
  - Inti Draften tetap berjalan penuh tanpa bridge apa pun.
- **AI (100% opsional, satu tab `AI` di ribbon):**
  - Antarmuka adapter tunggal `AiProviderAdapter`: DeepSeek, Google Gemini, Anthropic Claude, OpenAI GPT, dan model lokal (mis. Ollama/llama.cpp HTTP endpoint lokal).
  - **Nama model** diisi dari pengaturan pengguna — tidak ditanam (hardcoded) di kode.
  - **API key** hanya disimpan di keychain sistem operasi (Windows Credential Manager, macOS Keychain, Linux Secret Service, Android Keystore) — tidak pernah masuk log atau file `.drf`.
  - Tanpa AI terhubung, tombol AI menampilkan: **"Hubungkan AI untuk memakai fitur ini"**.
  - Dialog konfirmasi eksplisit sebelum mengirim foto/data/geometri ke internet; batas biaya/anggaran & estimasi token (tahap 9).
  - Output AI selalu lewat Command Bus dengan **pratinjau → terima / batal** dan bisa di-undo; skrip AI berjalan di sandbox.

---

## 7. Riset Prior Art Fitur Inovatif (Bagian 8D)

Sesuai aturan 8D, tidak mengklaim "pertama di dunia". Ringkasan hasil pencarian web (2026-12-30):

| Fitur Usulan | Status di CAD Lain / Riset | Posisi Draften |
|---|---|---|
| **Jejak Alasan** (*Design Rationale*) | Sudah dibahas di riset ETO/knowledge modeling (Design Society, 2011) dan sebagian PLM/dimension style, tetapi jarang melekat langsung per dimensi dengan tautan standar ISO/SNI dan peringatan interaktif saat diubah. | Simpan metadata alasan, standar rujukan, dan status peringatan langsung di objek dimensi/parameter `.drf`. |
| **Dampak Perubahan** (*Change Impact*) | Konsep analisis dampak desain umum di PLM/AEC/BIM & riset parametric modeling, tetapi umumnya terpisah antar tool (CAD vs drawing vs CAM vs biaya). | Grafik dependensi lintas dokumen lokal (parameter → fitur → drawing → estimasi biaya/toolpath) dalam satu panel pratinjau sebelum Apply. |
| **Peta Kerapuhan** (*Fragility Map*) | Belum ditemukan sebagai nama standar di CAD arus utama; mirip masalah *topological naming* & analisis ketergantungan pohon fitur yang sudah dikenal (mis. FreeCAD/RazorCAD/riset akademik). | Heuristik risiko revisi pada pohon fitur (referensi tepi/muka volatil, constraint nyaris berlebih/kurang, toleransi sempit) yang ditandai warna pada tree & viewport. |
| **Kembaran Bengkel** (*Shop-floor Twin*) | Sudah ada di tool komersial seperti **HCL DFMPro (Machining Insights)** dan pustaka pahat CAM (mis. Autodesk Fusion), yang mengecek aksesibilitas pahat, radius, setup, dan batas mesin. | Profil mesin, pahat, dan stok lokal milik pengguna (JSON offline) yang memberi umpan balik langsung saat menggambar. |
| **Umpan Balik Lapangan** (*Closed-loop Metrology*) | Sudah ada di ranah industri (**Metrologic Group**, penelitian CMM-to-CNC closed-loop). | Versi ringan ramah bengkel kecil: impor pengukuran manual/CSV/foto + bandingan deviasi terhadap nominal & saran penyesuaian toleransi. |
| **Cabang Desain** (*Design Branches*) | Sudah ada secara matang di **Onshape**, **SOLIDWORKS PDM**, **CrownCAD**, **BranchCAD**, dan **CadCraft** (berbasis object-key merge). | Cabang lokal ringan di atas Command Bus / log `.drf` (tanpa wajib cloud), dengan perbandingan visual berdampingan & selective merge. |
| **Guru Kontekstual** (*Contextual Error Tutor*) | Sudah ada diagnostik error dasar & repair guide (mis. `OVERKILL`/constraint warning di AutoCAD/CAD parametrik), tetapi penjelasan sebab-akibat berbahasa awam & panduan perbaikan langsung di model masih terbatas. | Panel penjelasan error deterministik offline (opsional diperkaya AI) yang menyorot geometri penyebab + langkah perbaikan 1-klik lewat Command Bus. |

---

## 8. Distribusi, Release, & Update (Bagian 8, 8E, 8F)

- **GitHub Actions (`.github/workflows/release.yml`, mulai tahap 1C):**
  - Pemicu: push tag `v*` dan `workflow_dispatch`.
  - Gate wajib: seluruh build, unit test, integrasi, dan uji file rusak **wajib lulus** sebelum draft release dibuat.
  - Artefak:
    - Windows: `.exe` (NSIS) / `.msi` (ditandai *belum ditandatangani* bila tanpa sertifikat EV berbayar).
    - Linux: `.AppImage` dan `.deb`.
    - macOS: `.dmg` (Intel `x86_64` & Apple Silicon `arm64`, *belum ditandatangani/notarized* bila tanpa Apple Developer berbayar).
    - Android: `.apk` (ditandatangani keystore sendiri milik pengguna via GitHub Secrets — gratis).
  - Rilis dibuat sebagai **draft** sampai semua artefak + `SHA256SUMS.txt` + catatan perubahan lengkap, lalu dipublikasikan.
  - **Repository publik**: `vanan4744-afk/draften` berstatus `PUBLIC`, sehingga unduhan publik GitHub Releases tersedia di tier gratis.
- **Biaya / Akun berbayar yang mungkin dibutuhkan (keputusan pengguna):**
  - Penandatanganan kode Windows (sertifikat berbayar): *tidak wajib di awal*, akan memicu peringatan SmartScreen yang dijelaskan di halaman unduhan.
  - Apple Developer Program (USD 99/thn untuk sign & notarization macOS): *tidak wajib di awal*, akan memicu peringatan Gatekeeper.
  - Google Play / Android signing: *gratis* dengan keystore self-signed untuk sideload APK.
  - Server kolaborasi real-time (tahap 10): *opsional*, dapat memakai host gratis/self-hosted saat diperlukan.
- **Installer & Update Otomatis:**
  - Installer menanyakan persetujuan pemasangan ("Pasang atau tidak?"), opsi shortcut, dan menyediakan uninstall standar OS.
  - Update otomatis (tahap 10) mengambil rilis resmi bertanda tangan digital, menyediakan cadangan & rollback, dapat ditunda/dimatikan pengguna; ringkasan pembaruan opsional via AI (AI **tidak pernah** mengubah kode lokal).

---

## 9. Daftar Risiko Utama & Mitigasi

| Risiko | Dampak | Mitigasi |
|---|---|---|
| **Merek dagang `Draften` (ex-`DraftCore`)** | Sedang (hukum/rebranding) | Sudah diganti ke `Draften` agar tidak bentrok dengan `draftcore.ai`. Wajib cek resmi DJKI/USPTO/EUIPO sebelum rilis publik. |
| **Luas ruang lingkup (setara 10+ CAD dunia)** | Sangat Tinggi | Pembagian disiplin 10 tahap + subtahap (1A/1B/1C, dst.); larangan mock; fitur berat via bridge opsional. |
| **Kompleksitas & waktu build Open CASCADE di CI/Android** | Tinggi | Isolasi di `dc-kernel-ffi` / `native/occt-bridge`; prebuilt cache di CI; verifikasi dukungan mobile/alternatif sebelum tahap 3. |
| **Lisensi DWG (format berpemilik) & GPL/AGPL** | Tinggi | Dilarang link kode GPL ke inti; DWG lewat bridge eksternal opsional (`LibreDWG` / `ODA`) dengan pengungkapan batasan penuh. |
| **Presisi koordinat GIS / UTM jutaan meter** | Sedang–Tinggi | Wajib `f64` + Floating Origin sejak tahap 1A dengan unit test otomatis. |
| **Keamanan parser file luar** | Tinggi | Strict limits, no-panic rule, sanitasi SVG, fuzzing sejak tahap 1C. |
| **Performa 50k garis & 5k part di GPU terintegrasi** | Tinggi | Instancing `wgpu`, frustum/spatial culling (BVH/R-tree), batching draw call, benchmark otomatis setiap tahap. |
| **Platform yang belum bisa diuji fisik** | Sedang | Selalu laporkan jujur di akhir tahap (mis. macOS/Windows/Android asli jika hanya diuji di Linux devbox). |

---

## 10. Rencana Tahapan (1–10)

- **Tahap 1A — Fondasi Inti (saat persetujuan diterima):** struktur workspace Rust/Tauri, `dc-math` (`f64`, floating origin, toleransi, unit mm), `dc-doc`, `dc-cmd` (Command Bus, undo/redo, preview, macro), `dc-io` (`.drf` v1 + migrasi + atomic save + backup/autosave + fixture v1), CI build & test.
- **Tahap 1B — UI Shell & Alur 2D Awal:** jendela utama sesuai suasana gambar referensi, ribbon clean-room, mode Sederhana/Lengkap, tema Terang/Gelap/Kustom (warna terpisah), ikon berwarna (≤ 5 warna), pencarian perintah, ViewCube, UCS triad, command line, garis & lingkaran sederhana via `wgpu` + Command Bus.
- **Tahap 1C — Distribusi Awal, Benchmark & Keamanan:** installer awal semua platform, `.github/workflows/release.yml` (draft + SHA-256 + keystore guide), `dc-bench` dasar (cold start, 50k garis, RAM), korpus file rusak & fuzzing awal.
- **Tahap 2 — 2D Drafting Lengkap & IO 2D:** kurva, polyline, spline, hatch, snap, layer, blok, dimensi, anotasi, layout kertas A4–A0, cetak berskala, command line lengkap, DXF/PDF/SVG aman, bridge DWG opsional.
- **Tahap 3 — Kernel 3D & Parametrik (dipecah menjadi 4 subtahap):**
  - **Tahap 3A — Antarmuka `GeometryKernel`, Fondasi OCCT, Solver Awal, & Viewport `wgpu` 3D:** mendefinisikan trait `GeometryKernel` di `crates/dc-kernel-ffi` (backend *stub/analytical* default ringan + kerangka `native/occt-bridge` C++20 dinamis), fondasi solver sketsa parametrik `f64`, viewport `wgpu` 3D *shaded* (depth buffer, lighting, edge highlight, orbit/zoom 3D mulus), dan primitif solid dasar (*Box, Cylinder, Sphere, Cone*).
  - **Tahap 3B — Sketsa 2D-to-3D & Constraint Solver Lengkap:** bidang sketsa 2D pada datum/muka 3D, *Geometric Constraint Solver* (`coincident`, `horizontal`, `vertical`, `parallel`, `perpendicular`, `tangent`, `equal`, `concentric`, `symmetric`) & *Dimensional Constraint Solver* `f64` dengan indikator `under` / `fully` / `over-constrained`.
  - **Tahap 3C-1 — Inti Parametrik 3D, Boolean, Fillet/Chamfer & Uji OpenCASCADE CI:** `Extrude` (*Pad* & *Cut*) dan `Revolve` dari *closed loop* `SketchFeature` (termasuk sketsa di atas *PlanarFace* hasil fitur sebelumnya via `TopoRef` Anti-TNP), operasi Boolean solid dasar (`Union`, `Subtract`, `Intersect`), `Fillet` & `Chamfer` berpelacak `TopoRef` dengan validasi *2-manifold watertight*, job CI terpisah `occt-bridge-check` (`--features occt` terhadap OpenCASCADE asli), serta *Golden Parametric Chain Test* (edit dimensi 3× berturut-turut).
  - **Tahap 3C-2 — Pemodelan Parametrik Lanjutan, Direct Modeling Dasar & Tabel Desain:** *Sweep, Loft, Shell, Pattern* (linear/circular), Boolean *Split*, *direct modeling* dasar (*push/pull/move/offset face*), serta konfigurasi part / tabel desain & persamaan parameter global.
  - **Tahap 3D — Pemodelan Berbasis Kode (Code-CAD) & 2D-ke-3D Dasar:** DSL/skrip parametrik **clean-room** (*tanpa menyalin kode GPL OpenSCAD*) yang tetap melewati `CommandBus::execute` dengan sandbox waktu/memori (termasuk fondasi skrip Python opsional), serta konversi dasar profil 2D tertutup (`.drf`/DXF/SVG) ke solid 3D.
- **Tahap 4 — Surface, Mesh & Pemodelan Lanjutan:** surface presisi/kelas A, subdivision/freeform, mesh, sheet metal, weldment, mold, implicit/lattice, multi-body, 2D-ke-3D lanjutan (dari PDF vektor / hasil pindai).
- **Tahap 5 — Assembly, Gambar Teknik & STEP/IGES:** constraints assembly, assembly besar, clash check, exploded view, BOM, proyeksi otomatis ISO/SNI & ANSI, potongan/detail, GD&T, PMI, STEP/IGES, pengenalan fitur & perbaikan geometri, compare 2 versi.
- **Tahap 6 — Animasi, Render & Simulasi:** kinematika, animasi, render (internal + bridge Blender), FEA (bridge CalculiX), CFD (bridge OpenFOAM), termal, toleransi, multiphysics/fatik/getaran/optimasi topologi, simulasi manufaktur.
- **Tahap 7 — Manufaktur, CAM & Biaya:** CAM 2.5–5 sumbu, turning, simulasi toolpath/CNC/robot, post-processor kustom, G-code, 3D printing/slicing (bridge), nesting, CMM inspection, estimasi biaya/massa/karbon.
- **Tahap 8 — Paket Bidang (Lintas Disiplin):** Arsitektur/BIM (IFC, clash, 4D/5D), Sipil/GIS (survei, topografi, jalan, struktur, pipa, RAB), Mesin, Otomotif, Kedirgantaraan, Desain Produk, Elektrikal (kabel/harness, ECAD/PCB), Perpipaan (P&ID), pustaka komponen ISO/DIN/ANSI/JIS/SNI, point cloud & reverse engineering.
- **Tahap 9 — AI Multi-Penyedia (Opsional):** adapter DeepSeek/Gemini/Claude/GPT/lokal, OS keychain, foto/sketsa/suara/teks-ke-CAD, agen perancangan & koreksi, pemeriksa standar gambar otomatis, pencarian part mirip, auto-dimensi/BOM, batas biaya API.
- **Tahap 10 — Kolaborasi, Ekosistem & Finalisasi:** edit bersama real-time, komentar/markup/revisi/hak akses, viewer ringan, presentasi, pratinjau AR/VR, impor shortcut CAD lain, toolbar kustom, multi-monitor, SpaceMouse, aksesibilitas, enkripsi/mode privasi/crash report opt-out, plugin SDK, update otomatis bertanda tangan, polish performa akhir.

*Catatan: setiap tahap dapat dipecah menjadi subtahap (A, B, C, ...). Konfirmasi pengguna wajib sebelum lanjut ke tahap/subtahap berikutnya.*

---

## 10A. Polesan Interaksi Mouse 2D Singkat (Menjaga Gaya Bersih)

Direncanakan sebagai peningkatan ergonomi harian 2D tanpa membuat ribbon/panel penuh sesak:
1. **Hover Highlight:** sorotan tipis pada entitas 2D di bawah kursor + tooltip nama layer/jenis objek sebelum klik dipilih.
2. **Box / Window Multi-Select:**
   - Seret **kiri → kanan** (*Window*, kotak biru solid tipis): hanya memilih entitas yang seluruhnya berada di dalam kotak.
   - Seret **kanan → kiri** (*Crossing*, kotak hijau putus-putus): memilih entitas yang tersentuh atau berada di dalam kotak.
3. **Dynamic Input Dekat Kursor:** kotak kecil transparan mengikuti kursor saat menggambar/memodifikasi (panjang, sudut, atau radius) dengan tombol `Tab` untuk pindah kolom — langsung mengeksekusi via `CommandBus::execute` tanpa memaksa selalu mengetik di CLI bawah.
4. **3 Item `sebagian` Prioritas Harian (Target Berikutnya untuk 2D):**
   - **`F-103` — OSNAP `tangent` & `perpendicular`:** melengkapi akurasi garis singgung lingkaran/busur dan garis tegak lurus.
   - **`F-104` — Tool `array` (Rectangular & Polar):** mempercepat penggandaan lubang baut, kisi, dan pola melingkar lewat 1 transaksi undo atomik.
   - **`F-114` — Impor warna ACI & tipe garis `TABLES` DXF:** menjaga kesetiaan visual saat membuka file DXF dari aplikasi CAD lain.

---

## 10B. Arsitektur Kernel 3D & Strategi Lintas Platform

### 1. Pemisahan `GeometryKernel` (`crates/dc-kernel-ffi`)
Agar crate inti Rust (`dc-math`, `dc-doc`, `dc-cmd`, `dc-io`, `dc-render`) tetap ringan, cepat dikompilasi, dan dapat diuji tanpa memasang SDK C++ besar:
- Semua operasi solid/B-Rep disembunyikan di balik trait Rust **`GeometryKernel`** di `crates/dc-kernel-ffi`:
  - `make_primitive(spec) -> Result<SolidHandle, KernelError>`
  - `boolean(op, a, b) -> Result<SolidHandle, KernelError>`
  - `extrude/revolve/sweep/loft/fillet/chamfer(...)`
  - `tessellate(handle, deflection_mm) -> Result<MeshBufferF64, KernelError>`
  - `export_step/import_step(...)` (Tahap 5)
- **Dua backend:**
  1. **Default (`analytical` / `stub` murni Rust):** selalu aktif secara default pada `cargo test`, CI cepat, dan build awal tanpa C++ eksternal. Menyediakan primitif & tessellation analitik deterministik `f64` untuk pengujian viewport `wgpu` 3D dan Command Bus; operasi B-Rep penuh yang belum didukung akan mengembalikan error jujur `KernelError::UnsupportedBackend` (tanpa mock diam-diam).
  2. **OCCT (`--features occt` → `native/occt-bridge`):** wrapper C++20 tipis dengan **C ABI** yang menautkan **Open CASCADE Technology (OCCT)** secara **dinamis**. Kesalahan/exception C++ wajib ditangkap di batas `extern "C"` dan diubah menjadi kode error (tidak boleh menyebabkan UB atau panic lintas FFI). `unsafe` hanya diisolasi di modul FFI `dc-kernel-ffi`; seluruh crate inti lainnya tetap mempertahankan `unsafe_code = "forbid"`.

### 2. Build, Ukuran Installer, & Packaging Open CASCADE (Laporan Jujur)
- **Lisensi:** OCCT berlisensi **LGPL-2.1 dengan OCCT Exception**. Strategi distribusi: **tautan dinamis** (`.dll` / `.so` / `.dylib`), menyertakan teks lisensi LGPL, pemberitahuan cara mengganti/menautkan ulang library OCCT, dan menautkan sumber OCCT yang dipakai.
- **Perkiraan dampak ukuran installer (modul selektif: `TKernel`, `TKMath`, `TKG2d/3d`, `TKGeomBase/Algo`, `TKBRep`, `TKTopAlgo`, `TKPrim`, `TKBO`, `TKBool`, `TKFillet`, `TKMesh`, + `TKSTEP`/`TKIGES` di Tahap 5):**
  - **Linux (`.AppImage` / `.deb`):** tambahan sekitar **+45–95 MB** terkompresi (librari `.so` dibundel di AppImage atau bergantung paket distro `libocct-*` di `.deb` bila kompatibel versi).
  - **Windows (`.exe` / `.msi`):** tambahan sekitar **+50–110 MB** (`.dll` MSVC x64 + runtime VCRedist).
  - **macOS (`arm64` & `x64` `.dmg`):** tambahan sekitar **+45–100 MB** per arsitektur (`.dylib` universal/terpisah; *bundle* universal berlipat ~2× bila digabung dalam satu `.dmg`).
- **Strategi CI gratis:** jangan kompilasi ulang OCCT dari source di setiap commit PR. Gunakan paket sistem / prebuilt artifact ter-cache (vcpkg/Homebrew/apt atau release tarball ter-checksum dengan cache GitHub Actions).
- **Strategi *fallback* realistis di Android:**
  - Membangun & men-ship OCCT penuh lewat Android NDK berisiko tinggi (waktu build lama, ukuran APK melonjak `+50–120 MB` per ABI, potensi crash driver/memori pada perangkat kelas menengah).
  - **Fase awal (Tahap 3):** APK Android memakai backend **`analytical` / mesh murni Rust** (bisa membuka `.drf`, menggambar 2D penuh, melihat/memutar model 3D hasil tessellation yang tersimpan di `.drf`, dan membuat primitif dasar ringan). Operasi B-Rep berat (Boolean kompleks, Fillet solid, STEP healing) ditampilkan secara jujur sebagai *"Fitur kernel 3D penuh tersedia di desktop atau lewat companion server lokal"* (opsional di masa depan). Evaluasi build NDK OCCT khusus `arm64-v8a` baru dilakukan terpisah setelah desktop stabil.

### 3. Transisi Viewport: HTML5 Canvas 2D → Surface `wgpu` 3D Nyata
- **Lapisan koordinat & presisi tetap sama:** `dc-render` tetap menerima geometri `f64` dan menghitung **Floating Origin RTE `f32`** (`pos_f32 = (pos_f64 - origin_f64) as f32`) sebelum diunggah ke buffer GPU.
- **Tahap transisi:**
  1. **Jalur Tauri Desktop / Native (mulai Tahap 3A):** `wgpu` merender langsung ke surface native OS (**Vulkan** Linux/Android, **Metal** macOS, **DirectX 12** Windows) dengan *depth buffer* (`Depth32Float`), **shading PBR-lite** (1 lampu utama directional + hemisphere ambient + specular lembut), **overlay garis tepi tajam/siluet (*edge highlight*)**, **picking ray / ID buffer** untuk klik muka/tepi/benda, serta **orbit/pan/zoom 3D mulus** (mouse tengah/kanan + ViewCube interaktif).
  2. **Overlay UI:** ribbon, dock panel, ViewCube label, dynamic input, dan Command Line tetap berada di lapisan WebView HTML/CSS yang bersih & mudah dikustom tema (atau overlay transparan).
  3. **Fallback Aman:** bila perangkat/headless environment tidak memiliki adapter Vulkan/Metal/DX12 yang valid (termasuk uji Chromium CI tanpa GPU), viewport jatuh kembali secara eksplisit ke backend **Canvas 2D** (atau WebGL2/WebGPU bila tersedia) dengan indikator status renderer jujur di status bar (`wgpu` vs `Canvas 2D Fallback`).

---

## 11. Log Keputusan & Bukti Tahap

### Tahap 1A — 2026-12-30
- **Keputusan arsitektur:**
  - Nama kerja diganti menjadi **Draften** (menghindari benturan `draftcore.ai`); ekstensi file native tetap `.drf`.
  - Lint workspace dikunci ketat: `unsafe_code = "forbid"`, `clippy::unwrap_used = "deny"`, `clippy::expect_used = "deny"`, `clippy::panic = "deny"`.
  - Format `.drf` v1 memakai ZIP-bundle (`manifest.json`, `scene.json`, `checksums.json` SHA-256) dengan `SecurityLimits` + scanner kedalaman JSON sebelum `serde_json`.
  - `CommandBus` memiliki state `Document` secara eksklusif; preview menggunakan `working_doc` terisolasi agar AI/edit berisiko bisa dibatalkan tanpa mengotori riwayat undo.
  - Bridge eksternal opsional disetujui pengguna (`LibreDWG`, `CalculiX`, `OpenFOAM`, `PrusaSlicer`/`CuraEngine`, `Blender`).
- **Bukti uji (Linux Ubuntu 24.04, `rustc 1.100.0`):**
  - `cargo fmt --all` lolos.
  - `cargo clippy --workspace --all-targets -- -D warnings` lolos tanpa warning.
  - `cargo test --workspace --all-targets` lolos: **16 passed, 0 failed** (`dc-math`: 4, `dc-doc`: 2, `dc-cmd`: 4, `dc-io` unit: 5, `dc-io` fixtures integration: 1).
  - Fixture permanen dibuat & diverifikasi: `tests/fixtures/sample_v0.drf` (638 B), `tests/fixtures/sample_v1.drf` (1.212 B).
- **Batasan tersisa:**
  - Hanya diuji di **Linux** (belum Windows/macOS/Android fisik).
  - Belum ada UI shell Tauri v2 / renderer `wgpu` (dijadwalkan di **Tahap 1B**).
  - Workflow `.github/workflows/ci.yml` belum berjalan di remote GitHub karena repositori belum di-commit/push.

### Tahap 1B — 2027-01-01
- **Keputusan arsitektur:**
  - Menambahkan crate `dc-render` (ekstraksi segmen garis/lingkaran `f64 -> FloatingOrigin RTE f32` + basis ViewPreset `Iso/Top/Front/Right`) dan `dc-server` (bridge HTTP/JSON lokal murni `std::net` tanpa dependensi eksternal baru) sehingga seluruh aksi UI benar-benar melewati `CommandBus::execute` Rust.
  - UI shell `apps/desktop` dibangun dengan **Vite 6 + TypeScript + Vanilla CSS** (0 framework besar, bundle produksi 70 KB JS + 13 KB CSS) agar mudah di-embed ke Tauri v2 pada Tahap 1C.
  - Ikon SVG 100% orisinal (`src/icons.ts`) dengan maks 5 warna semantik (hanya 2–4 tool utama per panel yang berwarna) dan dapat dimatikan ke monokrom.
  - Modal Pengaturan & Panduan menggunakan elemen `<dialog>` native (`showModal()`, `overscroll-behavior: contain`) serta `color-scheme` + 6 token warna terpisah (`ribbon`, `canvas`, `gridMajor`, `panel`, `text`, `highlight`) dengan ekspor & impor JSON tervalidasi.
  - Tab `AI` hanya menampilkan pesan jujur *"Hubungkan AI untuk memakai fitur ini"*; tool Tahap 3 (`Ekstrusi`, `Sketsa 3D`) dinonaktifkan jujur dengan badge `Tahap 3`.
- **Perbaikan bug yang ditemukan saat uji UI nyata:**
  - Menambahkan inline SVG favicon (`404 favicon.ico` hilang).
  - Menambahkan `[hidden] { display: none !important; }` agar banner pratinjau kosong tidak muncul sebagai pil biru di sudut viewport.
  - Memperbesar ViewCube (`r=40`) + proyeksi teks isometrik agar label `TOP`/`FRONT`/`RIGHT` tidak bertumpuk.
  - Menambahkan keyword pencarian dwibahasa ID/EN (`top`/`atas`, `line`/`garis`, dll.), validasi impor JSON tema, dan perbaikan grid topbar responsif `390px` (`MOBILE_OVERFLOW: False`).
  - Memperbaiki handling error non-JSON di `src/api.ts`.
- **Bukti uji:**
  - `cargo fmt --all -- --check` — lolos.
  - `cargo clippy --workspace --all-targets -- -D warnings` — **0 error, 0 warning**.
  - `cargo test --workspace --all-targets` — **19 passed, 0 failed** (`dc-math`: 4, `dc-doc`: 2, `dc-cmd`: 4, `dc-io`: 5+1, `dc-render`: 2, `dc-server`: 1).
  - `npm run build` (`tsc --noEmit && vite build`) — lolos (471–540 ms).
  - Playwright E2E Chromium (`1280×720` & `390×844`) — **ALL_STAGE_1B_E2E_PASSED**, `console_errors: []`, `page_errors: []`, `failed_requests: []`, `MOBILE_OVERFLOW: False`.
  - Screenshot nyata: `stage1b_light_full.png`, `stage1b_simple_2d.png`, `stage1b_dark_full.png`, `stage1b_custom_mono.png`, `stage1b_settings_dialog.png`, `stage1b_ai_tab.png`, `stage1b_mobile_390.png`.
- **Batasan tersisa (laporan jujur):**
  - Viewport interaktif Tahap 1B merender buffer RTE `f32` dari Rust `dc-render` ke HTML5 Canvas 2D; surface **`wgpu` native** dan packaging **Tauri v2** (`webkit2gtk-4.1` belum terpasang di devbox) dijadwalkan pada **Tahap 1C**.
  - Belum diuji di Windows, macOS, atau perangkat Android fisik (baru simulasi viewport `390×844` di Chromium Linux).
  - Browser subagent sandbox sebelumnya memblokir `POST /api/execute` (`403`), sehingga uji mutasi penuh diverifikasi lewat Playwright lokal terhadap `dc-server` & proxy Vite nyata.
  - Repositori belum di-push ke GitHub sehingga `.github/workflows/ci.yml` belum berjalan di remote runner.

### Tahap 1C — 2027-01-01
- **Keputusan arsitektur:**
  - Ekstensi file native resmi diganti dari `.dcore` → **`.drf`** (seluruh fixture `tests/fixtures/sample_v0.drf`, `sample_v1.drf`, `autosave.rs`, UI, & dokumen sudah disinkronkan).
  - Polesan visual bersih: dock samping dirampingkan (`192px`/`218px`, gap `8px`) sehingga viewport grafik melebar `+74px` (`838px` pada `1280px`), ikon SVG lebih tajam (`stroke-width=1.6`, `geometricPrecision`), dan grid isometrik/ortografik lebih halus (`0.65px`/`0.9px`).
  - Wrapper **Tauri v2** (`apps/desktop/src-tauri/`) dipisahkan sebagai standalone `[workspace]` & `exclude` dari root Cargo agar `cargo test` headless tidak gagal karena ketiadaan `webkit2gtk-4.1`.
  - Modul `dc-render/src/gpu_surface.rs` menambahkan shader WGSL & layout `GpuLineVertex` + fitur opsional `native-wgpu` (`wgpu 24.0.5`).
  - Menambahkan `.github/workflows/release.yml` (SHA-pinned, minimum permissions, gate tes wajib, matrix desktop + APK bersyarat secret, draft release + `SHA256SUMS.txt`) dan panduan `docs/RELEASE_AND_SECRETS.md`.
- **Bukti uji:**
  - `cargo fmt --all -- --check` — lolos.
  - `cargo clippy --workspace --all-targets -- -D warnings` — **0 error, 0 warning**.
  - `cargo test --workspace --all-targets` — **22 passed, 0 failed** (termasuk `corrupt_corpus`: 12 skenario korpus + 1.000 iterasi mutasi fuzz tanpa panic).
  - `cargo check -p dc-render --features native-wgpu` — lolos (`wgpu 24.0.5`).
  - `cargo run --release -p dc-bench`:
    - RSS inti kosong: **1.460 KB (~1,4 MB)** (target ≤ 500 MB).
    - 50.000 garis 2D (UTM floating origin): insert `222,45 ms`, ekstraksi RTE `f64→f32` **p50 = `2,21 ms`**, **p95 = `4,76 ms`** (≤ `16,7 ms`!).
    - 1.000 entitas p95 = `0,014 ms`; 5.000 entitas p95 = `0,140 ms`.
    - 20× siklus simpan/buka `.drf`: `49.644 KB → 49.940 KB` (delta `+296 KB`).
  - `npm run build` (`tsc --noEmit && vite build`) — lolos (524 ms).
  - Playwright E2E Stage 1C — **`ALL_STAGE_1C_E2E_PASSED`** (`VIEWPORT_WIDTH_1280: 838`, 0 console/page/network error).
  - GitHub Actions CI run sebelumnya (`3927e0f`): **`success`** (`https://github.com/vanan4744-afk/draften/actions/runs/53108771531`).
- **Batasan tersisa (laporan jujur):**
  - `libwebkit2gtk-4.1-dev` **belum terpasang** di devbox Linux ini, sehingga build biner desktop `tauri build` belum dijalankan lokal (dijalankan di runner Ubuntu/Windows/macOS via `release.yml`).
  - `.github/workflows/release.yml` belum dipicu dari tag `v*` di GitHub.
  - Perangkat Windows, macOS, dan Android fisik belum diuji; **FPS GPU display/vsync** & **cold start desktop** belum diukur di hardware asli (baru metrik CPU/RTE & RSS).

### Tahap 2A — 2027-01-01
- **Keputusan arsitektur:**
  - Seluruh matematika 2D baru (`crates/dc-math/src/geom2d.rs`) memakai presisi `f64` dan toleransi terpusat `crates/dc-math/src/tolerance.rs`.
  - `EntityKind` di `dc-doc` diperluas dengan `Polyline2D`, `Arc2D`, `Ellipse2D`, `Polygon2D`, dan `Spline2D` (Catmull-Rom); fixture lama `sample_v0.drf` & `sample_v1.drf` tetap kompatibel penuh tanpa migrasi paksa.
  - Seluruh 10 tool modifikasi (`move`, `copy`, `rotate`, `scale`, `mirror`, `offset`, `trim`, `extend`, `fillet`, `chamfer`) dijalankan **100% lewat `CommandBus::execute`** dengan `InverseAction::Batch` sehingga operasi multi-entitas (seperti `Fillet` & `Chamfer`) dapat di-undo/redo sebagai **1 langkah atomik**.
  - Endpoint `POST /api/snap` pada `dc-server` melayani `find_osnap` (`endpoint`, `midpoint`, `center`, `quadrant`, `intersection`, `nearest`), dipadukan dengan `Ortho (F8)` & `Polar (F10)` tracking di viewport.
  - UI tetap bersih & modern: tab **Beranda** memakai `precisionPanelCompact` (16 tool, `docScrollW = 1280px`), seluruh 7 entitas & kontrol presisi penuh ada di tab **Gambar**, dan 10 tool modifikasi + hapus ada di tab **Ubah** (zero overflow di `1280×720`).
  - **0 dependensi eksternal baru** ditambahkan.
- **Bukti uji (Linux Ubuntu 24.04 + Chromium Playwright):**
  - `cargo fmt --all` — lolos.
  - `cargo clippy --workspace --all-targets -- -D warnings` — **0 error, 0 warning**.
  - `cargo test --workspace --all-targets` — **25 passed, 0 failed** (`dc-math`: 5, `dc-doc`: 2, `dc-cmd`: 6, `dc-io`: 5 + 2 `corrupt_corpus` + 1 `fixtures_regression`, `dc-render`: 3, `dc-server`: 1 termasuk uji `/api/snap`).
  - `npm run build` (`tsc --noEmit && vite build`) — lolos (610 ms, JS `100,81 KB`, CSS `13,57 KB`).
  - Playwright E2E `test_stage2a.py` (`1280×720`) — **`ALL_STAGE_2A_E2E_PASSED`** (regresi Tahap 1, semua 7 entitas 2D, 10 modify tool + atomic Undo/Redo Fillet, `/api/snap`, `F3`/`F8`/`F10`, switch ID↔EN, mode Sederhana, tema Gelap, `docScrollW: 1280`, 0 console/page/network error).
  - Screenshot nyata terverifikasi secara visual: `stage2a_home_clean.png`, `stage2a_draw_tab.png`, `stage2a_edit_tab.png`, `stage2a_dark_2d.png`.
- **Batasan tersisa (laporan jujur):**
  - Sub-item yang belum masuk 2A (`ray`, `xline`, `construction line`, `multi-line`, *NURBS* berbobot/knot penuh, `tangent`/`perpendicular` OSNAP, `break`/`join`/`array`) ditandai `sebagian` di `FEATURE_MATRIX.md`.
  - Interaksi klik mouse langsung di kanvas untuk tool modifikasi memakai parameter cepat deterministik (mis. `Rotate +90°`, `Scale ×1.25`, `Offset 10 mm`, `Fillet R=10 mm`, `Chamfer 10×10 mm`); nilai kustom bebas sudah tersedia via Command Line bawah (CLI).
  - Hanya diuji di **Linux Ubuntu 24.04 + Chromium Playwright** (belum Windows/macOS/Android fisik; `tauri build` lokal masih menunggu `libwebkit2gtk-4.1-dev` atau runner CI).
  - Commit Tahap 1C (`5e80d1b`) & Tahap 2A bersifat **lokal** (belum di-push ke `origin/main` sampai pengguna meminta).

### Tahap 2B — 2027-01-01
- **Status Git sebelumnya:** commit `5e80d1b` (1C) & `d9dd5cc` (2A) telah di-push ke `origin/main` (`3927e0f..d9dd5cc`).
- **Keputusan arsitektur:**
  - **100% kompatibel mundur** dengan `.drf` `v0` & `v1`: seluruh field baru (`Layer.linetype`, `Document.blocks`, `DocumentMetadata.layout_mode`, `DocumentMetadata.paper_layout`) memakai `#[serde(default)]`.
  - Modul baru [block.rs](file:///home/antigravity/vanan4744-afk/-DraftCore/crates/dc-doc/src/block.rs) mengelola definisi `BlockDef` & transformasi `BlockRef` rekursif (batas kedalaman aman `MAX_BLOCK_DEPTH = 8`).
  - `EntityKind` diperluas dengan `DimensionLinear`, `DimensionRadius` (`R`/`Ø`), `DimensionAngular`, `Text2D`, `Leader2D`, `Hatch2D` (5 pola + scanline clipper `f64` dengan batas `MAX_HATCH_LINES = 2000`), dan `BlockRef` — seluruh mutasi layer/block/anotasi/layout tetap wajib lewat `CommandBus::execute` dengan Undo/Redo penuh.
  - `dc-render` memancarkan `linetype` per segmen dan `RenderText` berkoordinat dunia `FloatingOrigin` RTE `f32`; viewport merender warna layer sejati (auto-terang untuk tinta default `#1C1C1E` pada tema gelap), masking latar tipis di belakang teks dimensi, serta **Paper Layout A4–A0** lengkap border margin jilid `20 mm`, etiket ISO/SNI, dan skala `1:N`.
  - Panel kiri memakai tab ringkas **`Objek | Layer | Blok`** agar lebar viewport tidak berkurang; tab **Beranda** tetap bersih (16 tool, `docScrollW = 1280px`).
  - **0 dependensi eksternal baru** ditambahkan.
- **Bukti uji (Linux Ubuntu 24.04 + Chromium Playwright):**
  - `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` — **0 error, 0 warning**.
  - `cargo test --workspace --all-targets` — **27 passed, 0 failed** (`dc-math`: 5, `dc-doc`: 2, `dc-cmd`: 7, `dc-io`: 5 + 2 `corrupt_corpus` + 1 `fixtures_regression`, `dc-render`: 4, `dc-server`: 1).
  - `npm run build` (`tsc --noEmit && vite build`) — lolos (`620 ms`, JS `125.92 kB`, CSS `16.28 kB`).
  - Playwright E2E `test_stage2b.py` (`1280×720`) — **`ALL_STAGE_2B_E2E_PASSED`**: regresi 1A–2A (`v0→v1`, Fillet undo/redo), 5 layer berwarna & `center` linetype + toggle visibility, 3 instansi blok `BautM10`, 5 tipe dimensi/teks/leader + hatch diagonal, Paper Layout A3 + etiket ISO/SNI + skala `1:2`, roundtrip simpan/muat `.drf`, tema Gelap, `ANNOTATE_RIBBON_METRICS: 1280/1280`, 0 console/page/network errors.
  - Screenshot nyata terverifikasi secara visual: `stage2b_model_layers.png`, `stage2b_paper_layout_a3.png`, `stage2b_dark_annotated.png`.
- **Batasan tersisa (laporan jujur):**
  - Sub-item yang belum masuk 2B ditandai `sebagian` di `FEATURE_MATRIX.md`: *freeze/filter/group* layer (`F-105`), *dynamic block/atribut/XRef* (`F-106`), *ordinate/baseline/chain* & *dimension style manager* (`F-107`), *paragraf/tabel/simbol/revisi cloud* (`F-108`), *gradient/auto-boundary pick/island* hatch (`F-109`), *autocomplete/math expression* CLI (`F-112`).
  - Klik `Dim`/`Hatch` pada tab `Anotasi` menempatkan contoh anotasi parametrik langsung via CLI/Command Bus (interaksi drag 2-titik dimensi khusus dapat disempurnakan setelah Tahap 2C); parameter bebas tersedia lengkap lewat CLI.
  - Hanya diuji di **Linux Ubuntu 24.04 + Chromium Playwright** (belum Windows/macOS/Android fisik; `tauri build` lokal masih menunggu `libwebkit2gtk-4.1-dev` / runner CI).

### Tahap 2C — 2027-01-01 (Penutup Tahap 2)
- **Status Git sebelumnya:** commit `6d81f62` (2B) telah di-push ke `origin/main` (`d9dd5cc..6d81f62`).
- **Keputusan arsitektur:**
  - Seluruh parser/writer **DXF**, **SVG**, **PDF vektor 1.4**, dan *bridge* subprocess **LibreDWG** ditulis **clean-room murni Rust** tanpa dependensi crate eksternal baru (**0 dependensi baru**; hanya menambah tautan internal `dc-io -> dc-render` agar tessellation hatch/dimensi/blok tidak terduplikasi).
  - **DXF (`crates/dc-io/src/dxf.rs`):** subset ASCII R12/AC1009 (`LINE`, `CIRCLE`, `ARC`, `POLYLINE`/`LWPOLYLINE`, `ELLIPSE`, `TEXT`, `LAYER`), menolak DXF biner, non-UTF-8, file berlebih, dan batas entitas.
  - **SVG (`crates/dc-io/src/svg.rs`):** ekspor ukuran fisik `mm` + margin jilid `20 mm` + etiket ISO/SNI; impor dilindungi `validate_svg_security()` yang memblokir `<!DOCTYPE`/`<!ENTITY`, `<script>`, `<foreignObject>`, `<iframe>`, `<object>`, `<embed>`, `<style>`, `<image>`, `<animate>`, `<handler>`, atribut `on*=`, dan URI eksternal/berbahaya (`http://`, `https://`, `file://`, `ftp://`, `javascript:`, `vbscript:`, `data:`, `xlink:href`), hanya mengizinkan string standar `xmlns="http://www.w3.org/2000/svg"`.
  - **PDF Vektor (`crates/dc-io/src/pdf.rs`):** writer PDF 1.4 murni Rust (`mm → pt = 72/25.4`), `MediaBox` akurat `A4–A0`, warna RGB layer, `dash pattern`, etiket ISO/SNI, font Helvetica Type1.
  - **DWG Bridge (`crates/dc-io/src/dwg_bridge.rs`):** isolasi lisensi GPL-3.0 ketat lewat subprocess `dwg2dxf`/`dxf2dwg` dengan timeout `30 s` dan deteksi jujur bila LibreDWG belum terpasang.
  - Endpoint server baru: `GET /api/dwg/status`, `POST /api/export`, `POST /api/import`. UI panel **`Ekspor / Impor 2D Aman`** ditempatkan rapi di tab **`Berkas`** (`docScrollW = 1280px`).
- **Bukti uji (Linux Ubuntu 24.04 + Chromium Playwright):**
  - `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` — **0 error, 0 warning**.
  - `cargo test --workspace --all-targets` — **34 passed, 0 failed** (termasuk `io_2d_security`: 7 tes baru mencakup 10 vektor XSS/XXE/SSRF SVG, penolakan DXF biner/UTF-8/size, fuzz mutasi deterministik DXF+SVG 1.000 iterasi, PDF `MediaBox [0 0 1190.551 841.890]`, dan `probe_libredwg`).
  - `npm run build` (`tsc --noEmit && vite build`) — lolos (`714 ms`, JS `128.85 kB`, CSS `16.28 kB`).
  - Playwright E2E `test_stage2c.py` (`1280×720`) — **`ALL_STAGE_2C_E2E_PASSED`**: ekspor DXF (`4.294 B`), SVG (`13.302 B`), PDF (`9.721 B`), penolakan `evil_xss.svg` HTTP `422`, render langsung SVG di Chromium, re-impor DXF (`42` entitas, `5` layer) & SVG, pesan jujur LibreDWG, regresi `v0→v1`, `FILE_TAB_METRICS: 1280/1280`, 0 console/page/network errors.
  - Screenshot nyata terverifikasi secara visual: `stage2c_file_tab_io.png`, `stage2c_svg_preview.png`, `stage2c_reimported_dxf.png`.
- **Batasan tersisa (laporan jujur):**
  - **LibreDWG belum terpasang** di VM Linux ini, sehingga konversi DWG nyata via subprocess belum diuji end-to-end (status & error `ToolNotInstalled` sudah teruji).
  - Impor DXF saat ini mem-parse geometri & nama layer dari `ENTITIES` (warna ACI/linetype dari `TABLES`, `BLOCK`/`DIMENSION` native, serta DXF biner belum).
  - **Impor PDF vektor**, *plot style* `CTB/STB`, dialog cetak OS, dan utilitas pembersih gambar `F-113` (`purge`/`overkill`/`audit`) belum diimplementasikan.
  - Hanya diuji di **Linux Ubuntu 24.04 + Chromium Playwright** (belum Windows/macOS/Android fisik; `tauri build` lokal masih menunggu `libwebkit2gtk-4.1-dev` / runner CI).
  - Open CASCADE (`occt`) belum terpasang lokal — perlu keputusan arsitektur/strategi build sebelum masuk **Tahap 3**.

### Persiapan Transisi `v0.2.0` & Arsitektur Tahap 3A–3D — 2027-01-01
- **Status Git sebelumnya:** commit `64efbc4` (Tahap 2C) telah di-push ke `origin/main` (`6d81f62..64efbc4`).
- **Persiapan rilis `v0.2.0`:**
  - Versi dinaikkan dari `0.1.0` → **`0.2.0`** secara konsisten di `Cargo.toml`, `apps/desktop/package.json`, `apps/desktop/src-tauri/Cargo.toml`, dan `apps/desktop/src-tauri/tauri.conf.json`.
  - `.github/workflows/release.yml` diperkeras: contoh input tag diperbarui ke `v0.2.0`, pembersihan keystore Android memakai `trap ... EXIT`, dan seluruh subdirektori artefak diratakan ke `release-files/` sebelum membuat `SHA256SUMS.txt` & draft release.
  - **Kesiapan installer `v0.2.0` diselesaikan (Opsi 1):**
    - Ikon aplikasi **Draften** 100% orisinal dibuat di `apps/desktop/src-tauri/icons/` (`icon.svg`, `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.ico` 16–256 px, `icon.icns` 16–1024 px) dan didaftarkan di `tauri.conf.json`.
    - Seluruh 15 perintah `#[tauri::command]` IPC di `apps/desktop/src-tauri/src/lib.rs` diselaraskan 1:1 dengan bentuk respons `dc-server` (`health_check`, `get_state`, `new_document`, `execute_command`, `undo_command`, `redo_command`, `begin_preview`, `accept_preview`, `cancel_preview`, `save_drf`, `load_drf`, `snap_query`, `dwg_status`, `export_file`, `import_file`).
    - `apps/desktop/src/api.ts` otomatis memakai `window.__TAURI__.core.invoke` saat berjalan di Tauri (`withGlobalTauri: true`, 0 dependensi npm baru) dan mempertahankan fallback `fetch('/api/*')` untuk dev/browser/Playwright.
    - **Bukti uji:** `rustfmt` & `cargo fmt --all -- --check` lolos; `cargo clippy --workspace --all-targets -- -D warnings` 0 warning; `cargo test --workspace --all-targets` **34 passed, 0 failed**; `npm --prefix apps/desktop run build` lolos (`542 ms`, JS `127.67 kB`); Playwright E2E ganda lolos (`TEST_1_HTTP_FALLBACK_PASSED` termasuk penolakan XSS SVG `422`, `TEST_2_TAURI_IPC_ALL_PASSED` dengan **0 kebocoran fetch `/api/*`**).
  - **Hasil run GitHub Actions `v0.2.0` pertama (`53122057489`, CI `53122057281` `success`):**
    - `Mandatory Quality & Security Gate`, `linux-x64` (`Draften_0.2.0_amd64.AppImage` 83,18 MiB + `.deb`), `windows-x64` (`Draften_0.2.0_x64-setup.exe` 2,34 MiB + `.msi` 3,50 MiB), `macos-x64` (`Draften_0.2.0_x64.dmg` 3,58 MiB), dan `Build Android APK` (skip bersih karena secret belum diisi) **semuanya `success` tanpa error kode**.
    - **`macos-arm64` dibatalkan oleh GitHub** setelah menunggu 15 menit (`"The job was not acquired by Runner of type hosted even after multiple attempts"` / kendala kapasitas runner `macos-latest` arm64).
    - **Perbaikan `.github/workflows/release.yml`:** ubah `macos-arm64` ke cross-compile `--target aarch64-apple-darwin` di runner `macos-15-intel` (yang terbukti tersedia & lolos 6m 23s), set `fail-fast: false`, dan tambahkan `timeout-minutes: 30`.
  - **Batasan jujur tersisa:** `cargo build` biner `draften-desktop` (`src-tauri`) tidak dijalankan lokal karena `libwebkit2gtk-4.1-dev` belum terpasang di VM Linux ini (sudah terverifikasi di runner CI Linux/Windows/macOS x64). Run Release `v0.2.0` (`53125873224`) **selesai `success` di seluruh 4 platform desktop** (`Draften_0.2.0_amd64.AppImage`/`.deb`, `Draften_0.2.0_x64-setup.exe`/`.msi`, `Draften_0.2.0_x64.dmg`, `Draften_0.2.0_aarch64.dmg` + `SHA256SUMS.txt`). Repositori GitHub telah resmi diganti nama menjadi `vanan4744-afk/draften` (2027-01-01).
- **Pembaruan rencana:**
  - Menambahkan **Bagian 10A** (polesan interaksi mouse 2D: *hover highlight*, *box/window multi-select*, *dynamic input* + 3 prioritas harian `sebagian`: `F-103`, `F-104`, `F-114`).
  - Menambahkan **Bagian 10B** (trait `GeometryKernel`, build/ukuran/packaging OCCT LGPL-2.1 dinamis, fallback Android, serta transisi Canvas 2D → `wgpu` 3D).
  - Memecah **Tahap 3** menjadi 4 subtahap: **3A**, **3B**, **3C**, dan **3D**.
- **Belum menulis kode Tahap 3A** — berhenti menunggu konfirmasi push `v0.2.0` / lanjut Tahap 3A.

### Hotfix `v0.2.1` (Audit Biner Windows `Draften_0.2.0_x64-setup.exe`) — 2027-01-01
- **Perbaikan portabilitas & shell Tauri v2:**
  - Menghapus seluruh path Linux hardcoded (`/home/antigravity/...`) dari `apps/desktop/src/` (`DEFAULT_SAVE_PATH`, `FIXTURE_V0_PATH`, `FIXTURE_V1_PATH`, tombol impor/ekspor).
  - Menambahkan **`tauri-plugin-dialog = "2"`** (MIT/Apache-2.0, tercatat di `LICENSES.md` + permission minimum `"dialog:default"` di `capabilities/default.json`) agar Save/Open `.drf` dan Import/Export DXF/SVG/PDF/DWG membuka dialog OS native (Windows Explorer / Finder / Linux portal), dengan fallback `<input type="file">` / Blob download via endpoint byte `/api/save-bytes`, `/api/load-bytes`, `/api/export-bytes`, `/api/import-bytes` di `dc-server` (MSRV 1.80 compatible).
  - Menambahkan argumen CLI **`"%1"`** (`std::env::args_os()`) di `apps/desktop/src-tauri/src/lib.rs` agar klik ganda file `.drf` (serta `.dxf`/`.svg`) langsung memuat dokumen saat aplikasi terbuka (`take_startup_notice()`).
  - Menambahkan dukungan **drag-and-drop** file `.drf`/`.dxf`/`.svg` ke kanvas (event native `WindowEvent::DragDrop` → `draften://file-dropped` + fallback HTML5 `drop`).
  - Merapikan sisa penamaan lama (`saveDcore` → **`saveDrf`**) dan menambahkan `"publisher": "Draften"` di `tauri.conf.json` (mencegah metadata NSIS `Draftendraften`).
  - Menambahkan tes regresi otomatis **`crates/dc-io/tests/no_hardcoded_paths.rs`** yang gagal bila ada string `/home/` atau `C:\` di `apps/desktop/src/`.
- **Invarian Arsitektur Tahap 3A:**
  - Menambahkan **Invarian 8–13** di `AGENTS.md` (`crates/dc-solver`, `TopoRef` + `BRepTools_History`, Document DAG inkremental, `try/catch` + `BRepCheck_Analyzer`, jalur mesh biner *zero-JSON* + renderer GPU nyata desktop, *Golden Geometry Regression Tests*).
- **Polesan Grid & Sumbu CAD:**
  - Tema default Terang & Gelap dirapikan ke palet **netral & bersih** (tanpa kesan kecokelatan/kusam) dengan kontrol warna terpisah untuk **Grid Minor**, **Grid Major**, **Sumbu X**, **Sumbu Y**, dan **Sumbu Z** (bilingual ID/EN + migrasi otomatis tema JSON lama).
  - **Grid adaptif multi-level** (`1–2–5 × 10^k`, hierarki `5×`/`10×`), **anti-blur `0.5 px` snapping** pada mode ortografik, **radial edge fade halus** pada mode `iso`/3D, **sumbu X merah / Y hijau / Z biru** melintasi `(0,0)`, serta penanda origin `(0,0)` bermask agar selalu terbaca jelas.
- **Bukti uji (Linux Ubuntu 24.04 + Chromium Playwright):**
  - `rustfmt --edition 2021` (`src-tauri/src/lib.rs`) & `cargo fmt --all -- --check`: lolos.
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 error, 0 warning**.
  - `cargo test --workspace --all-targets`: **35 passed, 0 failed** (termasuk `no_hardcoded_paths`).
  - `npm --prefix apps/desktop run build` (`draften-desktop-ui@0.2.1`): lolos (`622 ms`, JS `137.25 kB`, CSS `16.28 kB`).
  - Playwright E2E ganda: `V021_HTTP_E2E_PASSED (scrollW=1280)` (termasuk `/api/load-bytes` migrasi `v0→v1`, `/api/save-bytes`, `/api/export-bytes` DXF/SVG/PDF, 10 color picker terpisah) & `V021_TAURI_DIALOG_CLI_DROP_PASSED` (`dialog.save`/`dialog.open`, `take_startup_notice`, `draften://file-dropped`, 0 kebocoran `/api/*`).
  - Screenshot nyata terverifikasi: `v021_light_iso_grid.png`, `v021_light_top_ortho.png`, `v021_dark_iso_grid.png`, `v021_dark_top_adaptive.png`, `v021_theme_settings_axes.png`, `v021_file_tab_clean.png`.
- **Batasan jujur tersisa:** kompilasi biner desktop `src-tauri` dengan `tauri-plugin-dialog` belum dijalankan lokal (`libwebkit2gtk-4.1-dev` tidak terpasang di VM Linux) — verifikasi penuh Windows/Linux/macOS akan berjalan di GitHub Actions saat tag `v0.2.1` di-push. Belum diuji fisik di Windows Explorer / Finder / Android.

### Hotfix `v0.2.2` (Fix Runtime Dialog & Event IPC WebView2) — 2027-01-01
- **Akar masalah audit biner `Draften_0.2.1_x64-setup.exe`:**
  - `api.ts` sebelumnya bergantung pada global `window.__TAURI__.dialog` & `window.__TAURI__.event`, namun `window.__TAURI_INTERNALS__.invoke` tidak otomatis menyediakan sub-objek plugin tersebut tanpa paket JS plugin Tauri v2, sehingga tombol dialog & listener drag-and-drop tidak aktif di Windows nyata.
- **Perbaikan:**
  - Memasang paket resmi **`@tauri-apps/api@2.13.0`** & **`@tauri-apps/plugin-dialog@2.9.0`** (MIT/Apache-2.0, `npm audit`: 0 vulnerabilities, tercatat di `LICENSES.md`).
  - Memperbarui [api.ts](file:///home/antigravity/vanan4744-afk/-DraftCore/apps/desktop/src/api.ts) agar langsung memanggil `invoke` (`@tauri-apps/api/core`), `listen` (`@tauri-apps/api/event` → `plugin:event|listen`), serta `open`/`save` (`@tauri-apps/plugin-dialog` → `plugin:dialog|open` & `plugin:dialog|save`), dan menghapus `withGlobalTauri: true` dari `tauri.conf.json`.
  - Menaikkan versi ke **`0.2.2`** di seluruh manifest (`Cargo.toml`, `package.json`, `src-tauri/Cargo.toml`, `tauri.conf.json`).
- **Bukti uji:**
  - `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`: **0 error, 0 warning**.
  - `cargo test --workspace --all-targets`: **35 passed, 0 failed** (termasuk `no_hardcoded_paths`).
  - `npm --prefix apps/desktop run build`: lolos (`704 ms`, JS `138.57 kB`, CSS `16.28 kB`).
  - Playwright E2E ketat **tanpa `window.__TAURI__`** (hanya `window.__TAURI_INTERNALS__` + `transformCallback`): **`V022_STRICT_TAURI_INTERNALS_E2E_PASSED`** — `plugin:dialog|save` ×4, `plugin:dialog|open` ×4, `plugin:event|listen` (`draften://file-dropped` → `load_drf` & `import_file`), `take_startup_notice`, **0 kebocoran fetch `/api/*`**.
  - Draft Release `v0.2.2` (`53137159840`, CI `53137159569` `success`) telah **diverifikasi langsung di Windows nyata oleh pengguna** (dialog native, drag-and-drop, dan startup CLI terkonfirmasi).

### Tahap 3A (Fondasi 3D, Solver `f64`, DAG + `TopoRef`, Jalur Biner `DRFM` & WebGL2/`wgpu`) — 2027-01-01
- **Keputusan arsitektur & cakupan selesai:**
  1. **`FEATURE_MATRIX.md`:** menambahkan kolom **`Target Rilis`** (`62 V1.0` vs `74 V2.0+` = `136/136` baris utuh tanpa penghapusan).
  2. **`crates/dc-solver` (clean-room `f64`, 0 GPL/AGPL):** damped Levenberg–Marquardt dengan toleransi terpusat `SKETCH_SOLVER_TOL`, membedakan eksplisit 4 status: `UnderConstrained`, `FullyConstrained`, `OverConstrained`, dan **`Conflicting`** (residual akhir > `SKETCH_SOLVER_TOL`, teruji kasus konflik 10 mm vs 20 mm pada segmen sama).
  3. **Document DAG & Persistent Naming (`dc-doc` + `dc-cmd`):** `TopoRef` (FNV-1a 64-bit) + `HistoryMapping` (`Modified`/`Generated`/`Deleted`), `FeatureDag` (Kahn's `topo_order`, tolak siklus, evaluasi ulang inkremental), perintah `AddSolidPrimitive`, `UpdateSolidPrimitive`, `DeleteFeature`, `SetParameter` lewat `CommandBus::execute` lengkap Undo/Redo.
  4. **Kernel 3D terisolasi (`crates/dc-kernel-ffi` + `native/occt-bridge/`):** trait `GeometryKernel`, backend default pure-Rust `AnalyticalKernel` (2-manifold `V - E + F = 2`, `TessellationCache` per hash bentuk), stub dinamis C++20 `occt-bridge` (LGPL-2.1, wajib `try/catch (...)` di seluruh batas `extern "C"`, `BRepCheck_Analyzer`, hook `BRepTools_History`).
  5. **Jalur Render 3D Biner *Zero-JSON* (`dc-render`, `dc-server`, `src-tauri`, `webgl3d.ts`):** format biner little-endian **`DRFM`** (`48`-byte header + `f32` RTE + normal + RGBA8 + `face_ids` + indeks segitiga/tepi) dikirim sebagai raw bytes via **`tauri::ipc::Response`** (Tauri v2) & `application/octet-stream` (`/api/mesh-binary`), dirender **WebGL2 3D** nyata (depth test, key+hemisphere+specular shading, sharp edge overlay, orbit/zoom/pan, fallback Canvas 2D hanya bila WebGL2 gagal), **BVH AABB** Möller–Trumbore ray-pick (`/api/pick3d`, `pick_3d_ray`), serta pipeline **`dc-render/src/gpu_3d.rs` (`wgpu` `Depth32Float`)** compile-verified di balik `--features native-wgpu`.
  6. **UI `Model 3D` & Dock `Fitur` (DAG):** tombol `Balok`, `Silinder`, `Bola`, `Kerucut`, `Mode 2D/3D`, panel `Solver Sketsa` (`Under`/`Fully`/`Over`/`Konflik`), tab dock ke-4 `Fitur` (recompute counter, cache hit/miss, `ev:N`, tombol `+10 mm`, hapus, kartu status solver). `Beranda` tetap bersih tanpa horizontal overflow (`1280/1280`).
- **0 dependensi eksternal baru** (seluruh crate baru murni internal workspace).
- **Bukti uji:**
  - `rustfmt --edition 2021 --check apps/desktop/src-tauri/src/lib.rs` & `cargo fmt --all -- --check`: lolos.
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 error, 0 warning**.
  - `cargo test --workspace --all-targets`: **48 passed, 0 failed** (seluruh regresi lama + `5` `dc-solver` + `6` `golden_geometry.rs` + `2` `dc-render` `DRFM`/`BVH`).
  - `cargo check -p dc-render --features native-wgpu`: **lolos** (`3,02 s`).
  - `cmake` build `native/occt-bridge` (`libdraften_occt_bridge.so`, C++20 `-Wall -Wextra -Wpedantic`): **lolos, 0 warning** (mode stub karena OCCT belum terpasang).
  - `npm --prefix apps/desktop run build`: **lolos** (`901 ms`, JS `163,67 kB`, CSS `18,13 kB`).
  - Playwright E2E WebGL2 (`SwiftShader`): `WebGL2 3D · 1228 tri · 40768 B`, `Fitur4 -> Fitur3 -> Fitur4` (Undo/Redo), `Recompute DAG: 5 | Cache 53/62 -> 6 | Cache 57/66`, `BVH Hit · Face #486067692 · 185.5 mm (tri 1139)`, `Solver Sketsa: KONFLIK (err=5.00 mm) | eq=3 · var=2 · rank=2 · dof=0`, **12× `200 application/octet-stream`**, **0 console/page error**, `1280/1280`.
  - Screenshot nyata: `stage3a_light_3d_shaded.png`, `stage3a_light_3d_orbited.png`, `stage3a_solver_conflicting.png`, `stage3a_dark_3d_shaded.png`.
- **Batasan jujur tersisa:**
  - Library **Open CASCADE (OCCT)** belum terpasang di VM Linux lokal sehingga `native/occt-bridge` diverifikasi dalam mode stub; `F-201` tetap `sebagian`.
  - `libwebkit2gtk-4.1-dev` belum terpasang di VM Linux sehingga biner desktop `src-tauri` Tahap 3A belum di-compile lokal (perintah IPC `get_scene_mesh_binary` siap diverifikasi di GitHub Actions).
  - Uji fisik di Windows/macOS/Android untuk Tahap 3A belum dijalankan.
  - **Berhenti menunggu persetujuan eksplisit pengguna sebelum masuk Tahap 3B.**

### Tahap 3B (`F-202` — Sketcher Parametrik Interaktif & Constraint Solver Lengkap) — 2027-01-01
- **Verifikasi CI Tahap 3A & `src-tauri`:**
  - `acdae07` di-push ke `origin/main` → CI **`53143506582` `success`**.
  - Job **`tauri-check`** (`cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml`) ditambahkan di `.github/workflows/ci.yml` (`e0823e6`) → CI **`53143704859` `success` di ketiga job** (`UI Build` 9s, `Rust Core` 48s, **`Tauri v2 Shell Compile Check (src-tauri)`** 1m27s termasuk `get_scene_mesh_binary`).
- **Fitur Tahap 3B selesai:**
  1. **`crates/dc-solver` lengkap (`f64`, clean-room, 0 GPL):** menambah constraint **`Tangent`**, **`Concentric`**, **`Angle`**, dan **`Midpoint`** (total 13 jenis constraint), guard anti-`NaN`/`Inf` pada residual & Jacobian (`SolverError::NumericalInstability` + proteksi segmen panjang nol), serta uji konvergensi non-linear dari tebakan awal meleset.
  2. **Detektor profil tertutup (`crates/dc-solver/src/profile.rs`):** `detect_closed_loops` (lingkaran & siklus garis/busur dengan toleransi terpusat `MERGE_TOL_MM` / `AREA_EPS_MM2`, menghitung `signed_area_mm2`, `perimeter_mm`, `winding`), siap dipakai `Extrude`/`Revolve` di Tahap 3C.
  3. **`SketchFeature` di Document DAG & `.drf` (`crates/dc-doc/src/sketch.rs`, `dag.rs`, `dc-cmd`):** `SketchPlane` (`XY`, `XZ`, `YZ`, `PlanarFace { target: TopoRef, ... }`), `AddSketchFeature` & `UpdateSketchFeature` lewat `CommandBus::execute` dengan auto-solve + Undo/Redo atomik + kompatibilitas mundur `.drf` (`#[serde(default)]`).
  4. **Endpoint & IPC live solve:** `POST /api/sketch/solve` (`dc-server`) & `#[tauri::command] solve_sketch_payload` (`src-tauri`).
  5. **UI Sketch Mode Interaktif (`apps/desktop/src/sketcher.ts`):** pilih bidang (`XY`/`XZ`/`YZ`/`Face`), gambar (`Pilih` drag titik, `Garis`, `Persegi` auto-H/V, `Lingkaran`, `Busur`), toolbar 11 constraint + `Konflik`, warna status langsung di kanvas (**biru** = `UnderConstrained`, **hijau** = `FullyConstrained`, **kuning** = `OverConstrained`, **merah** = `Conflicting` + sorotan badge/segmen penyebab konflik), arsiran transparan profil tertutup, `Simpan DAG`, dan tombol `Edit Sketsa` di tab dock **`Fitur`**.
- **0 dependensi eksternal baru.**
- **Bukti uji:**
  - `rustfmt --edition 2021 apps/desktop/src-tauri/src/lib.rs` & `cargo fmt --all` & `cargo clippy --workspace --all-targets -- -D warnings`: **0 error, 0 warning**.
  - `cargo test --workspace --all-targets`: **54 passed, 0 failed** (`10` `dc-solver`, `8` `dc-cmd` termasuk `stage_3b_sketch_feature_solves_detects_loops_and_undoes`, `6` `golden_geometry.rs`, `6` `dc-render`, `24` regresi lainnya).
  - `npm --prefix apps/desktop run build`: **lolos** (`1.55s`, JS `187.86 kB`, CSS `18.76 kB`).
  - Playwright E2E WebGL2/Canvas (`1280×760`): **`STAGE3B_E2E_PASSED`** — `XY · FULLY · 1 profil (2400 mm²)`, `Fitur1`, gambar lingkaran → `XY · UNDER DOF=3 · 2 profil (2714 mm²)`, `Konflik` → `XY · KONFLIK err=12.50mm · 2 profil (3214 mm²)`, Undo/Redo `Fitur0 -> Fitur1`, Dark `XZ · FULLY · 1 profil (2400 mm²)`, **`overflow: [1280,1280]`**, **`console: []`, `page: []`, `net: []`**.
  - Screenshot nyata: `stage3b_sketch_light_fully.png`, `stage3b_sketch_light_under_circle.png`, `stage3b_sketch_light_conflict.png`, `stage3b_sketch_dark_fully.png`.
- **Batasan jujur tersisa:**
  - OCCT belum terpasang di VM Linux lokal (`F-201` tetap `sebagian`).
  - `src-tauri` dengan perintah baru `solve_sketch_payload` belum di-compile lokal (`libwebkit2gtk-4.1-dev` tidak ada di VM); akan terverifikasi otomatis oleh job `tauri-check` saat di-push.
  - Uji fisik di Windows/macOS/Android untuk Tahap 3B belum dijalankan.
  - **Berhenti menunggu persetujuan eksplisit pengguna sebelum masuk Tahap 3C.**

### Tahap 3C-1 (Inti Parametrik 3D: `Extrude` Pad/Cut, `Revolve`, Boolean, `Fillet`/`Chamfer`, `TopoRef` Anti-TNP & Uji OpenCASCADE Nyata) — 2027-01-01
- **Verifikasi CI Tahap 3B:**
  - Commit `de82d0d` di-push ke `origin/main` → GitHub Actions CI run **`53146412757` `success` di seluruh 3 job** (`Rust Core` 1m2s, `TypeScript & Vite UI Build` 9s, `Tauri v2 Shell Compile Check (src-tauri)` 1m49s termasuk `solve_sketch_payload`).
- **Keputusan arsitektur & cakupan selesai:**
  1. **Node Parametrik Baru di Document DAG & Command Bus (`crates/dc-doc/src/dag.rs`, `crates/dc-cmd`):**
     - Menambah `ExtrudeFeature` (`ExtrudeOp::Pad | Cut`, `depth_mm`, `target_solid`), `RevolveFeature` (`RevolveAxis::SketchY | SketchX | Custom`, `angle_rad`), `BooleanFeature` (`Union | Subtract | Intersect`), dan `EdgeModifyFeature` (`Fillet { radius_mm, segments } | Chamfer { distance_mm }`, `target_edges: Vec<TopoRef>`).
     - Otomatis merangkai `depends_on` di DAG (termasuk ketergantungan implisit `SketchPlane::PlanarFace` ke node pemilik `target.feature_id`) dengan penolakan siklus dan evaluasi ulang inkremental.
     - Seluruh mutasi berjalan eksklusif lewat `CommandBus::execute` (`AddExtrudeFeature`, `UpdateExtrudeFeature`, `AddRevolveFeature`, `AddBooleanFeature`, `AddEdgeModifyFeature`) lengkap dengan `InverseAction` Undo/Redo atomik dan kompatibilitas mundur `.drf` (`#[serde(default)]`).
  2. **Evaluator Solid DAG & Anti-TNP `PlanarFace` (`crates/dc-kernel-ffi/src/eval.rs`, `csg.rs`, `analytical.rs`):**
     - `evaluate_dag_solids` mengeksekusi pohon fitur dalam urutan topologis, melacak body yang dikonsumsi (`consumed`) vs body aktif (`active_bodies`), dan memetakan ulang `SketchPlane::PlanarFace` secara dinamis lewat kecocokan `TopoRef` eksak, peran semantik (`top_cap`, `bottom_cap`, `side_face`), maupun rantai `HistoryMapping` sehingga sketsa di muka atas ikut bergeser akurat saat dimensi dasar diubah.
     - Mesin BSP CSG clean-room `f64` (`crates/dc-kernel-ffi/src/csg.rs`) menggunakan konstanta toleransi terpusat `CSG_PLANE_EPS_MM = 1e-5` di `dc-math::tolerance`, pengelasan T-junction (`csg_solid_to_mesh`), dan validator `verify_manifold` sadar-genus (`V - E + F = 2 - 2g` per komponen terhubung, `unmatched == 0`, `over_shared == 0`, bebas *pinch-vertex*).
  3. **Bridge Dinamis C++20 OpenCASCADE Asli & Job CI `occt-bridge-check` (`native/occt-bridge`, `crates/dc-kernel-ffi/src/ffi.rs`, `.github/workflows/ci.yml`):**
     - Menambahkan fungsi C ABI `dc_occt_extrude_profile`, `dc_occt_revolve_profile`, `dc_occt_boolean` (`BRepAlgoAPI_Fuse/Cut/Common` + `BRepTools_History::IsRemoved`), `dc_occt_fillet_edges` (`BRepFilletAPI_MakeFillet`), dan `dc_occt_chamfer_edges` (`BRepFilletAPI_MakeChamfer`) — seluruhnya dibungkus `try/catch` ketat dan divalidasi `BRepCheck_Analyzer`.
     - `crates/dc-kernel-ffi/build.rs` hanya menautkan `draften_occt_bridge` bila `--features occt` diaktifkan, sehingga build default (`cargo test --workspace`) tetap 100% bebas ketergantungan wajib C++/OCCT.
     - Menambahkan job terpisah **`occt-bridge-check`** di `.github/workflows/ci.yml` (SHA-pinned, `permissions: contents: read`, memasang `libocct-modeling-algorithms-dev`, `libocct-data-exchange-dev`, `libtbb-dev` di `ubuntu-latest`, membangun `native/occt-bridge` dengan `-DDRAFTEN_REQUIRE_OCCT=ON`, lalu menjalankan `clippy` dan `cargo test -p dc-kernel-ffi --features occt`).
  4. **Ray-Picking 3D Ber-`TopoRef` & UI Tab `Model 3D` (`crates/dc-render/src/bvh.rs`, `apps/desktop/src/`):**
     - `pick_scene_ray` kini mengembalikan `normal`, `topo_ref`, dan `face_origin_mm` dari muka solid aktif sehingga tombol **`Muka`** (`sketch-top-face`) langsung membuka sketsa 2D pada muka planar hasil `Extrude`/primitif via `TopoRef`.
     - Tab `Model 3D` menampilkan panel **`Parametrik 3D`** (`Sketsa`, `Muka`, `Ekstrusi`, `Potong`, `Revolve`, `2D/3D`) dan **`Boolean & Tepi`** (`Gabung`, `Kurang`, `Irisan`, `Fillet`, `Chamfer`) dalam satu baris bersih tanpa horizontal overflow (`scrollWidth = 1280px`), dilengkapi perintah CLI (`extrude`/`ekstrusi`, `cut`/`potong`, `revolve`, `union`/`gabung`, `subtract`/`kurang`, `intersect`/`irisan`, `fillet3d`, `chamfer3d`, `box`, `cyl`) dan urutan pohon dock **`Fitur`** sesuai urutan topologis DAG.
- **0 dependensi crate Rust / paket npm baru** pada build default.
- **Bukti uji (Linux Ubuntu 24.04 + OpenCASCADE 7.6.3 + Chromium WebGL2):**
  - `cargo fmt --all -- --check` & `rustfmt --edition 2021 --check apps/desktop/src-tauri/src/lib.rs`: **lolos**.
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 error, 0 warning**.
  - `cargo check -p dc-render --features native-wgpu`: **lolos**.
  - `cargo test --workspace --all-targets` (default non-OCCT): **59 passed, 0 failed** (`dc-cmd`: 9 termasuk `stage_3c1_parametric_feature_commands_undo_redo`, `golden_geometry`: 10 termasuk **`golden_parametric_chain_extrude_topface_sketch_cut_three_edits`** dengan 3× edit dimensi berturut-turut `(60×40 → 80×50 → 100×60 → 55×42)` yang memverifikasi Euler `0` genus-1 watertight, galat volume/luas `< 0,4%`, selubung dinding lubang 96-gon, posisi pusat lubang `< 1e-4 mm`, & `eval_count == 1` pada node tidak terdampak; plus tes golden `Revolve`, `Boolean`, dan `Fillet`/`Chamfer`).
  - Build CMake `native/occt-bridge` mode stub maupun mode OpenCASCADE 7.6.3 asli (`-DDRAFTEN_REQUIRE_OCCT=ON`): **lolos, 0 warning**.
  - `cargo clippy -p dc-kernel-ffi --features occt --all-targets -- -D warnings` & `cargo test -p dc-kernel-ffi --features occt`: **11 passed, 0 failed** (termasuk **`occt_real_parametric_chain_boolean_fillet_chamfer`** pada B-Rep OpenCASCADE asli).
  - `npm --prefix apps/desktop run build`: **lolos** (`827 ms`, JS `203,55 kB`, CSS `18,76 kB`).
  - Playwright E2E WebGL2 (`1280×720`): **`STAGE3C1_E2E_ALL_PASSED`** — rantai `Sketsa 1` → `Extrude 2` → sketsa `PlanarFace` `Sketsa 3` → `Cut 4` (`1.578 tri`) → edit `+5 mm` (`23,0 mm`, lubang `TopoRef` tetap utuh) → `Fillet R3.0` (`2.352 tri`) → Undo/Redo → simpan/muat `.drf` (5 node DAG utuh) → showcase tema Gelap (`Boolean Subtract`, `Intersect`, `Chamfer 3.0`, `Boolean Union`, `Revolve 360°` torus `6.914 tri`), **36 paket biner `DRFM`** (hingga `709.920 B`), `scroll_widths: [1280, 1280, 1280]`, **0 console/page/network error**.
  - Screenshot nyata terverifikasi visual: `stage3c1_extrude_cut_light.png`, `stage3c1_parametric_showcase_dark.png`.
- **Batasan jujur tersisa:**
  - Backend default murni-Rust (`AnalyticalKernel`) memodelkan silinder/lingkaran/fillet sebagai polihedron faset berpresisi tinggi (96 segmen, watertight 2-manifold); representasi B-Rep analitik/NURBS eksak aktif ketika dikompilasi dengan `--features occt`.
  - Fitur Tahap 3C lanjutan (*Sweep, Loft, Hole, Rib, Shell, Draft, Pattern, Boolean Split, Direct Modeling push/pull/offset face, Konfigurasi/Part Families, Tabel Desain, Top-down skeleton*) dijadwalkan pada **Tahap 3C-2**, sehingga `F-203` dan `F-205` ditandai jujur `sebagian`.
  - `libwebkit2gtk-4.1-dev` belum terpasang di VM Linux lokal sehingga `src-tauri` (`pick_3d_ray`) dan job CI baru `occt-bridge-check` baru akan berjalan di runner GitHub Actions setelah commit Tahap 3C-1 di-push atas persetujuan pengguna.
  - Uji fisik pada perangkat Windows, macOS, dan Android untuk Tahap 3C-1 belum dilakukan.
  - **Commit disimpan lokal — berhenti menunggu konfirmasi eksplisit pengguna sebelum push ke `origin/main` dan lanjut ke Tahap 3C-2.**

### Tahap 3C-UX (Mesin Papan Gambar `0.001×–10.000×`, 3 Profil Ruang Kerja, DAG Rollback/Suppress & WebGL2 Studio 3D) — 2027-01-02
- **Verifikasi CI Tahap 3C-1:**
  - Commit `31310f7` di-push ke `origin/main` → GitHub Actions CI run **`53226193970` `success` di seluruh 4 job** (`Rust Core`, `UI Build`, `Tauri v2 Shell Compile Check (src-tauri)`, dan **`occt-bridge-check`** dengan OpenCASCADE asli).
- **Keputusan arsitektur & fitur Tahap 3C-UX selesai (100% clean-room, 0 tombol palsu, 0 nama merek kompetitor):**
  1. **Mesin Papan Gambar Super Halus (`apps/desktop/src/viewport.ts`, `dc-cmd/src/osnap.rs`, `dc-doc/src/entity.rs`):**
     - Zoom-to-cursor proporsional **`0.001×` hingga `10.000×`** (halus pada mouse wheel & trackpad), grid adaptif *cross-fade* bertahap (`opacity fade` tanpa lompat/berkedip).
     - Smart Snap lengkap (`END` kotak, `MID` segitiga, `CEN` lingkaran, `INT` silang, `PERP` siku-siku, `TAN`), garis bantu *alignment tracking* tak hingga (`0°/15°/30°/45°/90°`), **Dynamic Input** (panjang/radius & sudut dekat kursor, `Tab` pindah kolom), **full crosshair**, serta seleksi kotak 2 arah (**Window** biru solid kiri→kanan, **Crossing** hijau putus-putus kanan→kiri).
     - Entitas **`Xline2D`** (*Garis Konstruksi*) & **`Ray2D`** non-cetak dan non-extrude (`RenderScene.guides`, dikecualikan dari PDF/SVG/DXF & Paper Layout).
     - Ketik perintah langsung dari kanvas (`L`, `PL`, `REC`, `C`, `XL`, `RAY`, `M`, `CO`, `RO`, `TR`, `EX`, `F`, `O`, `DI`, `MA` + `Space`/`Enter`; `Space` saat idle mengulang perintah terakhir; `Esc` batal).
  2. **Tiga Profil Ruang Kerja Berbagi Satu `.drf` (`apps/desktop/src/main.ts`, `styles.css`, `i18n.ts`):**
     - **`Default` (`default_3d` — 3D Parametrik Pro):** Resource Bar vertikal kiri ramping (*collapsible*), **Pohon Fitur DAG** dengan ***Rollback Bar*** (`SetDagRollback`), ***Suppress/Unsuppress*** (`SetFeatureSuppressed`), dan sorot otomatis **`INDUK` / `TURUNAN`**.
     - **`Default — Fokus 2D` (`default_2d`):** Estetika modern Draften dengan tab 2D lengkap (**Gambar**, **Ubah**, **Anotasi**, **Layer & Blok**, **Ukur & Pembersih**, **Ruang Kertas & Cetak**, **Berkas**, **AI**) dan status bar bawah **`GRID F7 | ORTHO F8 | POLAR F10 | OSNAP F3 | DYN F12`**.
     - **`Klasik 2D` (`classic_2d`):** Ribbon horizontal padat di atas (dioptimalkan agar tombol `Pas Layar` muat penuh di `1280px`), toolbar vertikal **`GBR` & `UBAH`** di kiri, panel properti ringkas di kanan, command line multi-baris di bawah, dan preset **kanvas gelap `#212830`** non-destruktif (tidak mengubah token tema Mode Default). Istilah orisinal Draften: **Blok Berparameter**, **Pembersih Gambar**, **Alat Cepat**, **Salin Gaya**.
  3. **Viewport 3D WebGL2 Studio (`apps/desktop/src/webgl3d.ts`):**
     - Sakelar **Perspektif / Ortografik 3D** dengan *ray-picking* akurat di kedua mode, animasi kamera **ViewCube** mulus (`~250 ms`), pencahayaan studio **3-titik** (*key + fill + rim*), *soft elliptical ground shadow*, lantai grid 3D *radial distance fade*, garis tepi tegas (*crease edges*), *per-face hover/selection highlight* (`uint a_face_id`), dan ***Floating Context Toolbar*** 5 tombol (*Sketsa Muka*, *Ekstrusi*, *Potong*, *Fillet*, *Ukur*).
- **0 dependensi crate Rust / paket npm baru.**
- **Bukti uji (Linux Ubuntu 24.04 + OpenCASCADE 7.6.3 + Chromium WebGL2):**
  - `cargo fmt --all -- --check` & `rustfmt --edition 2021 --check apps/desktop/src-tauri/src/lib.rs`: **lolos**.
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 error, 0 warning**.
  - `cargo check -p dc-render --features native-wgpu`: **lolos**.
  - `cargo test --workspace --all-targets`: **61 passed, 0 failed** (termasuk tes baru `stage_3c_ux_xline_ray_perp_tangent_clean_suppress_rollback` di `dc-cmd` dan `dag_suppress_and_rollback_preserve_manifold_bodies` di `golden_geometry.rs`).
  - Build CMake `native/occt-bridge` + `cargo test -p dc-kernel-ffi --features occt` (OpenCASCADE 7.6.3 asli): **12 passed, 0 failed**.
  - `npm --prefix apps/desktop run build`: **lolos** (`1.06s`, CSS `28.57 kB`, JS `279.23 kB`).
  - Playwright E2E WebGL2 (`1280×760` + `390px` mobile): **`STAGE3C_UX_E2E_ALL_PASSED`** — `32` paket biner `DRFM` (`/api/mesh-binary`), `final_entities: 7`, `final_dag_nodes: 5`, `final_guides: 2` (`XLine` + `Ray`), `mobile_scroll_width: 390`, **`console_errors: []`, `page_errors: []`, `net_errors: []`**.
  - Screenshot nyata terverifikasi visual: `stage3c_ux_default3d_light.png`, `stage3c_ux_default3d_dark.png`, `stage3c_ux_focus2d_light.png`, `stage3c_ux_focus2d_dark.png`, `stage3c_ux_classic2d_light_ui.png`, `stage3c_ux_classic2d_dark.png`.
- **Batasan jujur tersisa:**
  - Fitur yang belum dibangun (seperti *Sweep*, *Loft*, *Shell*, *Pattern*, *Direct Modeling*, *Break/Join/Array*, *Atribut/XRef*, *Plot CTB/STB*) diberi lencana tahap jujur (`aria-disabled="true"` / non-palsu) sesuai `FEATURE_MATRIX.md`.
  - `libwebkit2gtk-4.1-dev` tidak tersedia di VM Linux lokal sehingga biner `src-tauri` desktop diverifikasi lewat job CI `tauri-check` saat push.
  - Uji fisik pada perangkat Windows, macOS, dan Android untuk Tahap 3C-UX belum dilakukan.
  - **Commit disimpan lokal — berhenti menunggu konfirmasi eksplisit pengguna sebelum push / rilis `v0.3.0`.**


