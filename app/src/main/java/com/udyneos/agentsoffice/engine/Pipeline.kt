package com.udyneos.agentsoffice.engine

import com.udyneos.agentsoffice.data.Defaults

data class PipelineStatus(val step: Int, val total: Int, val label: String, val idea: String)

/**
 * Satu langkah pipeline. [build] menerima ide pengguna dan output semua langkah sebelumnya (kunci = id agen).
 * [clean] menjalankan pembersih humanizer lokal pada hasil; [lint] menambahkan lint caption.
 */
class PipelineStep(
    val agentId: String,
    val label: String,
    val clean: Boolean,
    val lint: Boolean,
    val build: (idea: String, prev: Map<String, String>) -> String,
)

object Pipeline {
    private fun Map<String, String>.get(id: String, max: Int) = (this[id] ?: "").take(max)

    const val REEL_MARK = "=== NASKAH REEL ==="
    const val CAROUSEL_MARK = "=== CAROUSEL ==="
    const val CAPTION_MARK = "=== CAPTION ==="
    const val STORY_MARK = "=== STORY ==="

    val steps: List<PipelineStep> = listOf(
        PipelineStep(Defaults.RISET, "Riset sudut", false, false) { idea, _ ->
            """
            Ide atau niche pengguna: $idea

            Riset arah konten untuk ide ini. Keluarkan:
            1. Lima sudut konten yang spesifik (bukan topik). Tiap sudut: sudutnya, mengapa mungkin berhasil, dan nomor serta nama formula hook yang cocok.
            2. Profil akun yang sebaiknya dipantau pengguna: 4 langsung, 4 adjacent, 2 outsized (jenis akunnya, bukan nama karangan), dan apa yang disalin dari tiap reel yang ia temukan (rumus, bukan video).
            3. Data apa yang harus ia tempel agar riset ini menjadi bukti (akun, followers, median, views, hook).

            Semua temuan adalah HIPOTESIS karena kamu tidak punya akses web. Maksimal 350 kata.
            """.trimIndent()
        },
        PipelineStep(Defaults.PLANNER, "Rencana minggu", false, false) { idea, prev ->
            """
            Ide pengguna: $idea

            Hasil riset:
            ${prev.get(Defaults.RISET, 3500)}

            Susun rencana seminggu (4-5 post, minimal 3 Reel, tidak ada dua tipe sama berurutan). Tiap baris: hari, jam, format,
            tipe (Proof/Teach/Opinion/Story/Offer), nomor hook, dan sudut spesifik. Lalu daftar ronde engagement 10 akun
            (5 reach, 3 peer, 2 buyer; jelaskan tipe akunnya, jangan mengarang nama).

            Tutup dengan SATU baris persis berformat:
            SLOT TERPILIH: <hari> | <format> | <sudut> | hook #<nomor>
            Itu slot yang dikerjakan tim sekarang.
            """.trimIndent()
        },
        PipelineStep(Defaults.REEL, "Naskah Reel", true, false) { idea, prev ->
            """
            Ide pengguna: $idea

            Rencana dari Perencana:
            ${prev.get(Defaults.PLANNER, 3500)}

            Kerjakan SLOT TERPILIH. Keluarkan: tiga hook dari formula berbeda (kalimat lisan + teks layar) beserta pilihanmu dan alasannya,
            naskah lisan dengan waktu tiap beat, daftar teks layar bertimestamp (maks 6 kata per kartu), dan baris loop.
            Tutup dengan blok:
            REEL SIAP
            hook: <nomor dan nama formula>
            durasi: <detik> dengan <jumlah> beat
            kartu layar: <jumlah>
            """.trimIndent()
        },
        PipelineStep(Defaults.CAROUSEL, "Carousel pendamping", true, false) { idea, prev ->
            """
            Ide pengguna: $idea

            Reel yang sudah ditulis. Pakai sudut yang sama tetapi JANGAN menyalin hook-nya. Carousel adalah versi berurutan
            dari ide yang sama dan harus melengkapi Reel, bukan mengulanginya:
            ${prev.get(Defaults.REEL, 3500)}

            Tulis carousel 6-10 slide sesuai kerangkamu (cover, taruhan, satu ide per slide, recap, CTA tunggal), lalu alt text untuk cover.
            """.trimIndent()
        },
        PipelineStep(Defaults.CAPTION, "Caption", true, false) { idea, prev ->
            """
            Ide pengguna: $idea

            Reel:
            ${prev.get(Defaults.REEL, 2500)}

            Carousel:
            ${prev.get(Defaults.CAROUSEL, 2500)}

            Tulis DUA caption: (1) untuk Reel (Job A) dan (2) untuk carousel (Job B). Untuk tiap caption sebut job-nya, baris pertama
            maksimal 125 karakter, satu ajakan dengan kata kunci satu kata, maksimal 5 hashtag, tanpa tautan, dan sebutkan istilah
            pencarian yang kamu selipkan.
            """.trimIndent()
        },
        PipelineStep(Defaults.STORY, "Urutan Story", true, false) { idea, prev ->
            """
            Ide pengguna: $idea

            Reel:
            ${prev.get(Defaults.REEL, 2000)}

            Caption:
            ${prev.get(Defaults.CAPTION, 1500)}

            Tulis urutan Story untuk hari tayang (3-7 frame) yang mengarahkan pengikut ke post ini TANPA memposting ulang kosong.
            Tiap frame: isi layar, ucapan, stiker. Ajakan di frame 4. Lalu jelaskan apa yang dilakukan setelah ada yang menjawab
            (membalas satu per satu; mereka bertindak dulu).
            """.trimIndent()
        },
        PipelineStep(Defaults.HUMAN, "Humanize paket", true, true) { idea, prev ->
            """
            Ide pengguna: $idea

            Tulis ulang keempat teks di bawah agar terbaca seperti manusia yang bicara dan menulis. Pertahankan struktur beat, angka, nama,
            dan teks layar; ubah hanya kalimat yang terdengar tertulis, dan tulis ulang sendiri semua pola struktural yang kamu kenali.
            Keluarkan HANYA empat blok ini, dengan penanda persis seperti ditulis, tanpa komentar tambahan:

            $REEL_MARK
            (naskah reel + teks layar)
            $CAROUSEL_MARK
            (slide + alt text)
            $CAPTION_MARK
            (kedua caption)
            $STORY_MARK
            (urutan story)

            Teks sumber.
            Reel:
            ${prev.get(Defaults.REEL, 3000)}

            Carousel:
            ${prev.get(Defaults.CAROUSEL, 2500)}

            Caption:
            ${prev.get(Defaults.CAPTION, 2000)}

            Story:
            ${prev.get(Defaults.STORY, 2000)}
            """.trimIndent()
        },
        PipelineStep(Defaults.REVIEW, "Review akhir", false, false) { idea, prev ->
            """
            Ide pengguna: $idea

            Periksa paket final berikut (sudah melewati humanizer):
            ${prev.get(Defaults.HUMAN, 7000)}

            Beri tabel butir dengan LULUS atau GAGAL dan satu alasan, daftar perbaikan paling berdampak (berurutan, konkret),
            lalu satu baris terakhir persis: VERDICT: SIAP SYUTING atau VERDICT: PERBAIKI DULU.
            """.trimIndent()
        },
    )

    /** Paket gabungan untuk tab Draft: riset, rencana, hasil akhir yang sudah di-humanize, dan review. */
    fun combine(idea: String, outputs: Map<String, String>): String = buildString {
        append("PAKET KONTEN: ").append(idea).append("\n")
        fun section(title: String, id: String) {
            val body = outputs[id] ?: return
            append("\n\n==================== ").append(title).append("\n\n").append(body.trim())
        }
        section("1. RISET SUDUT (hipotesis)", Defaults.RISET)
        section("2. RENCANA MINGGU", Defaults.PLANNER)
        section("3. PAKET FINAL (REEL, CAROUSEL, CAPTION, STORY)", Defaults.HUMAN)
        section("4. REVIEW", Defaults.REVIEW)
        append("\n\nNaskah mentah per agen tersimpan sebagai draft terpisah. Tidak ada yang diposting; kamu yang syuting dan mengunggah.")
    }
}
