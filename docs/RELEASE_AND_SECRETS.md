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

## 4. Memicu Rilis Draft
1. Pastikan seluruh tes di `ci.yml` hijau.
2. Buat & push tag versi (`v*`):
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```
   *(Atau jalankan manual lewat tab **Actions → Release → Run workflow**.)*
3. Workflow akan:
   - Menjalankan seluruh gate (`fmt`, `clippy -D warnings`, `cargo test`, `corrupt_corpus`, `dc-bench --smoke`, `npm run build`).
   - Membangun Windows (`.exe`/`.msi`), Linux (`.AppImage`/`.deb`), macOS (`arm64` & `x64` `.dmg`), dan Android (`.apk` jika secret tersedia).
   - Menghasilkan `SHA256SUMS.txt` dan menyimpan rilis sebagai **Draft** untuk Anda periksa sebelum dipublikasikan.

## 5. Peringatan Keamanan OS (Installer Tanpa Sertifikat Berbayar)
- **Windows:** SmartScreen dapat menampilkan *"Windows protected your PC"*. Klik *More info → Run anyway* setelah memverifikasi checksum SHA-256.
- **macOS:** Gatekeeper dapat menolak aplikasi belum notarized. Klik kanan *Open* atau jalankan `xattr -cr /Applications/Draften.app` setelah memverifikasi checksum.
- **Android:** Aktifkan *Install unknown apps* untuk memasang APK sideload bertanda tangan keystore pribadi Anda.
