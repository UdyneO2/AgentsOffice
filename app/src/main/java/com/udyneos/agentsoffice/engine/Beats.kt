package com.udyneos.agentsoffice.engine

import java.util.Locale

class Beat(
    val n: Int,
    val start: Double,
    val dur: Double,
    val words: Int,
    val text: String,
    val concrete: Int,
    var label: String = "",
    val flags: MutableList<String> = mutableListOf(),
)

class BeatReport(
    val wpm: Double,
    val target: Double?,
    val totalSeconds: Double,
    val totalWords: Int,
    val beats: List<Beat>,
    val notes: List<String>,
    /** Catatan yang menuntut perbaikan naskah (hook terlalu panjang, beat terlalu lama, run abstrak), bukan sekadar info. */
    val problems: List<String>,
) {
    fun render(): String = buildString {
        append("BEAT SHEET LOKAL  ·  $totalWords kata  ·  ~${String.format(Locale.US, "%.1f", totalSeconds)} detik pada ${wpm.toInt()} wpm")
        if (target != null) append("  ·  target ${target.toInt()} detik")
        append('\n')
        beats.forEach { b ->
            append("  ").append(Beats.tc(b.start)).append("  ").append(String.format(Locale.US, "%4.1f", b.dur)).append("s  ")
                .append(b.label.padEnd(8)).append(b.text).append('\n')
            b.flags.forEach { append("            ^ ").append(it).append('\n') }
        }
        notes.forEach { append("- ").append(it).append('\n') }
    }
}

/**
 * Port Kotlin dari beats.py (skill ig-reel, MIT): ubah naskah jadi beat sheet bertimecode dan tandai empat hal yang membunuh
 * Reel saat diedit. Durasi adalah perkiraan dari jumlah kata pada kecepatan wpm tertentu (bawaan 165), bukan pengganti rekaman.
 */
object Beats {
    private val WORD_RE = Regex("[A-Za-z0-9$%'’-]+")
    private val SENT_RE = Regex("[^.!?]+[.!?]*")
    private val CONCRETE_RE = Regex("\\$\\s?\\d|\\b\\d[\\d,.]*\\b|(?<!^)\\b[A-Z][a-z]{2,}\\b", RegexOption.MULTILINE)
    private val STOPWORDS = setOf(
        "the", "a", "an", "and", "or", "but", "if", "of", "to", "in", "on", "for", "with", "that", "this", "it",
        "is", "are", "was", "were", "be", "been", "you", "your", "i", "my", "me", "we", "our", "they", "them",
        "he", "she", "so", "just", "not", "no", "do", "did", "does", "have", "has", "had", "will", "can", "at",
        "as", "by", "from", "out", "up", "off", "one", "all",
        // Indonesia
        "yang", "dan", "di", "ke", "dari", "ini", "itu", "untuk", "dengan", "pada", "adalah", "akan", "juga",
        "atau", "tapi", "tetapi", "kalau", "kalo", "jika", "karena", "sudah", "udah", "belum", "tidak", "nggak",
        "gak", "bukan", "aku", "saya", "kamu", "kita", "kami", "kalian", "dia", "mereka", "ada", "jadi", "aja",
        "saja", "lagi", "sih", "dong", "nih", "kok", "lho", "deh", "buat", "biar", "bisa", "mau", "punya",
    )

    private const val HOOK_WINDOW = 3.0
    private const val MAX_BEAT = 4.0
    private const val ABSTRACT_RUN = 3

    private fun words(text: String): List<String> {
        val t = text.replace(Regex("(?<=\\d),(?=\\d)"), "").replace(Regex("(?<=\\d)\\.(?=\\d{3}(?!\\d))"), "")
        return WORD_RE.findAll(t).map { it.value }.toList()
    }

    private fun pretty(token: String) = token.replace(Regex("(\\d)(?=(\\d{3})+$)"), "$1,")

    fun tc(seconds: Double): String {
        val m = (seconds / 60).toInt()
        val s = seconds - m * 60
        return String.format(Locale.US, "%d:%04.1f", m, s)
    }

    private fun splitBeats(raw: String, wps: Double): List<String> {
        val beats = ArrayList<String>()
        for (line in raw.lines().map { it.trim() }) {
            if (line.isEmpty()) continue
            if (words(line).size / wps <= MAX_BEAT * 1.5) {
                beats += line
                continue
            }
            val parts = SENT_RE.findAll(line).map { it.value.trim() }.filter { it.isNotEmpty() }.toList()
            var buf = ""
            for (part in parts) {
                val candidate = "$buf $part".trim()
                if (buf.isNotEmpty() && words(candidate).size / wps > MAX_BEAT) {
                    beats += buf
                    buf = part
                } else buf = candidate
            }
            if (buf.isNotEmpty()) beats += buf
        }
        return beats
    }

    fun analyse(raw: String, wpm: Double = 165.0, target: Double? = null): BeatReport? {
        val wps = wpm / 60.0
        val texts = splitBeats(raw, wps)
        if (texts.isEmpty()) return null

        val rows = ArrayList<Beat>()
        var clock = 0.0
        texts.forEachIndexed { i, text ->
            val n = words(text).size
            val dur = n / wps
            rows += Beat(i + 1, clock, dur, n, text, CONCRETE_RE.findAll(text).count())
            clock += dur
        }
        val total = clock

        for (r in rows) if (r.n == 1 || r.start + r.dur <= HOOK_WINDOW) r.label = "HOOK"
        rows.last().label = if (rows.last().label != "HOOK") "CTA" else "HOOK/CTA"
        val half = total / 2
        for (r in rows) if (r.label.isEmpty() && r.start <= half && half < r.start + r.dur) r.label = "MID"

        val notes = ArrayList<String>()
        val problems = ArrayList<String>()
        fun f1(d: Double) = String.format(Locale.US, "%.1f", d)

        if (rows[0].dur > HOOK_WINDOW) {
            rows[0].flags += "hook ${f1(rows[0].dur)} detik, melewati batas ${HOOK_WINDOW.toInt()} detik"
            val msg = "Beat 1 butuh ${f1(rows[0].dur)} detik. Pangkas jadi ${(HOOK_WINDOW * wps).toInt()} kata atau kurang, atau hook baru mendarat setelah keputusan scroll diambil."
            notes += msg; problems += msg
        }
        if (rows[0].concrete == 0) {
            val msg = "Beat 1 tanpa angka dan tanpa nama. Hook tanpa hal yang bisa dicek adalah yang di-scroll."
            notes += msg; problems += msg
        }

        for (r in rows) if (r.dur > MAX_BEAT) r.flags += "${f1(r.dur)} detik pada satu beat"
        val longBeats = rows.filter { it.dur > MAX_BEAT }.map { it.n }
        if (longBeats.isNotEmpty()) {
            val msg = "Beat ${longBeats.joinToString(", ")} melewati ${MAX_BEAT.toInt()} detik. Pecah barisnya atau ganti isi layar di tengahnya. Frame yang diam adalah tempat orang pergi."
            notes += msg; problems += msg
        }

        var run = 0
        var start: Int? = null
        for (r in rows) {
            if (r.concrete == 0) {
                run++
                if (start == null) start = r.n
                if (run == ABSTRACT_RUN) {
                    val msg = "Beat $start-${r.n} tidak ada yang konkret. Taruh angka, nama, atau harga di salah satunya."
                    notes += msg; problems += msg
                }
            } else { run = 0; start = null }
        }

        fun content(t: String) = words(t).map { it.lowercase() }.filter { it !in STOPWORDS }.toSet()
        val loop = (content(rows.first().text) intersect content(rows.last().text)).map { pretty(it) }.sorted()
        if (loop.isNotEmpty()) {
            notes += "Loop: beat terakhir mengulang \"${loop.take(3).joinToString(", ")}\" dari hook. Tontonan kedua adalah jangkauan gratis."
        } else {
            notes += "Tidak ada loop. Beat terakhir tidak berbagi kata dengan hook, jadi video berakhir datar. Gema satu kata dari beat 1 adalah replay termurah."
        }

        if (target != null) {
            val delta = total - target
            when {
                kotlin.math.abs(delta) <= target * 0.1 -> notes += "Durasi sesuai target (${f1(total)} detik dari $target)."
                delta > 0 -> { val m = "Lebih ${f1(delta)} detik dari target. Pangkas sekitar ${(delta * wps).toInt()} kata."; notes += m; problems += m }
                else -> notes += "Kurang ${f1(-delta)} detik dari target. Tambah ${(-delta * wps).toInt()} kata atau syuting pendek saja. Pendek biasanya benar."
            }
        }
        return BeatReport(wpm, target, total, rows.sumOf { it.words }, rows, notes, problems)
    }
}
