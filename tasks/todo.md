# Checklist Phase 1

- [x] Workspace Rust, core dan app
- [x] Klien AI + fallback + daftar model (tes)
- [x] Cek update dari GitHub Release (tes)
- [x] UI: sidebar, chat, pengaturan, tim/laporan (placeholder)
- [x] cargo check UI native
- [ ] Verifikasi di GitHub: workflow Web (wasm) hijau
- [ ] Verifikasi di GitHub: workflow APK hijau, APK terpasang di HP
- [ ] Uji di HP: simpan key, ambil model, kirim chat, cek update

# Checklist Phase 2

- [x] Core: tim bawaan, parse rencana, orchestrator (7 tes mock)
- [x] App: simpan agen, halaman Tim (edit/tambah/hapus), bubble rencana/serah-terima, tab Laporan, maks langkah
- [ ] Uji di HP: pertanyaan kompleks memicu delegasi, laporan muncul

# Checklist Phase 3

- [x] Core: presence (jadwal, ngopi, makan, tidur, bangunkan), gate di orchestrator, markdown aman (40 tes)
- [x] App: avatar beranimasi, jadwal per agen, prompt Bangunkan/Lewati, laporan markdown + salin/unduh
- [x] docs/: panduan + viewer, disalin ke Pages di /docs/
- [ ] Uji di HP: agen tidur memicu prompt, unduh .md berjalan di WebView
