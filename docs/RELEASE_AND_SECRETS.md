# Panduan Release, GitHub Secrets & Keystore Android (Draften)

Dokumen ini menjelaskan cara menerbitkan installer Draften secara gratis lewat **GitHub Releases** (draft terlebih dahulu) tanpa menyimpan rahasia/keystore di repositori.

## 1. Status Dependensi Lokal (Linux)
Untuk menjalankan build/dev desktop **Tauri v2** secara lokal di Ubuntu/Debian, pasang library WebKitGTK terlebih dahulu:
```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```
*(Core Rust `dc-math`, `dc-doc`, `dc-cmd`, `dc-io`, `dc-render`, `dc-server`, `dc-bench` dan UI Vite/TS tetap dapat dikembangkan & diuji tanpa dependensi tersebut.)*

## 2. Membuat Keystore Android Sendiri (Gratis)
Jangan pernah meng-commit file `.jks`/`.keystore` ke Git!
```bash
keytool -genkeypair -v -keystore draften-release.jks \
  -keyalg RSA -keysize 2048 -validity 10000 -alias draften
```
Konversi ke base64 untuk disimpan di GitHub Secrets:
```bash
base64 -w 0 draften-release.jks
```

## 3. Daftar GitHub Secrets (Settings → Secrets and variables → Actions)

| Nama Secret | Wajib? | Keterangan |
|---|---|---|
| `ANDROID_KEYSTORE_BASE64` | Untuk APK | Isi base64 dari `draften-release.jks` |
| `ANDROID_KEYSTORE_PASSWORD` | Untuk APK | Password keystore |
| `ANDROID_KEY_ALIAS` | Untuk APK | Alias kunci (contoh: `draften`) |
| `ANDROID_KEY_PASSWORD` | Untuk APK | Password kunci alias |
| `TAURI_SIGNING_PRIVATE_KEY` | Opsional | Kunci updater bertanda tangan Tauri (Tahap 10) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Opsional | Password kunci updater Tauri |

Jika secret Android belum diisi, job `build-android` akan dilewati secara bersih dengan catatan (`::notice::`), sedangkan build desktop tetap berjalan.

## 4. Memicu Rilis Draft (`v0.2.0`)
1. Pastikan seluruh tes di `ci.yml` hijau.
2. **Status kesiapan installer `v0.2.0` (sudah dirapikan):**
   - `apps/desktop/src-tauri/icons/` sudah berisi ikon orisinal **Draften** lengkap (`icon.svg`, `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.ico` multi-resolusi, `icon.icns` macOS) dan terdaftar di `tauri.conf.json`.
   - `apps/desktop/src-tauri/src/lib.rs` mengekspor seluruh 15 perintah `#[tauri::command]` IPC dengan bentuk respons identik `dc-server`, dan `apps/desktop/src/api.ts` otomatis memakai `window.__TAURI__.core.invoke` saat berjalan di dalam Tauri (`withGlobalTauri: true`) sambil mempertahankan fallback `fetch('/api/*')` untuk browser/dev/Playwright.
   - **Catatan jujur:** kompilasi biner desktop `tauri build` (`libwebkit2gtk-4.1-dev` tidak terpasang di VM Linux) tetap diuji pertama kali di runner GitHub Actions saat tag `v0.2.0` di-push.
3. Buat & push tag versi (`v*`):
   ```bash
   git tag -a v0.2.0 -m "Draften v0.2.0 — Tahap 1 & 2 (2D Drafting & IO Aman)"
   git push origin main v0.2.0
   ```
   *(Atau jalankan manual lewat tab **Actions → Release → Run workflow** dengan input `v0.2.0`.)*
4. Workflow akan:
   - Menjalankan seluruh gate (`fmt`, `clippy -D warnings`, `cargo test`, `corrupt_corpus`, `io_2d_security`, `dc-bench --smoke`, `npm run build`).
   - Membangun Windows (`.exe`/`.msi`), Linux (`.AppImage`/`.deb`), macOS (`arm64` & `x64` `.dmg`), dan Android (`.apk` jika secret tersedia).
   - Meratakan seluruh artefak ke `release-files/`, menghasilkan `SHA256SUMS.txt`, dan menyimpan rilis sebagai **Draft** untuk Anda periksa sebelum dipublikasikan.

## 5. Checklist Ganti Nama Repositori (`-DraftCore` → `draften`)
Saat ini URL GitHub masih `https://github.com/vanan4744-afk/-DraftCore` (per `gh repo view`, belum diganti). Setelah Anda mengganti nama repositori di **GitHub → Settings → General → Repository name**:
1. Perbarui remote lokal:
   ```bash
   git remote set-url origin https://github.com/vanan4744-afk/draften.git
   ```
2. Perbarui rujukan URL/nama repositori di:
   - `PLAN.md` (header repositori, diagram struktur monorepo, dan bagian rilis),
   - `AGENTS.md` (catatan transisi repositori),
   - tautan `file:///home/antigravity/vanan4744-afk/-DraftCore/...` bila folder lokal ikut diganti nama,
   - konfigurasi updater otomatis (Tahap 10) agar mengarah ke `vanan4744-afk/draften`.

## 6. Peringatan Keamanan OS (Installer Tanpa Sertifikat Berbayar)
- **Windows:** SmartScreen dapat menampilkan *"Windows protected your PC"*. Klik *More info → Run anyway* setelah memverifikasi checksum SHA-256.
- **macOS:** Gatekeeper dapat menolak aplikasi belum notarized. Klik kanan *Open* atau jalankan `xattr -cr /Applications/Draften.app` setelah memverifikasi checksum.
- **Android:** Aktifkan *Install unknown apps* untuk memasang APK sideload bertanda tangan keystore pribadi Anda.
