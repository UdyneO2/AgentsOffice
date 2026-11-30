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
| 3 | Skill multi-langkah, Google OAuth untuk /google-workspace, GitHub Actions, ROADMAP | ada di ZIP ini |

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
