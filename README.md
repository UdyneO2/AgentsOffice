# Sweeper

Kantor chat AI bertim. Satu basis kode Rust (Dioxus) menghasilkan web (GitHub Pages) dan APK Android.

## Fitur

- **Chat dan tim**: Sweeper menjawab sendiri atau membuat rencana, lalu agen bekerja berurutan dan menyerahkan hasilnya. Laporan tersimpan di tab Laporan.
- **Diskusi**: semua agen menjawab bergantian seperti obrolan grup. Sebut `@nama` untuk ronde kedua. Tiap agen bisa memakai provider dan model sendiri.
- **Jam kerja**: agen tidur di luar jam kerjanya, ngopi pukul 10:00 dan 15:00, makan siang pukul 12:00. Kamu memilih Bangunkan atau Lewati.
- **Provider gratis**: Gemini, OpenRouter, Groq, Cerebras, Mistral, SambaNova, NVIDIA NIM, GitHub Models, Cloudflare Workers AI, Hugging Face, dan Pollinations (tanpa key). Ollama, LM Studio, LocalAI, Jan, 9router, dan server custom ikut sebagai provider lokal.
- **Auto-switch**: saat kuota habis atau provider error, Sweeper pindah ke model berikutnya di rantai (Pengaturan > Auto-switch provider). Model yang gagal istirahat dulu: 1 menit untuk limit per menit, sampai tengah malam UTC untuk kuota harian, 1 jam untuk key yang ditolak. Provider lokal berada di ujung rantai. Saat semua gagal, pesan error memuat perkiraan waktu coba lagi.
- **Suara (TTS)**: pakai suara perangkat (offline) atau suara hasil kloning di Fish Audio dengan key milikmu (online). Tiap agen bisa punya suara sendiri.
- **Mode Mata**: wajah robot layar penuh dengan mata animasi. Mata bereaksi saat Sweeper berpikir, berbicara, tidur, atau ngopi. Tampilannya lokal dan jalan tanpa internet. Ketuk layar untuk mengetik.
- **Update**: cek rilis terbaru dari GitHub di Pengaturan.

Kloning suara butuh internet dan memakai kuota akun Fish Audio. NVIDIA NIM, GitHub Models, dan Cloudflare biasanya memblokir panggilan dari browser (CORS), jadi pakai APK untuk provider itu. Nama model gratis berubah sering, jadi tekan Ambil daftar model di Pengaturan.

## Pasang untuk repo publik

1. Buat repo **publik** di GitHub dan push seluruh isi folder ini ke `main`.
2. Aktifkan Pages: Settings > Pages > Source: **GitHub Actions**. Workflow **Web** akan menerbitkan situs.
3. Buat kunci tanda tangan APK sekali saja di komputermu (butuh JDK `keytool`, `gh` yang sudah login, `openssl`):

   ```
   ./scripts/setup-signing.sh
   ```

   Skrip membuat keystore baru, mengisi 4 Secrets (`KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`, `KEY_PASSWORD`) dan menyimpan cadangan di `~/sweeper-backup`. Keystore tidak pernah masuk repo. Bila secret kosong, workflow **APK** berhenti dan menyebut secret yang kurang.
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
- Tombol Unduh .md memakai unduhan browser. Di WebView APK tombol ini bisa gagal, dan Salin menjadi cadangannya.
- Repo publik: jangan commit keystore, password, atau API key. `.gitignore` sudah menolak `*.jks` dan `.env`.
- Web menyimpan API key di localStorage browser. Jangan pakai komputer umum.
- Web hanya bisa memanggil server yang mengizinkan CORS. Gemini, OpenRouter, Groq, Cerebras, Mistral, dan Hugging Face lolos. Browser memblokir 9router di `localhost` (http) dari halaman https, jadi pakai APK.
- APK tidak membawa API key. Kamu mengisi key sendiri di Pengaturan.

## Ikon

`branding/icon.svg` adalah sumber ikon rubah. CI memasang `branding/android-res/` ke proyek Android sebagai ikon adaptif (latar `#0B0D12`). Ubah SVG, lalu buat ulang PNG-nya bila ingin mengganti ikon.
