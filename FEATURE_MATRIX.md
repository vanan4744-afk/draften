# FEATURE_MATRIX.md — Peta Kemampuan Fungsional Draften

> Legend status: **`belum`** | **`sebagian`** | **`selesai`** | **`teruji`**  
> Aturan: proyek belum selesai selama masih ada baris yang belum berstatus `teruji`. Fitur yang memerlukan lisensi/perangkat keras/bridge eksternal ditandai jujur di kolom **Catatan / Lisensi / Bridge**.  
> Semua kemampuan dari aplikasi CAD referensi dunia (Siemens NX, SolidWorks, AutoCAD, nanoCAD, LibreCAD, MendyCAD, MecAgent, OpenSCAD, CATIA, dll.) dipetakan berdasarkan **FUNGSI**, bukan merek.

---

## A. Fondasi Inti, Presisi, File & Distribusi (Tahap 1)

| ID | Fungsi / Kemampuan | Tahap | Target Rilis | Status | Catatan / Lisensi / Bridge |
|---|---|---|---|---|---|
| F-001 | Struktur monorepo Rust + Tauri v2 + TypeScript + CI build/test | 1A | `V1.0` | sebagian | Workspace Rust (7 crate) + Vite/TS + `src-tauri` scaffold + CI remote `success`; build desktop penuh butuh `webkit2gtk-4.1`/runner |
| F-002 | Kernel matematika & koordinat double precision (`f64`) | 1A | `V1.0` | teruji | `dc-math` unit test lulus (Linux) |
| F-003 | Floating origin / origin offset (RTE `f32` hanya untuk GPU) | 1A | `V1.0` | teruji | Uji UTM jutaan meter lulus di `dc-math` & `dc-render` |
| F-004 | Satuan internal tunggal (`mm`) + konversi tampilan (`mm/cm/m/in/ft`) | 1A | `V1.0` | teruji | `dc-math::units` & switch UI `mm↔cm` lulus |
| F-005 | Konfigurasi toleransi geometri terpusat & terdokumentasi | 1A | `V1.0` | teruji | `crates/dc-math/src/tolerance.rs` |
| F-006 | Definisi kertas A4–A0 & proyeksi sudut 1 (ISO/SNI) / sudut 3 (ANSI) | 1A | `V1.0` | teruji | `dc-doc::drafting` lulus |
| F-007 | Unified Command Bus (satu jalur mutasi semua sumber) | 1A | `V1.0` | teruji | `dc-cmd::bus` + `dc-server` API lulus |
| F-008 | Undo/Redo berbasis transaksi (dibatasi ruang penyimpanan) | 1A | `V1.0` | teruji | Uji 1.200 langkah, grouped tx & tombol UI lulus |
| F-009 | Mode transaksi Pratinjau → Terima / Batal | 1A | `V1.0` | teruji | Unit test + uji UI Preview Cancel lulus |
| F-010 | Rekaman & pemutaran macro berbasis Command Bus | 1A | `V1.0` | teruji | Record, JSON round-trip & replay 1 undo lulus |
| F-011 | Format native `.drf` berversi + migrasi otomatis + fixture uji | 1A | `V1.0` | teruji | Rename ke `.drf` selesai; `sample_v0.drf` & `sample_v1.drf` teruji lewat UI |
| F-012 | Atomic save (temp + fsync + checksum + rename), backup, & autosave/recovery | 1A | `V1.0` | teruji | `.bak`, SHA-256, & save `.drf` lewat UI lulus |
| F-013 | Jendela utama default sesuai suasana gambar referensi (clean-room) | 1B | `V1.0` | teruji | Polesan 1C: dock ramping (viewport `838px`/1280), ikon tajam, grid halus (`stage1c_light_full_polished.png`) |
| F-014 | Mode UI ganda: **Sederhana** (2D ringan) & **Lengkap** (profesional) | 1B/3C-UX | `V1.0` | teruji | **3C-UX:** 3 profil ruang kerja (**Default 3D Parametrik Pro**, **Default — Fokus 2D**, **Klasik 2D** `#212830`) + **Sederhana**, seluruhnya berbagi file `.drf` yang sama (`stage3c_ux_*.png`) |
| F-015 | Kustomisasi warna terpisah (ribbon, kanvas, grid, panel, teks, highlight) + Terang/Gelap/Kustom | 1B | `V1.0` | teruji | Hotfix `v0.2.1`: palet netral bersih + 10 kontrol warna terpisah (termasuk `Grid Minor`, `Grid Major`, `Sumbu X/Y/Z`) + grid adaptif `0.5 px` & fade iso (`v021_theme_settings_axes.png`) |
| F-016 | Ikon orisinal berwarna selektif (2–4 per panel, maks 5 warna semantik) | 1B | `V1.0` | teruji | SVG orisinal `stroke-width=1.6` + `geometricPrecision`; toggle warna/monokrom teruji |
| F-017 | Pencarian perintah (Search Command), command line, & shortcut kustom | 1B/3C-UX | `V1.0` | teruji | Pencarian dwibahasa ID/EN (`Ctrl+K`), command line, ketik langsung di kanvas (`L, PL, REC, C, XL, RAY, M, CO, RO, TR, EX, F, O, DI, MA + Space/Enter`, `Space` ulang perintah terakhir), & shortcut `localStorage` |
| F-018 | Bahasa Indonesia & English (i18n JSON) | 1B | `V1.0` | teruji | Switch runtime ID↔EN lolos di Playwright |
| F-019 | ViewCube (TOP/FRONT/RIGHT) & triad koordinat X/Y/Z di viewport `wgpu` | 1B | `V1.0` | sebagian | ViewCube/triad teruji di Canvas 2D + `gpu_surface.rs` & `wgpu 24.0.5` lolos `cargo check --features native-wgpu`; surface window GPU fisik belum diuji |
| F-020 | Primitif uji alur end-to-end: garis & lingkaran via Command Bus | 1B | `V1.0` | teruji | Line/Circle + Undo/Redo + Unit + Preview + Save/Load `.drf` lolos E2E |
| F-021 | Dukungan dasar sentuh & stylus (Android layout responsif) | 1B | `V1.0` | sebagian | Pointer Events pinch/pan + layout 390px `MOBILE_OVERFLOW: False` teruji; perangkat Android fisik belum diuji |
| F-022 | Tutorial interaktif dasar | 1B | `V1.0` | teruji | Dialog panduan 4 langkah offline lolos |
| F-023 | Installer awal Windows (`.exe`/`.msi`), Linux (`.AppImage`/`.deb`), macOS (`.dmg`), Android (`.apk`) | 1C | `V1.0` | sebagian | Hotfix `v0.2.1` (hijau di CI) + `v0.2.2` (`@tauri-apps/api` + `@tauri-apps/plugin-dialog` memanggil `plugin:dialog\|open/save` & `plugin:event\|listen` langsung via `__TAURI_INTERNALS__`); menunggu verifikasi fisik Windows |
| F-024 | Prompt installer ("Pasang atau tidak?"), shortcut, & uninstall standar OS | 1C | `V1.0` | sebagian | Konfigurasi NSIS/DEB/DMG ditambahkan; verifikasi UI installer fisik menunggu rilis pertama |
| F-025 | Workflow `.github/workflows/release.yml` (gate tes, draft release, SHA-256, pinned actions) | 1C | `V1.0` | sebagian | Ditulis lengkap (SHA-pinned, minimum permissions, draft + `SHA256SUMS.txt` + `docs/RELEASE_AND_SECRETS.md`); belum dijalankan dari tag `v*` |
| F-026 | Benchmark otomatis dasar: cold start ≤ 3 dtk, 50k garis 60 fps, RAM kosong ≤ 500 MB | 1C | `V1.0` | sebagian | `dc-bench` CPU lulus (50k garis p95 `4.76 ms` ≤ `16.7 ms`, RSS kosong `1.46 MB`, 20× `.drf` `+296 KB`); FPS GPU display & cold start desktop belum diukur |
| F-027 | Uji file rusak & fuzzing parser `.drf` + pembatas memori/kedalaman | 1C | `V1.0` | teruji | `corrupt_corpus.rs`: 12 skenario korpus + fuzzer mutasi 1.000 iterasi (0 panic) |

---

## B. 2D Drafting & Interoperabilitas 2D (Tahap 2)

| ID | Fungsi / Kemampuan | Tahap | Target Rilis | Status | Catatan / Lisensi / Bridge |
|---|---|---|---|---|---|
| F-101 | Garis, polylines, konstruksi, ray, xline, multi-line | 2A/3C-UX | `V1.0` | sebagian | Garis, Polyline (buka/tutup, `f64`), **`Xline2D` (*Garis Konstruksi*) & `Ray2D` non-cetak/non-extrude** teruji via UI/CLI/Command Bus; *multi-line* belum |
| F-102 | Lingkaran, busur (arc), elips, poligon, spline (NURBS 2D) | 2A | `V1.0` | sebagian | Lingkaran, Arc, Elips, Poligon beraturan, & Spline Catmull-Rom teruji di E2E; bobot/knot *NURBS rasional* belum |
| F-103 | Object snap lengkap (endpoint, midpoint, center, quadrant, intersection, tangent, perpendicular, nearest, grid) & ortho/polar tracking | 2A/3C-UX | `V1.0` | teruji | **3C-UX lengkap:** 9 snap (`END` kotak, `MID` segitiga, `CEN` lingkaran, `Quadrant`, `INT` silang, `TAN`, `PERP` siku-siku, `Nearest`, Grid Snap) + `Ortho (F8)` / `Polar (F10)` + *alignment tracking guides* + **Dynamic Input (`Tab`)** + zoom `0.001×–10.000×` teruji via `/api/snap`, `dc-cmd`, & Playwright E2E |
| F-104 | Alat modifikasi: move, copy, rotate, scale, mirror, offset, trim, extend, fillet, chamfer, break, join, array | 2A | `V1.0` | sebagian | 10 tool (`move`, `copy`, `rotate`, `scale`, `mirror`, `offset`, `trim`, `extend`, `fillet`, `chamfer`) teruji via Command Bus + Undo/Redo atomik; `break`, `join`, `array` belum |
| F-105 | Manajemen layer (warna, tipe garis, ketebalan, lock, freeze, hide, filter, group) | 2B | `V1.0` | sebagian | Tambah, hapus, aktif, warna, tebal, 6 tipe garis (`continuous`..`hidden`), sembunyi/tampil, kunci/buka via Command Bus & tab `Layer` teruji; *freeze/filter/group* belum |
| F-106 | Blok & blok berparameter/dinamis, atribut, referensi eksternal (XRef) | 2B | `V1.0` | sebagian | Definisi & sisip `BlockRef` reusable (posisi/skala/rotasi) + kelola di tab `Blok` & CLI teruji (`BautM10` ×3); *dynamic parameter, atribut teks, & XRef* belum |
| F-107 | Dimensi lengkap (linear, aligned, angular, radius, diameter, ordinate, leader, baseline, chain) & dimension style | 2B | `V1.0` | sebagian | `linear`, `radius`, `diameter Ø`, `angular °`, & `leader` bergaya ISO/SNI + konversi unit teruji; *ordinate/baseline/chain* & *dimension style manager* belum |
| F-108 | Anotasi: teks tunggal/paragraf, tabel, simbol teknik, revisi cloud | 2B | `V1.0` | sebagian | `Text2D` & `Leader2D` teruji di Model/Paper space; *paragraf multi-baris, tabel, simbol teknik, & revisi cloud* belum |
| F-109 | Hatch, pola gradien, pengisian batas otomatis & deteksi island | 2B | `V1.0` | sebagian | Clipper scanline `f64` untuk 5 pola (`diagonal`, `cross`, `horizontal`, `vertical`, `grid`) + rotasi + batas aman 2.000 garis teruji; *gradient, auto boundary pick, & island* belum |
| F-110 | Model space & Paper space/Layout (kertas A4–A0, viewport berskala, title block) | 2B | `V1.0` | teruji | Toggle Model/Kertas, A4–A0 ISO 216, margin jilid `20 mm`, skala `1:1`/`1:2`/`1:5`/kustom, etiket ISO/SNI, & persistensi `.drf` teruji (`stage2b_paper_layout_a3.png`) |
| F-111 | Cetak / Plot berskala & plot style (CTB/STB) | 2C | `V1.0` | sebagian | Ekspor PDF 1.4 vektor berskala `mm→pt` A4–A0 + etiket ISO/SNI + warna/dash teruji; *plot style CTB/STB & dialog cetak OS* belum |
| F-112 | Command line penuh dengan alias, riwayat, autocomplete, & ekspresi matematika | 2B/3C-UX | `V1.0` | sebagian | Alias ID/EN, 30+ perintah 2A/2B/3C, ketik langsung di kanvas, & **riwayat multi-baris Klasik 2D** teruji; *autocomplete & math expression evaluator* belum |
| F-113 | Utilitas pembersih gambar (hapus duplikat/overlap, purge, audit) | 3C-UX | `V1.0` | sebagian | **Pembersih Gambar (`CleanDrawing`)** via Command Bus + Undo/Redo teruji: hapus duplikat dalam `MERGE_TOL_MM` + purge blok tak terpakai & layer kosong tak terkunci; *audit topologi penuh* belum |
| F-114 | Impor & ekspor DXF (validasi ketat, batas ukuran, uji file rusak) | 2C | `V1.0` | sebagian | ASCII DXF R12/AC1009 clean-room, validasi ukuran/UTF-8/binary/cap, roundtrip UI & fuzz 500 iterasi teruji; *parsing warna ACI/linetype `TABLES`, `BLOCK`/`DIMENSION` native, & DXF biner* belum |
| F-115 | Impor & ekspor SVG (sanitasi XSS: blok `<script>`, `on*`, URL eksternal) | 2C | `V1.0` | teruji | Ekspor SVG `mm` + etiket ISO/SNI teruji render Chromium; impor memblokir `<script>`, `on*`, `<foreignObject>`, `<!DOCTYPE`/`<!ENTITY`, `http(s)/file/javascript/data`, nesting bomb + HTTP `422` & fuzz 500 iterasi |
| F-116 | Impor & ekspor PDF vektor (skala akurat) | 2C | `V1.0` | sebagian | Ekspor PDF 1.4 vektor murni Rust (`MediaBox` A3/A4–A0 `mm→pt`, border, etiket ISO/SNI) teruji; *impor PDF* belum |
| F-117 | Impor/ekspor DWG (melalui bridge eksternal opsional) | 2C | `V1.0` | sebagian | Bridge subprocess opsional **LibreDWG** (GPL-3.0, timeout 30s, 0 link GPL di inti) + deteksi jujur di `/api/dwg/status` & UI teruji; konversi DWG nyata belum diuji karena **LibreDWG belum terpasang di VM** |

---

## C. Kernel 3D, Parametrik & Pemodelan Berbasis Kode (Tahap 3)

| ID | Fungsi / Kemampuan | Tahap | Target Rilis | Status | Catatan / Lisensi / Bridge |
|---|---|---|---|---|---|
| F-201 | Integrasi kernel B-Rep 3D (Open CASCADE via C ABI dinamis) | 3A/3C-1 | `V1.0` | sebagian | Trait `GeometryKernel` (`dc-kernel-ffi`), `AnalyticalKernel` `f64` manifold + `TopoRef` + `TessellationCache`, & `native/occt-bridge` C++20 (`try/catch`, `BRepCheck_Analyzer`, `BRepTools_History`) **teruji nyata melawan OpenCASCADE 7.6.3** di Linux (`11/11` tes `--features occt` lulus, 0 warning) + job CI `occt-bridge-check`; bundling `.dll`/`.dylib`/`.so` di installer lintas OS & STEP/IGES (`Tahap 5`) belum |
| F-202 | Sketsa 2D/3D berconstraint geometrik & dimensional (solver `f64`) | 3A/3B | `V1.0` | teruji | 3A+3B selesai: `dc-solver` clean-room `f64` (13 constraint incl. `Tangent`, `Concentric`, `Angle`, `Midpoint`, guard anti-`NaN`/`Inf`), 4 status (`Under`/`Fully`/`Over`/`Conflicting`), `detect_closed_loops`, node DAG `SketchFeature` (`.drf` + Undo/Redo), Sketch Mode interaktif (`XY`/`XZ`/`YZ`/`Face`, warna biru/hijau/kuning/merah). |
| F-203 | Pohon fitur parametrik (history-based): extrude, revolve, sweep, loft, hole, rib, shell, draft, fillet, chamfer, pattern | 3C-1/3C-2 | `V1.0` | sebagian | **3C-1 selesai:** `Extrude` (`Pad` & `Cut`), `Revolve`, `Fillet`, & `Chamfer` dari `SketchFeature` (termasuk sketsa `PlanarFace` via `TopoRef` Anti-TNP, uji edit dimensi 3× berturut-turut di `golden_geometry.rs`, Undo/Redo Command Bus, `.drf`, & UI WebGL2); *sweep, loft, hole, rib, shell, draft, & pattern* di 3C-2 |
| F-204 | Direct / Synchronous modeling (push/pull face, move/offset/delete face tanpa syarat history) | 3C-2 | `V1.0` | belum | Versi dasar dijadwalkan di 3C-2 |
| F-205 | Operasi Boolean solid (union, subtract, intersect, split) | 3C-1/3C-2 | `V1.0` | sebagian | **3C-1 selesai:** `Union`, `Subtract`, & `Intersect` watertight 2-manifold (`AnalyticalKernel` BSP CSG `f64` & `OcctKernel` `BRepAlgoAPI` + pelacakan `TopoRef` + UI/CLI); *split* di 3C-2 |
| F-206 | Konfigurasi & keluarga part (part families) | 3C | `V1.0` | belum | Bagian 8B |
| F-207 | Tabel desain (design table) & persamaan/parameter/rumus global | 3C | `V1.0` | belum | Bagian 8B |
| F-208 | Desain top-down (layout skeleton & referensi lintas part) | 3C | `V1.0` | belum | Bagian 8B |
| F-209 | Pemodelan berbasis kode (konsep parametrik skrip CSG/B-Rep terbuka) | 3D | `V1.0` | belum | Clean-room; **dilarang salin GPL OpenSCAD** |
| F-210 | API skrip Python, plugin, & sandbox eksekusi dengan izin eksplisit | 3D | `V1.0` | belum | Lewat Command Bus dengan batas waktu/memori |

---

## D. Surface, Mesh, Sheet Metal & Pemodelan Lanjutan (Tahap 4)

| ID | Fungsi / Kemampuan | Tahap | Target Rilis | Status | Catatan / Lisensi / Bridge |
|---|---|---|---|---|---|
| F-301 | Surface modeling (ruled, loft, sweep, boundary, fill, trim, knit, offset) | 4 | `V2.0+` | belum |  |
| F-302 | Surface Kelas A (kontinuitas G2/G3, zebra/curvature comb analysis) | 4 | `V2.0+` | belum | Otomotif & kedirgantaraan |
| F-303 | Subdivision / freeform modeling | 4 | `V2.0+` | belum | Bagian 8B |
| F-304 | Mesh modeling, remesh, repair, decimate, boolean mesh (STL/OBJ/3MF) | 4 | `V2.0+` | belum |  |
| F-305 | Pemodelan implisit (SDF) & lattice structures | 4 | `V2.0+` | belum | Bagian 8B |
| F-306 | Pemodelan multi-body dalam satu part | 4 | `V2.0+` | belum | Bagian 8B |
| F-307 | Sheet metal (base flange, edge flange, miter, hem, bend table/K-factor, unfold/flat pattern, DXF export) | 4 | `V2.0+` | belum |  |
| F-308 | Weldment & profil struktural (cut list otomatis) | 4 | `V2.0+` | belum |  |
| F-309 | Mold design (parting line, parting surface, core/cavity split, draft analysis) | 4 | `V2.0+` | belum |  |
| F-310 | Generative design dasar (optimasi berbasis batasan beban & manufaktur) | 4 | `V2.0+` | belum | Terintegrasi tahap 6 solver |
| F-311 | Konversi 2D ke 3D dari DXF, PDF vektor, atau hasil pindai | 3D/4 | `V1.0` | belum | 3D: konversi dasar profil 2D tertutup (`.drf`/DXF/SVG) ke solid; 4: PDF vektor/hasil pindai lanjutan |

---

## E. Assembly, Gambar Teknik, BOM & STEP/IGES (Tahap 5)

| ID | Fungsi / Kemampuan | Tahap | Target Rilis | Status | Catatan / Lisensi / Bridge |
|---|---|---|---|---|---|
| F-401 | Assembly constraints/mates (coincident, concentric, tangent, distance, angle, gear, screw, cam, limit) | 5 | `V2.0+` | belum |  |
| F-402 | Penanganan assembly besar (lightweight, LOD, instancing GPU, occlusion culling) | 5 | `V2.0+` | belum | Target 1k part 60 fps / 5k part ≥ 30 fps |
| F-403 | Deteksi tabrakan (clash/interference) & clearance check | 5 | `V2.0+` | belum |  |
| F-404 | Exploded view & jalur garis ledakan (explode lines) | 5 | `V2.0+` | belum |  |
| F-405 | Bill of Materials (BOM) otomatis, sinkron, & ekspor CSV/XLSX/PDF | 5 | `V1.0` | belum |  |
| F-406 | Library komponen standar parametrik (ISO, DIN, ANSI, JIS, SNI) | 5 | `V2.0+` | belum | Baut, mur, bearing, profil baja |
| F-407 | Gambar teknik sinkron dari model 3D (tampak depan/atas/samping/iso, potongan, detail, broken view, auxiliary) | 5 | `V1.0` | belum | Sudut 1 (ISO/SNI) & sudut 3 (ANSI) |
| F-408 | GD&T & PMI (Product Manufacturing Information) 2D & 3D | 5 | `V1.0` | belum | ISO 1101 / ASME Y14.5 |
| F-409 | Impor & ekspor STEP (AP203/AP214/AP242) & IGES | 5 | `V1.0` | belum | Via OCCT + validasi keamanan |
| F-410 | Pengenalan fitur (feature recognition) pada file impor B-Rep | 5 | `V2.0+` | belum | Bagian 8B |
| F-411 | Perbaikan geometri impor otomatis (heal gaps, normals, duplicate faces) | 5 | `V2.0+` | belum | Bagian 8B |
| F-412 | Pembanding dua versi model (visual diff 3D & metrik volume/massa) | 5 | `V2.0+` | belum | Bagian 8B |

---

## F. Animasi, Render & Simulasi CAE (Tahap 6)

| ID | Fungsi / Kemampuan | Tahap | Target Rilis | Status | Catatan / Lisensi / Bridge |
|---|---|---|---|---|---|
| F-501 | Kinematika & animasi mekanisme (joint, motor, timeline, keyframe, export video) | 6 | `V2.0+` | belum |  |
| F-502 | Render PBR real-time (viewport) & ray-tracing sinematik (bridge eksternal) | 6 | `V2.0+` | belum | **Bridge opsional:** Blender (GPL-2.0+) |
| F-503 | FEA struktural (linear statik, tegangan, deformasi, faktor keamanan) | 6 | `V2.0+` | belum | **Bridge opsional:** CalculiX (GPL-2.0); tidak ada di Android native |
| F-504 | CFD aliran fluida | 6 | `V2.0+` | belum | **Bridge opsional:** OpenFOAM (GPL-3.0); tidak ada di Android native |
| F-505 | Simulasi termal (konduksi, konveksi, radiasi) | 6 | `V2.0+` | belum | Bridge CalculiX / solver terbuka |
| F-506 | Analisis tumpukan toleransi (1D/3D tolerance stack-up) | 6 | `V2.0+` | belum |  |
| F-507 | Simulasi multiphysics, fatik (fatigue), getaran (modal/harmonik), & benturan | 6 | `V2.0+` | belum | Bagian 8B; lewat bridge solver |
| F-508 | Optimasi topologi & studi parameter (DOE/sweep) | 6 | `V2.0+` | belum | Bagian 8B |
| F-509 | Simulasi proses: cetak injeksi, pengecoran, pembentukan pelat, & 3D printing | 6 | `V2.0+` | belum | Bagian 8B; evaluasi solver open-source gratis |

---

## G. Manufaktur, CAM, 3D Printing & Biaya (Tahap 7)

| ID | Fungsi / Kemampuan | Tahap | Target Rilis | Status | Catatan / Lisensi / Bridge |
|---|---|---|---|---|---|
| F-601 | CAM Milling 2.5D, 3-axis, & 4/5-axis | 7 | `V2.0+` | belum |  |
| F-602 | CAM Turning / bubut & mill-turn | 7 | `V2.0+` | belum |  |
| F-603 | Simulasi toolpath, penghapusan material, & deteksi kolisi pahat/holder | 7 | `V2.0+` | belum |  |
| F-604 | Simulasi mesin CNC & lengan robot industri | 7 | `V2.0+` | belum | Bagian 8B |
| F-605 | Post-processor yang dapat dikustom & keluaran G-code terverifikasi | 7 | `V2.0+` | belum |  |
| F-606 | 3D Printing / Slicing (STL/3MF → G-code) | 7 | `V2.0+` | belum | **Bridge opsional:** PrusaSlicer / CuraEngine (AGPL-3.0) |
| F-607 | Nesting otomatis 2D (lembaran/plat) & optimasi sisa bahan | 7 | `V2.0+` | belum |  |
| F-608 | Inspeksi CMM (rencana probing, impor data pengukuran, laporan deviasi) | 7 | `V2.0+` | belum | Bagian 8B |
| F-609 | Estimasi biaya, massa, volume material, & jejak karbon | 7 | `V2.0+` | belum | Bagian 8B |

---

## H. Paket Bidang & Rekayasa Lintas Disiplin (Tahap 8)

| ID | Fungsi / Kemampuan | Tahap | Target Rilis | Status | Catatan / Lisensi / Bridge |
|---|---|---|---|---|---|
| F-701 | Arsitektur & BIM: dinding/pintu/jendela/lantai/atap parametrik, impor/ekspor IFC | 8 | `V2.0+` | belum | Evaluasi parser IFC berlisensi permisif/LGPL |
| F-702 | BIM lanjutan: clash detection, jadwal 4D, & biaya 5D | 8 | `V2.0+` | belum | Bagian 8B |
| F-703 | Sipil & konstruksi: survei, topografi (TIN/kontur), alinyemen jalan, struktur, pipa, RAB | 8 | `V2.0+` | belum | Wajib floating origin UTM |
| F-704 | Integrasi GIS (koordinat geografis, proyeksi, layer peta dasar opsional) | 8 | `V2.0+` | belum | Bagian 8B |
| F-705 | Paket Mesin & Manufaktur (template, standar ISO/DIN/SNI, toleransi poros-lubang) | 8 | `V2.0+` | belum |  |
| F-706 | Paket Otomotif (class-A surfacing tools, BIW packaging, ergonomi dasar) | 8 | `V2.0+` | belum |  |
| F-707 | Paket Kedirgantaraan (generator airfoil, komposit berlapis, surface presisi) | 8 | `V2.0+` | belum |  |
| F-708 | Paket Desain Produk (render studio, ergonomi, draft/mold workflow) | 8 | `V2.0+` | belum |  |
| F-709 | Paket Elektrikal: kabel & harness 3D, skematik, serta pertukaran PCB/ECAD | 8 | `V2.0+` | belum | Bagian 8B |
| F-710 | Paket Perpipaan: P&ID, routing pipa 3D, isometrik spool | 8 | `V2.0+` | belum | Bagian 8B |
| F-711 | Point cloud & reverse engineering (impor LAS/LAZ/E57/PLY, mesh fit, section slice) | 8 | `V2.0+` | belum |  |

---

## I. AI Opsional Multi-Penyedia (Tahap 9)

| ID | Fungsi / Kemampuan | Tahap | Target Rilis | Status | Catatan / Lisensi / Bridge |
|---|---|---|---|---|---|
| F-801 | Tab tunggal `AI` di ribbon; seluruh fungsi CAD berjalan normal tanpa AI | 9 | `V2.0+` | belum | Tampil pesan "Hubungkan AI untuk memakai fitur ini" |
| F-802 | Antarmuka adapter tunggal: DeepSeek, Google Gemini, Anthropic Claude, OpenAI GPT, & model lokal offline | 9 | `V2.0+` | belum | Nama model dari Settings (no hardcode) |
| F-803 | Penyimpanan API key di keychain OS (zero log, zero simpan di `.drf`) | 9 | `V2.0+` | belum | Wajib |
| F-804 | Persetujuan privasi eksplisit sebelum data/foto dikirim ke internet | 9 | `V2.0+` | belum | Wajib |
| F-805 | Perkiraan biaya pemakaian API & batas anggaran pengguna | 9 | `V2.0+` | belum | Bagian 8B |
| F-806 | Foto ke CAD (kamera/unggah → deteksi benda, minta ukuran acuan & sudut lain, tandai ukuran perkiraan) | 9 | `V2.0+` | belum | Output parametrik + pratinjau |
| F-807 | Teks ke CAD (Bahasa Indonesia & Inggris → sketsa, part, assembly, gambar) | 9 | `V2.0+` | belum | Lewat Command Bus + pratinjau |
| F-808 | Gambar tangan / sketsa foto ke model parametrik | 9 | `V2.0+` | belum | Bagian 8B |
| F-809 | Perintah suara ke perintah Command Bus (offline/opsional API) | 9 | `V2.0+` | belum | Bagian 8B |
| F-810 | Agen perancangan & koreksi (cek error, DFM, standar, eksekusi perintah dengan konfirmasi) | 9 | `V2.0+` | belum | Skrip AI di sandbox |
| F-811 | Pemeriksa standar gambar otomatis (ISO/SNI/ANSI) dengan penjelasan perbaikan | 9 | `V2.0+` | belum | Bagian 8B |
| F-812 | Pencarian part mirip (geometri/metadata) serta dimensi & BOM otomatis | 9 | `V2.0+` | belum | Bagian 8B |

---

## J. Data, Kolaborasi, UX Lanjutan, Keamanan & Update (Tahap 10)

| ID | Fungsi / Kemampuan | Tahap | Target Rilis | Status | Catatan / Lisensi / Bridge |
|---|---|---|---|---|---|
| F-901 | Riwayat versi lokal & manajemen data produk (PDM ringan: check-in/out, metadata, status rilis) | 10 | `V2.0+` | belum |  |
| F-902 | Edit bersama real-time (sinkronisasi log Command Bus) | 10 | `V2.0+` | belum | Opsional server self-host |
| F-903 | Komentar, markup, persetujuan revisi, & hak akses peran | 10 | `V2.0+` | belum | Bagian 8B |
| F-904 | Viewer ringan untuk klien & mode presentasi | 10 | `V2.0+` | belum | Bagian 8B |
| F-905 | Pratinjau AR/VR (WebXR / export USDZ/glTF) | 10 | `V2.0+` | belum | Bagian 8B |
| F-906 | Impor kebiasaan shortcut & alias perintah pengguna CAD lain | 10 | `V2.0+` | belum | Tanpa meniru tampilan |
| F-907 | Toolbar kustom, dukungan multi-monitor, & SpaceMouse (3Dconnexion/HID) | 10 | `V2.0+` | belum | Bagian 8B |
| F-908 | Aksesibilitas (navigasi keyboard penuh, kontras tinggi, screen reader labels) | 10 | `V2.0+` | belum | Bagian 8B |
| F-909 | Enkripsi file `.drf` (opsional), mode privasi tanpa internet, & crash report opt-out | 10 | `V2.0+` | belum | Bagian 8B |
| F-910 | Update otomatis bertanda tangan digital (cadangan, rollback, tunda/matikan, ringkasan AI opsional) | 10 | `V2.0+` | belum | Ambil dari GitHub Releases resmi |
| F-911 | Verifikasi akhir seluruh benchmark 7D (desktop & perangkat Android nyata) | 10 | `V2.0+` | belum | Target tidak boleh diturunkan tanpa izin |

---

## K. Fitur Inovatif Usulan (Bagian 8D — Prototipe Setelah Fitur Dasar Teruji)

| ID | Fungsi / Kemampuan | Tahap Prototipe | Target Rilis | Status | Hasil Cek Prior Art |
|---|---|---|---|---|---|
| F-X01 | **Jejak Alasan** (alasan, sumber standar, peringatan ubah per dimensi) | 3 (2D dim di 2) | `V1.0` | belum | Riset ETO/design rationale ada; integrasi per dimensi+SNI/ISO jarang di desktop ringan. |
| F-X02 | **Dampak Perubahan** (part, gambar, biaya, toolpath terdampak sebelum apply) | 5 (dasar) / 7 (biaya & CAM) | `V2.0+` | belum | Konsep umum di PLM/BIM; penyatuan lintas CAD-drawing-CAM lokal. |
| F-X03 | **Peta Kerapuhan** (skor risiko fitur rentan gagal saat direvisi) | 3 | `V1.0` | belum | Belum jadi nama standar arus utama; terkait topological naming & constraint health. |
| F-X04 | **Kembaran Bengkel** (batas desain mengikuti mesin, pahat, & stok milik pengguna) | 7 | `V2.0+` | belum | Sudah ada di HCL DFMPro & pustaka pahat CAM; versi ringan offline untuk bengkel kecil. |
| F-X05 | **Umpan Balik Lapangan** (foto/ukuran hasil jadi vs model → saran toleransi) | 7 | `V2.0+` | belum | Sudah ada di metrologi industri (CMM-to-CNC); versi ramah UKM dengan CSV/manual/foto. |
| F-X06 | **Cabang Desain** (eksperimen alternatif berdampingan + merge selektif) | 5 | `V2.0+` | belum | Sudah ada di Onshape, SOLIDWORKS PDM, CrownCAD, BranchCAD, CadCraft. |
| F-X07 | **Guru Kontekstual** (penjelasan sebab error + perbaikan di model) | 3 | `V1.0` | belum | Diagnostik dasar ada; panduan kontekstual Bahasa Indonesia + fix Command Bus 1-klik. |

---

*Ringkasan progres saat ini (Tahap 3C-1 CI `53226193970` hijau 4/4 job & Tahap 3C-UX selesai di lokal, menunggu konfirmasi sebelum rilis `v0.3.0`): **24 / 136 fitur** berstatus `teruji`, **24 / 136** `sebagian` (`F-001`, `F-019`, `F-021`, `F-023`, `F-024`, `F-025`, `F-026`, `F-101`, `F-102`, `F-104`–`F-109`, `F-111`–`F-114`, `F-116`, `F-117`, `F-201`, `F-203`, `F-205`), **88 / 136** `belum`. Kolom `Target Rilis` memisahkan **62 `V1.0`** dan **74 `V2.0+`** tanpa menghapus satu pun baris.*
