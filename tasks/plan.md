# Rencana Sweeper (Rust, Dioxus)

Satu basis kode: `crates/core` (logika murni, diuji di host) dan `app` (UI Dioxus untuk web dan Android).

## Phase 1 (selesai di ZIP ini)
- Core: model data, klien AI (Gemini, OpenAI-compatible), fallback model, daftar model, cek update. 22 tes.
- App: sidebar responsif, chat dengan Leader dan animasi berpikir, Pengaturan, Cek update, penyimpanan localStorage.
- CI: Web ke Pages, APK bertanda tangan lewat Secrets, skrip setup-signing.

## Phase 2
Agen (Researcher, Writer, Reviewer, Designer), rencana Leader (JSON), serah-terima antar agen, laporan, halaman Tim dan Laporan.

## Phase 3
Avatar beranimasi (berpikir, kopi, makan, tidur), jam kerja dan presence, ekspor laporan .md, situs docs.
