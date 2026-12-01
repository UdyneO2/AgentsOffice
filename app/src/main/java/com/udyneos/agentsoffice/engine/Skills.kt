package com.udyneos.agentsoffice.engine

/**
 * Skill = alur kerja yang dipicu slash command.
 * - Single-shot: GOOGLE_WORKSPACE, HANDOFF, HUMANIZER
 * - Interaktif (sesi tanya-jawab): GRILL_ME, GRILLING
 * - Bertahap: DEEP_RESEARCH (rencana, riset per sub-pertanyaan, laporan)
 * - Rantai antar agen: PIPELINE (lihat Pipeline.kt)
 */
enum class Skill(val command: String, val label: String, val hint: String, val interactive: Boolean = false) {
    PIPELINE("/pipeline", "Pipeline Konten", "Rantai 8 agen: riset, rencana, reel, carousel, caption, story, humanizer, review"),
    GRILL_ME("/grill-me", "Grill Me", "Wawancara satu pertanyaan per giliran untuk menajamkan rencana", interactive = true),
    GRILLING("/grilling", "Grilling", "Cecar ide/keputusan satu per satu sampai ada verdict", interactive = true),
    GOOGLE_WORKSPACE("/google-workspace", "Google Workspace", "Susun hasil lalu simpan otomatis sebagai Google Docs"),
    DEEP_RESEARCH("/deep-research", "Deep Research", "Riset bertahap: rencana, sub-pertanyaan, laporan"),
    HANDOFF("/handoff", "Handoff", "Rangkum konteks + draft terbaru agen ini untuk diserahkan"),
    HUMANIZER("/humanizer", "Humanizer", "Tulis ulang teks agar tidak terdengar seperti AI");

    /** Aturan sistem untuk skill interaktif. */
    fun interviewRules(): String = when (this) {
        GRILL_ME -> """
            Kamu mewawancarai pengguna untuk menajamkan rencananya. Aturan:
            - Ajukan SATU pertanyaan per giliran, paling kritis dulu. Jangan memuji.
            - Setiap pertanyaan diakhiri baris "Rekomendasiku: ..." berisi jawaban default yang kamu sarankan.
            - Jika pertanyaan bisa dijawab dari jawaban sebelumnya, jangan tanya lagi; lanjut ke celah berikutnya.
            - Setelah 6-10 pertanyaan, atau jika pengguna bilang selesai, tulis "RINGKASAN:" diikuti: keputusan yang
              disepakati, asumsi yang masih berisiko, dan langkah berikutnya (berpoin). Setelah itu jangan bertanya lagi.
        """.trimIndent()

        GRILLING -> """
            Kamu mencecar ide/keputusan pengguna sebagai lawan debat yang adil. Aturan:
            - Satu tantangan atau pertanyaan per giliran: tantang premis, tunjukkan trade-off, tawarkan alternatif.
            - Singkat dan tajam, maksimal 4 kalimat per giliran.
            - Setelah 5-8 giliran, atau jika pengguna bilang selesai, tulis "RINGKASAN:" diikuti verdict
              (lanjut / ubah / batalkan), alasan utama, dan risiko yang tersisa.
        """.trimIndent()

        else -> ""
    }

    /** Prompt single-shot. Untuk skill interaktif/bertahap, alur ada di AgentEngine. */
    fun buildPrompt(task: String): String = when (this) {
        GOOGLE_WORKSPACE -> """
            Susun hasil berikut sebagai isi dokumen Google Docs: judul di baris pertama dengan '# ', lalu heading
            '## ' / '### ', paragraf ringkas, dan daftar berpoin '- ' bila perlu. Tanpa komentar di luar dokumen.

            Permintaan:
            $task
        """.trimIndent()

        HANDOFF -> """
            Padatkan konteks berikut menjadi dokumen handoff untuk agen lain dengan bagian: Tujuan, Status terkini,
            Keputusan yang sudah dibuat, Pekerjaan tersisa (berurutan), Risiko/blocker, Sumber atau draft relevan.
            Ringkas dan bisa langsung dilanjutkan tanpa membaca percakapan asli.

            Konteks:
            $task
        """.trimIndent()

        HUMANIZER -> """
            Tulis ulang teks berikut agar terbaca seperti manusia yang menulis: hapus kalimat penutup klise, pola
            "bukan X tetapi Y", daftar tiga yang dipaksakan, klaim membengkak, dan kata pengisi. Pertahankan makna
            dan fakta persis. Keluarkan hanya teks hasilnya.

            Teks:
            $task
        """.trimIndent()

        else -> task
    }

    companion object {
        data class Parsed(val skill: Skill?, val task: String)

        fun parse(input: String): Parsed {
            val t = input.trim()
            if (!t.startsWith("/")) return Parsed(null, t)
            val cmd = t.substringBefore(' ').lowercase()
            val skill = Skill.entries.firstOrNull { it.command == cmd } ?: return Parsed(null, t)
            return Parsed(skill, t.substringAfter(' ', "").trim())
        }
    }
}

/** Prompt untuk alur /deep-research bertahap. Tanpa akses web: model diminta jujur soal ketidakpastian. */
object ResearchPrompts {
    fun plan(topic: String) = """
        Pecah topik riset berikut menjadi 3 sampai 5 sub-pertanyaan yang saling melengkapi dan bisa dijawab terpisah.
        Keluarkan HANYA daftar bernomor, satu sub-pertanyaan per baris, tanpa pembuka atau penutup.

        Topik: $topic
    """.trimIndent()

    fun step(topic: String, question: String) = """
        Topik besar: $topic
        Sub-pertanyaan: $question

        Jawab sub-pertanyaan ini secara padat: temuan utama (berpoin), tingkat keyakinan (tinggi/sedang/rendah) untuk
        tiap temuan, dan hal yang perlu diverifikasi. Kamu tidak punya akses web; tandai jelas mana yang dugaan.
    """.trimIndent()

    fun report(topic: String, notes: String) = """
        Susun laporan riset final tentang: $topic

        Struktur: Ringkasan eksekutif, Temuan utama, Perbandingan opsi (tabel bila relevan), Risiko dan
        ketidakpastian, Rekomendasi, Pertanyaan terbuka. Gabungkan catatan di bawah, hilangkan pengulangan, dan
        pertahankan tanda keyakinan. Jangan menambah fakta di luar catatan.

        Catatan riset:
        $notes
    """.trimIndent()
}
