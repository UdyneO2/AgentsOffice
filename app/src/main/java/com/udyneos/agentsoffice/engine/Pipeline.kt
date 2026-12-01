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

    const val KEY_SWIPE = "_swipe"
    const val KEY_GROUNDED = "_grounded"
    const val KEY_REEL_REPORT = "_reelreport"

    private val HOOK_LINE = Regex("(?im)^\\s*HOOK\\s*[1-3]\\s*(?:\\[[^\\]]*\\])?\\s*[:.)\\-]\\s*(.+?)\\s*$")

    /** Ambil hook dari jawaban fase 1. Tanda kutip pembungkus dibuang. */
    fun parseHooks(text: String): List<String> =
        HOOK_LINE.findAll(text).map { it.groupValues[1].trim().trim('"', '\u201C', '\u201D') }.filter { it.isNotBlank() }.toList()

    /** Fase 2 Reno: naskah di atas hook pemenang. */
    fun reelScriptPrompt(idea: String, planner: String, winner: String, board: String): String = """
        Ide pengguna: $idea

        Rencana dari Perencana:
        ${planner.take(3000)}

        Tiga hook sudah dinilai oleh pemeriksa lokal di perangkat (heuristik, bukan prediksi views):
        $board

        Hook pemenang: "$winner"
        Tulis naskah Reel di atas hook ini. Boleh memperbaiki kata hook bila skor terlemahnya bisa dinaikkan, tapi pertahankan idenya.
        Aturan: satu ide per baris, tiap baris satu beat, hook harus bisa diucapkan di bawah 3 detik, ada angka atau nama di hook,
        dan beat terakhir menggemakan satu kata dari hook.
        Format PERSIS:
        HOOK FINAL: <kalimat>
        NASKAH LISAN:
        <satu baris per beat; baris pertama adalah hook final>
        TEKS LAYAR:
        <timestamp, maks 6 kata per kartu>
        LOOP: <kata yang digemakan>
        REEL SIAP
        hook: <nomor dan nama formula>
        durasi: <detik> dengan <jumlah> beat
        kartu layar: <jumlah>
    """.trimIndent()

    fun reelRepairPrompt(script: String, problems: List<String>): String = """
        Pemeriksa beat lokal menemukan masalah pada naskah ini:
        ${problems.joinToString("\n") { "- $it" }}

        Perbaiki HANYA naskah lisannya agar masalah itu hilang. Pertahankan angka, nama, dan ide. Keluarkan ulang seluruh blok
        (HOOK FINAL, NASKAH LISAN, TEKS LAYAR, LOOP, REEL SIAP) dengan format yang sama.

        Naskah sekarang:
        $script
    """.trimIndent()

    private val TIME_PREFIX = Regex("^[\\[(]?\\d{1,2}:\\d{2}(?:\\s*[-\\u2013]\\s*\\d{1,2}:\\d{2})?[\\])]?\\s*[-:.]?\\s*")

    /** Baris-baris naskah lisan (tanpa timecode atau bullet) untuk dianalisis Beats. Null bila blok tidak ditemukan. */
    fun spokenScript(text: String): String? {
        val m = Regex("(?is)NASKAH LISAN\\s*:?\\s*(.+?)(?:\\n\\s*TEKS LAYAR|\\n\\s*LOOP\\s*:|\\n\\s*REEL SIAP|$)").find(text) ?: return null
        val lines = m.groupValues[1].lines().map { it.trim().trimStart('-', '*', '\u2022').trim().replace(TIME_PREFIX, "").trim() }
            .filter { it.isNotBlank() }
        return if (lines.isEmpty()) null else lines.joinToString("\n")
    }

    const val REEL_MARK = "=== NASKAH REEL ==="
    const val CAROUSEL_MARK = "=== CAROUSEL ==="
    const val CAPTION_MARK = "=== CAPTION ==="
    const val STORY_MARK = "=== STORY ==="

    val steps: List<PipelineStep> = listOf(
        PipelineStep(Defaults.RISET, "Riset sudut", false, false) { idea, prev ->
            val swipe = prev[KEY_SWIPE].orEmpty()
            val grounded = prev[KEY_GROUNDED] == "1"
            buildString {
                append("Ide atau niche pengguna: ").append(idea).append("\n\n")
                if (swipe.isNotBlank()) {
                    append("Data reel yang ditempel pengguna, sudah dirangking lokal berdasarkan views dibagi median akunnya. ")
                    append("Ini bukti nyata dan lebih berbobot daripada dugaanmu; kutip akun dan angkanya saat menyusun sudut:\n")
                    append(swipe).append("\n\n")
                }
                append("Riset arah konten untuk ide ini. Keluarkan:\n")
                append("1. Lima sudut konten yang spesifik (bukan topik). Tiap sudut: sudutnya, mengapa mungkin berhasil, dan nomor serta nama formula hook yang cocok.\n")
                append("2. Profil akun yang sebaiknya dipantau pengguna: 4 langsung, 4 adjacent, 2 outsized, dan apa yang disalin dari tiap reel (rumus, bukan video).\n")
                if (swipe.isBlank()) append("3. Data apa yang harus ia tempel agar riset ini menjadi bukti (akun, followers, median, views, hook).\n")
                append("\n")
                if (grounded) {
                    append("Kamu punya Google Search. Cari dulu, pakai hanya yang kamu temukan, dan tandai klaim yang tidak punya sumber sebagai HIPOTESIS. ")
                    append("Jangan mengarang nama akun atau angka views.")
                } else {
                    append("Semua temuan adalah HIPOTESIS karena kamu tidak punya akses web. Jangan mengarang nama akun atau angka views.")
                }
                append(" Maksimal 350 kata.")
            }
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
        // Fase 1 Reno: hanya tiga hook. Mesin menilainya secara lokal, lalu meminta naskah di hook pemenang (lihat AgentEngine).
        PipelineStep(Defaults.REEL, "Naskah Reel", true, false) { idea, prev ->
            """
            Ide pengguna: $idea

            Rencana dari Perencana:
            ${prev.get(Defaults.PLANNER, 3500)}

            Kerjakan SLOT TERPILIH. Tulis TIGA hook dari tiga formula berbeda (pakai nomor hook di rencana bila ada).
            Format PERSIS, satu baris per hook, hanya kalimat yang diucapkan, tanpa teks lain:
            HOOK 1 [#nomor nama formula]: <kalimat lisan>
            HOOK 2 [#nomor nama formula]: <kalimat lisan>
            HOOK 3 [#nomor nama formula]: <kalimat lisan>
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
        outputs[KEY_SWIPE]?.takeIf { it.isNotBlank() }?.let {
            append("\n\n==================== 0. DATA TEMPELAN (peringkat lokal)\n\n").append(it.trim())
        }
        section("1. RISET SUDUT", Defaults.RISET)
        section("2. RENCANA MINGGU", Defaults.PLANNER)
        section("3. PAKET FINAL (REEL, CAROUSEL, CAPTION, STORY)", Defaults.HUMAN)
        outputs[KEY_REEL_REPORT]?.takeIf { it.isNotBlank() }?.let {
            append("\n\n==================== 3b. PENILAIAN LOKAL REEL\n\n").append(it.trim())
        }
        section("4. REVIEW", Defaults.REVIEW)
        append("\n\nNaskah mentah per agen tersimpan sebagai draft terpisah. Tidak ada yang diposting; kamu yang syuting dan mengunggah.")
    }
}
