# Sweeper

Kantor chat AI bertim. Satu basis kode Rust (Dioxus) menghasilkan **web** (GitHub Pages) dan **APK Android**.
Phase 1: chat, Pengaturan provider AI gratis (Gemini, OpenRouter `:free`, 9router), cek update dari GitHub Release.
Phase 2: tim 5 agen yang bisa diedit, Leader membuat rencana lalu agen bekerja berurutan dan menyerahkan hasil, laporan tersimpan di tab Laporan (maks. langkah diatur di Pengaturan).
Phase 3: avatar beranimasi (berpikir, ngopi, makan, tidur), jam kerja per agen dengan pilihan Bangunkan atau Lewati, laporan Markdown (salin dan unduh .md), dan situs panduan + viewer laporan di `/docs/` pada Pages.

## Pasang untuk repo publik

1. Buat repo **publik** di GitHub dan push seluruh isi folder ini ke `main`.
2. Aktifkan Pages: Settings > Pages > Source: **GitHub Actions**. Workflow **Web** akan menerbitkan situs.
3. Buat kunci tanda tangan APK sekali saja di komputermu (butuh JDK `keytool`, `gh` yang sudah login, `openssl`):

   ```
   ./scripts/setup-signing.sh
   ```

   Skrip membuat keystore baru, mengisi 4 Secrets (`KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`, `KEY_PASSWORD`) dan menyimpan cadangan di `~/sweeper-backup`. Keystore tidak pernah masuk repo. Jika secret kosong, workflow **APK** berhenti dengan pesan yang jelas.
4. Push lagi atau jalankan workflow **APK** secara manual. APK bertanda tangan muncul di Releases sebagai `v<versi>`.

## Rilis versi baru

Naikkan `version` di `Cargo.toml` (bagian `[workspace.package]`), lalu push. `versionCode` Android dihitung otomatis dari versi (`major*10000 + minor*100 + patch`). App yang terpasang menemukannya lewat **Pengaturan > Cek update**; versi web selalu yang terbaru.

## Pengembangan lokal

```
cargo test -p sweeper-core          # uji logika inti
cargo check -p sweeper              # cek tipe UI
dx serve --platform web --package sweeper
```

## Catatan keamanan dan batasan

- Status agen memakai jam perangkat. Jam ngopi (10:00, 15:00 selama 15 menit) dan makan siang (12:00-13:00) tetap; jam masuk dan pulang bisa diubah per agen.
- Tombol Unduh .md memakai unduhan browser; di WebView APK bisa tidak berjalan, pakai Salin sebagai cadangan.
- Repo publik: jangan commit keystore, password, atau API key. `.gitignore` sudah menolak `*.jks` dan `.env`.
- Web menyimpan API key di localStorage browser. Jangan dipakai di komputer umum.
- Web hanya bisa memanggil server yang mengizinkan CORS (Gemini, OpenRouter, GitHub boleh). 9router di `localhost` (http) diblokir browser dari halaman https; pakai APK.
- APK tanpa API key bawaan: pengguna mengisi key sendiri di Pengaturan.
