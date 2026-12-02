# Roadmap

## Selesai
- v0.1 Core: Gemini + 9router, Material You, 4 tab, mesin agen
- v0.2 Kantor 3D: 6 ruangan, animasi per state, kamera ikut/geser
- v0.3 Skill multi-langkah, ekspor Google Docs, GitHub Actions
- v0.4 8 agen konten Instagram, karakter voxel dari sprite, /pipeline dengan serah-terima di kantor 3D

## Roadmap v2 (rancangan ulang, 7 poin konsep)

Konsep: kantor 3D sebagai beranda, tombol melayang (Pengaturan, Artefak, Agen, Data). Banyak agen dengan peran
Leader / Co Leader / Staf, saling terhubung, hasil berupa artefak.

| Fase | Fokus | Status |
|------|-------|--------|
| 1 | Beranda 3D + tombol melayang; CRUD agen (nama, tugas, ruangan, rupa, prompt, handler); peran + hubungan antar agen; impor `skill.md` per agen; Pengaturan (OpenRouter / 9router / Gemini, tombol Dapatkan API, daftar model hasil fetch + pencarian); tab Data terenkripsi (Keystore); Artefak masih draft teks. Batas sementara: maks 8 agen, 1 lantai | ada di ZIP ini (belum dikompilasi) |
| 2 | Ruangan bersama (1 ruangan = 2 kamar, maks 6 agen), maks 16 agen, 2 lantai dengan lift (lantai 2 muncul saat ruangan ke-5 dibutuhkan, 4 ruangan per lantai); ketuk agen = kamera mengikuti (lintas lantai); leader memecah tugas lewat hubungan, penerima melanjutkan lewat handler (rantai maks 3 tingkat, tanpa siklus), kerja paralel + antrean per agen | ada di ZIP ini (belum dikompilasi dan belum diuji di perangkat) |
| 3 | Artefak sungguhan: md, pdf, jpg, mp3, mp4, zip disimpan di penyimpanan app; unduh dan bagikan; kirim ke model yang mendukung modalitasnya (filter dari metadata model); generator lewat API (opsional) | rencana |
| 4 | Agen meminta data dari tab Data (niche, rekening, no WA, dll) dengan dialog persetujuan per permintaan; streaming SSE + tombol Stop; tool-call antar agen | rencana |
| 5 | Jadwal rutin (WorkManager), impor/ekspor konfigurasi agen (JSON), API key ke Keystore, uji unit (MockK/JUnit5), polesan performa 3D untuk 16 agen | rencana |

### Fase 2 (v0.7.0): apa yang berubah

- Ruangan = nama ruangan yang sama (`data/OfficeRules.kt`). 1 ruangan 10x6 berisi 2 kamar disekat, 3 meja per kamar. Ruangan ke-7 agen
  meluap ke ruangan baru. Maks 8 ruangan = 2 lantai x 4 ruangan; agen ke-17 atau ruangan ke-9 ditolak di tab Agen.
- Lantai 2 dihubungkan lift di tengah kantor (agen naik/turun otomatis saat serah-terima atau kembali ke lobi). Chip "Lt 1 / Lt 2" di atas;
  lantai di atas lantai yang dilihat disembunyikan supaya kamera dari atas bisa melihat ke dalam.
- Ketuk agen di 3D untuk mengikuti; kamera pindah lantai sendiri. Chip nama agen tetap ada sebagai cadangan.
- Kerja tim (`AgentEngine.startTeam`): tugas biasa ke leader yang punya hubungan keluar dibagi ke penerima (JSON penugasan dari leader),
  penerima yang punya hubungan keluar boleh membagi lagi (maks 3 tingkat, agen yang sudah ada di rantai dilewati), hasil digabung naik ke atasan.
  Tiap agen menyimpan artefak teks bagiannya; leader menyimpan hasil akhir. Agen yang selesai berjalan ke meja atasannya.
- Uji unit untuk aturan ruangan: `app/src/test/.../OfficeRulesTest.kt` (JUnit4).

### Masih rencana di Fase 2 (belum dikerjakan)

- Ketuk agen memakai proyeksi manual dengan FOV perkiraan (`CameraRig.FOV_V_DEG`); kalibrasi bila ketukan meleset.
- Klik meja/ruangan kosong, label nama di atas kepala agen, dan sofa/perabot tambahan.

### Risiko dan catatan jujur

- Kode belum dikompilasi di lingkungan pembuatnya; build pertama bisa menampilkan error kecil.
- 16 agen x karakter 3D + dua lantai berat untuk perangkat kelas bawah: perlu uji performa di perangkat nyata.
- Pembagian tugas bergantung pada model yang patuh format JSON; bila JSON tak terbaca, leader mengerjakan sendiri.
- Kirim artefak ke model hanya bila model benar-benar mendukung modalitas itu; tidak ada transkode otomatis.
- Daftar model OpenRouter punya metadata modalitas; 9router tidak selalu, jadi filter modalitas di 9router bisa kurang akurat.

## Selesai (riwayat)
- v0.1 Core: Gemini + 9router, Material You, 4 tab, mesin agen
- v0.2 Kantor 3D: 6 ruangan, animasi per state, kamera ikut/geser
- v0.3 Skill multi-langkah, ekspor Google Docs, GitHub Actions
- v0.4 8 agen konten Instagram, karakter voxel, /pipeline
- v0.5 Alat skill di perangkat (HookScore, Beats, Detect, Swipe), bahasa Indonesia, riset web Gemini
- v2 Fase 1 (lihat tabel di atas)

## Ide lain (belum dijadwalkan)
- Agen Engagement dan Audit sebagai template tambahan
- Label nama 3D di atas kepala agen
- Ekspor ke Google Sheets/Slides
