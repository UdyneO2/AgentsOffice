# Agents Office (Android)

Kantor agen AI native Android (Kotlin + Jetpack Compose), terinspirasi dari konsep
`ajsahni/agents-office`. Ditulis ulang dari nol; tidak memakai kode sumber repo itu
(lisensinya melarang bundling/rebrand), hanya konsepnya: departemen, agen di meja, tugas yang
diteruskan ke agen yang tepat.

## Status per phase

| Phase | Isi | Status |
|-------|-----|--------|
| 1 | Core, provider Gemini + 9router, tema Material You, 4 tab, mesin agen + progres | selesai |
| 2 | Scene 3D (SceneView/Filament), 6 ruangan, kamera ikut agen + geser, animasi jalan/baca/berpikir | selesai |
| 3 | Skill multi-langkah, Google OAuth untuk /google-workspace, GitHub Actions, ROADMAP | selesai |
| 4 | 8 agen konten Instagram (skill ig-*), karakter voxel 3D dari sprite, pipeline `/pipeline` | ada di ZIP ini |

## Phase 1: fitur

- Provider: **Gemini** (`generateContent`) dan **9router** (endpoint kompatibel OpenAI). Bisa ditimpa per agen.
- Tab **Dashboard** (beri tugas, status agen beranimasi, feed progres), **Agen** (edit nama/peran/prompt/model),
  **Draft** (hasil generate: salin, bagikan, hapus), **Settings** (key, model, URL).
- Slash command (di Phase 1 masih template single-shot; alur final ada di bagian Phase 3): `/grill-me`, `/grilling`, `/google-workspace`,
  `/deep-research`, `/handoff`, `/humanizer`.
- State agen: Santai, Berjalan, Membaca, Berpikir, Menulis, Selesai, Error, dengan teks progres singkat.
  `AgentEngine.runtime` (StateFlow) adalah sumber data yang akan dibaca scene 3D di Phase 2.

## Build

1. Buka folder ini di Android Studio (Ladybug atau lebih baru, JDK 17). Gradle wrapper akan dibuat otomatis
   (butuh Gradle 8.9+; AGP 8.7.2, Kotlin 2.0.21).
2. Run `app`. Isi API key di tab Settings.

Catatan: kode ini belum dikompilasi di lingkungan pembuatnya (tanpa Android SDK), jadi build pertama
mungkin menampilkan error kecil.

## Phase 2: Kantor 3D

Dashboard > kartu **Kantor 3D** > Buka.

- 6 ruangan (grid 3x2, lorong 2 unit), tiap ruangan: meja + monitor, sofa, tanaman, karpet berwarna agen.
- Agen berpindah: `IDLE` di sofa, `WALKING/READING/THINKING/WRITING` ke meja, `DONE` mengantar draft ke meja lobi, lalu kembali.
- Animasi per state: berjalan (kaki dan tangan berayun), membaca (buku + kepala menunduk), berpikir (gelembung berdenyut),
  menulis (tangan bergerak), selesai (melompat), error (bergetar).
- Kamera: 1 jari putar, 2 jari geser + zoom, chip agen di atas untuk **mengikuti** agen saat pindah ruangan, "Semua" untuk overview.
- Pil teks progres di kiri atas untuk setiap agen yang bekerja; kartu bawah untuk agen yang diikuti, lengkap dengan kolom tugas.
- Kode: `office/Office3D.kt` (dunia, aktor, kamera) dan `office/OfficeScreen.kt` (UI + gestur).
  Dependency: `io.github.sceneview:sceneview:2.2.1` (API Phase 2 ditulis untuk versi ini).

## Phase 3: Skill, Google, CI

| Perintah | Alur |
|----------|------|
| `/grill-me` | Sesi interaktif: agen bertanya satu per giliran + rekomendasi; state **Menunggu jawaban** (💬). Jawab di Dashboard atau tampilan 3D. Selesai otomatis setelah 6-10 pertanyaan, ketik `selesai`, atau tombol "Akhiri dan ringkas". Hasil: ringkasan + transkrip. |
| `/grilling` | Sama, gaya lawan debat, berakhir dengan verdict lanjut/ubah/batalkan. |
| `/deep-research` | Bertahap: rencana (3-5 sub-pertanyaan) > riset per sub-pertanyaan (progres "Riset 2/5") > laporan final. Tanpa akses web, jadi temuan ditandai tingkat keyakinan. |
| `/handoff` | Memadatkan konteks + 3 draft terbaru agen itu menjadi dokumen serah-terima. |
| `/google-workspace` | Menyusun dokumen lalu **otomatis disimpan sebagai Google Docs**. Tombol "Ke Docs" di tab Draft untuk draft apa pun. |
| `/humanizer` | Menulis ulang teks agar tidak terdengar seperti AI. |

Perintah slash baru membatalkan sesi interaktif yang sedang berjalan.

**Google:** ikuti `SETUP_GOOGLE.md` (OAuth client Android, scope `drive.file`).

**CI:** `.github/workflows/build.yml` membangun APK debug di setiap push/PR. Tag `v*` membangun APK rilis dan
membuat GitHub Release. Rilis ditandatangani bila secret `KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`,
`KEY_PASSWORD` diisi; jika tidak, APK rilis tidak bertanda tangan. Workflow memakai Gradle 8.9 langsung,
jadi wrapper tidak wajib ada di repo.

Rencana lanjutan: `ROADMAP.md`.

## Phase 4: Agen konten Instagram yang saling menyambung

Delapan agen, satu per pekerjaan, masing-masing punya ruangan sendiri (grid 4x2) dan tampilan karakter dari sprite referensi
(3D voxel chibi di kantor, sprite pixel 2D di daftar). Aturan tiap peran diringkas dari skill `ig-*`
([instagram-agent-skill](https://github.com/Jakeschincariol/instagram-agent-skill), MIT).

| # | Agen | Pekerjaan | Sumber aturan |
|---|------|-----------|---------------|
| 1 | Rina | Riset sudut konten | ig-viral |
| 2 | Pandu | Rencana minggu + pilih slot | ig-plan |
| 3 | Reno | Naskah Reel (3 hook, skrip, teks layar, beat) | ig-reel + 26 formula hook |
| 4 | Dara | Carousel pendamping | ig-carousel |
| 5 | Cika | Caption Job A dan Job B | ig-caption |
| 6 | Sinta | Urutan Story + corong DM | ig-story |
| 7 | Hana | Humanizer seluruh paket | ig-human |
| 8 | Eka | Review akhir, verdict siap syuting atau perbaiki dulu | ig-* (checklist) |

### Cara pakai

`/pipeline <ide>` di Dashboard (atau di tampilan 3D setelah memilih agen). Delapan agen bekerja berurutan:
output tiap agen menjadi bahan agen berikutnya, dan di kantor 3D agen yang selesai berjalan lewat lorong menyerahkan hasilnya ke meja agen
berikutnya. Hasilnya: satu draft per agen, ditambah **Paket konten** gabungan (riset, rencana, paket final yang sudah di-humanize, review).
Kartu progres di Dashboard punya tombol batal. Tiap agen juga bisa diberi tugas sendiri-sendiri seperti biasa.

Isi **Settings > Profil niche dan suara** sekali; semua agen membacanya (setara `voice.md` di skill aslinya).

### Yang berjalan di perangkat (port dari skill)

- Humanizer lokal (`engine/Humanizer.kt`, port `humanize.py`): buang karakter tak terlihat, ganti tanda pisah panjang dan kutip lengkung,
  ganti kata klise, tandai pola struktural. Leksikon `assets/slop.json` berbahasa Inggris, jadi pada teks Indonesia yang terkerja
  hanya bagian tipografi dan karakter tak terlihat; penulisan ulang gaya ditangani agen Hana.
- Lint caption lokal: pratinjau 125 karakter, jumlah hashtag (maks 5), tautan, panjang, jumlah ajakan.
- Daftar 26 formula hook (`assets/hooks.txt`) dibawa ke agen Rina, Pandu, dan Reno.

## v2 (rancangan ulang) - Fase 1

Beranda sekarang kantor 3D layar penuh dengan tombol melayang (Pengaturan, Artefak, Agen, Data) dan kolom perintah ke leader.

- **Agen**: tambah, hapus, ubah nama, nama tugas, ruangan, rupa, prompt, dan handler. Peran Leader, Co Leader, Staf.
  Hubungan "meneruskan tugas ke" diatur per agen. Pustaka skill: impor `skill.md` (frontmatter name dan description opsional) lalu aktifkan per agen.
  Agen Instagram lama tersedia sebagai template ("Template Tim Instagram").
- **Pengaturan**: OpenRouter, 9router, Gemini; tiap provider punya tombol "Dapatkan API" dan daftar model yang diambil dari provider
  (OpenRouter `/models`, 9router `{base}/models`, Gemini `models`), dengan pencarian.
- **Data**: niche, rekening, no WA, dan sejenisnya; nilai dienkripsi AES-GCM dengan kunci Android Keystore.
- **Belum di Fase 1**: ruang dua lantai dengan jumlah agen bebas dan klik agen untuk mengikuti (Fase 2, sementara maksimal 8 agen),
  leader yang memecah dan membagi tugas lewat hubungan (Fase 2), artefak mp4/mp3/pdf/jpg/zip, kirim ke model multimodal,
  generator lewat API, dan permintaan data oleh agen dengan persetujuan (Fase 3). Tab Artefak sementara masih menampilkan draft teks.

### Fase 5: batasan yang diperbaiki (v0.5.0)

- **Alat skill berjalan di perangkat.** Port Kotlin dari `hookscore.py`, `beats.py`, `detect.py`, `swipe.py`
  (`engine/HookScore.kt`, `Beats.kt`, `Detect.kt`, `Swipe.kt`). Reno kini menulis tiga hook, HookScore menilainya,
  naskah ditulis di hook pemenang, Beats memeriksa waktu dan menandai masalah, dan bila ada masalah nyata ada satu putaran perbaikan.
  Paket akhir ikut diberi panel Detect dan lint caption. Skor hook dan beat sama dengan skrip Python pada contoh uji.
- **Bahasa Indonesia.** `assets/slop_id.json` (leksikon klise, frasa pembuka, pola struktural), daftar kata hook Indonesia
  (taruhan, angka lisan, uang, pembuka lemah, sapaan), format Rp, dan penanda informal (nggak, banget, aja) di panel Detect.
- **Riset web.** Settings punya sakelar Google Search (grounding Gemini) untuk agen riset dan `/deep-research`; sumbernya dicantumkan
  di hasil. Selain itu kamu bisa menempel data reel (TSV), yang dirangking lokal berdasarkan views dibagi median akun,
  lalu dipakai Rina sebagai bukti.

### Batasan jujur

- Google Search hanya jalan di provider Gemini. Di 9router, Rina kembali ke hipotesis. Tautan sumber adalah pengalihan Google
  dan isinya harus kamu periksa sendiri; model bisa salah membaca sumber.
- Skor lokal adalah heuristik, bukan prediktor views dan bukan detektor AI. Penulis aslinya mengukur hookscore hanya baik
  memisahkan hook sungguhan dari hook sengaja buruk (AUC 0.83) dan hampir tidak membedakan hit dari miss kreator yang sama (AUC 0.56).
  Ambang untuk teks Indonesia adalah kalibrasi saya sendiri dan belum diuji pada korpus. Tidak ada klaim "lolos detektor".
- Pola formula hook (Swipe) baru punya padanan Indonesia untuk formula 1 sampai 5; sisanya hanya dikenali dalam bahasa Inggris.
- Tidak ada scraping Instagram, tidak ada posting, komentar, atau DM otomatis (melanggar ketentuan Instagram dan aturan skill);
  kamu yang syuting, mengunggah, dan menempel datanya.
- Kualitas hasil bergantung pada model yang dipilih dan pada profil suara yang kamu isi.

Lisensi dan atribusi bahan dari skill: `THIRD_PARTY.md`.
