package com.udyneos.agentsoffice.engine

import java.util.Locale
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** Deteksi bahasa kasar (Indonesia atau Inggris) dari kata fungsi, agar daftar kata yang tepat dipakai. */
object TextLang {
    private val ID_MARKERS = setOf(
        "yang", "dan", "di", "ini", "itu", "untuk", "dengan", "tidak", "adalah", "akan", "aku", "kamu", "saya",
        "nggak", "gak", "banget", "aja", "udah", "dari", "ke", "pada", "juga", "karena", "sudah", "bisa", "jadi",
        "kita", "kalian", "jangan", "cuma", "bukan", "belum", "lagi", "sama", "buat", "biar", "kalau", "kalo",
    )

    fun isIndonesian(text: String): Boolean {
        val w = Regex("[A-Za-z]+").findAll(text).map { it.value.lowercase() }.toList()
        if (w.size < 3) return false
        return w.count { it in ID_MARKERS }.toDouble() / w.size >= 0.12
    }
}

class CheckResult(val score: Double, val detail: String)

class HookResult(
    val hook: String,
    val checks: Map<String, CheckResult>,
    val overall: Double,
    val verdict: String,
    val flags: List<String>,
    val indonesian: Boolean,
) {
    val weakest: String get() = HookScore.CHECKS.minByOrNull { checks.getValue(it).score } ?: HookScore.CHECKS.first()
}

/**
 * Port Kotlin dari hookscore.py (skill ig-reel, MIT). Lima heuristik lokal pada teks: panjang, kekonkretan,
 * taruhan, payload di depan, dan penyapaan penonton. Rumus akhir sama: rata-rata*0.6 + terendah*0.4 - 15 per pelanggaran.
 * Ditambah daftar kata bahasa Indonesia. Ini BUKAN prediktor views: dalam uji penulis aslinya ia hanya memisahkan
 * hook asli dari hook sengaja buruk (AUC 0.83), dan nyaris tidak membedakan hit dari miss milik kreator yang sama (AUC 0.56).
 * Penyimpangan sengaja dari aslinya: pembuka lemah dicocokkan per kata utuh (aslinya per awalan, sehingga "so" mengenai "something").
 */
object HookScore {
    val CHECKS = listOf("PANJANG", "KONKRET", "TARUHAN", "DEPAN", "SAPAAN")

    private val WORD_RE = Regex("[A-Za-z0-9$%'’-]+")
    private val NUMBER_RE = Regex(
        "\\brp\\.?\\s?\\d(?:[\\d,.]*\\d)?(?:\\s?(?:rb|jt|ribu|juta|miliar|k|m)\\b)?" +
            "|\\$\\s?\\d[\\d,]*(?:\\.\\d+)?" +
            "|\\b\\d(?:[\\d,.]*\\d)?\\s?" +
            "(?:%|k\\b|x\\b|hrs?\\b|hours?\\b|mins?\\b|minutes?\\b|days?\\b|weeks?\\b|months?\\b|years?\\b" +
            "|persen\\b|jam\\b|menit\\b|detik\\b|hari\\b|minggu\\b|bulan\\b|tahun\\b|kali\\b|rb\\b|jt\\b|ribu\\b|juta\\b)?",
        RegexOption.IGNORE_CASE,
    )
    private val PROPER_RE = Regex("(?<!^)\\b[A-Z][a-z]{2,}\\b")
    private val HASHTAG_RE = Regex("(?:^|\\s)#\\w+")
    private val EMOJI_RE = Regex("[\\x{1F300}-\\x{1FAFF}\\u2600-\\u27BF]")
    private val PRICE_RE = Regex("(?i)\\$\\s?\\d|\\brp\\.?\\s?\\d")

    private val SPOKEN_NUMBERS = setOf(
        "zero", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
        "fifteen", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety", "hundred",
        "thousand", "million", "billion", "dozen", "half", "twice", "triple",
        // Indonesia. "satu" sengaja tidak ada, sama seperti "one": lebih sering pengisi daripada jumlah.
        "nol", "dua", "tiga", "empat", "lima", "enam", "tujuh", "delapan", "sembilan", "sepuluh", "sebelas",
        "belas", "puluh", "ratus", "ribu", "juta", "miliar", "milyar", "triliun", "lusin", "setengah", "dua kali",
    )
    private val MONEY_WORDS = setOf(
        "dollars", "dollar", "bucks", "grand", "percent", "cents", "millionaire", "billionaire", "revenue",
        "profit", "salary", "rent",
        "rupiah", "rp", "persen", "cuan", "omzet", "untung", "gaji", "harga", "dolar", "miliarder", "jutawan",
        "bayaran", "tarif", "modal", "cicilan", "utang", "hutang", "tagihan",
    )
    private val STAKES = setOf(
        "stop", "never", "wrong", "mistake", "mistakes", "lost", "lose", "losing", "cost", "costs", "broke",
        "broken", "failed", "failure", "fail", "nobody", "no", "not", "don't", "dont", "doesn't", "didn't",
        "can't", "won't", "quit", "quitting", "fired", "deleted", "delete", "killed", "kills", "kill",
        "replaced", "replaces", "cut", "beat", "free", "paid", "charged", "hired", "saved", "first",
        "banned", "illegal", "worst", "hate", "hated", "wasted", "waste", "scam", "lie", "lied", "lying",
        "truth", "secret", "hidden", "stole", "stolen", "before", "until", "instead", "but", "except", "unless",
        "problem", "risk", "danger", "warning", "regret", "wish", "should", "shouldn't", "still", "already",
        "only", "without", "versus", "vs", "actually",
        // Indonesia
        "berhenti", "jangan", "tidak", "nggak", "gak", "enggak", "bukan", "belum", "tanpa", "salah", "keliru",
        "rugi", "kerugian", "kehilangan", "hilang", "kalah", "gagal", "bangkrut", "bohong", "dibohongi", "tipu",
        "penipuan", "rahasia", "tersembunyi", "gratis", "mahal", "boros", "sia-sia", "menyesal", "sesal",
        "bahaya", "risiko", "peringatan", "dilarang", "terlarang", "diblokir", "dipecat", "dihapus", "hapus",
        "ternyata", "padahal", "kecuali", "sebelum", "sampai", "malah", "justru", "harusnya", "seharusnya",
        "terburuk", "benci", "menggantikan", "digantikan", "kenapa", "mengapa", "lawan", "daripada", "cuma",
        "hanya", "masih", "sudah", "ngaku", "kapok",
    )
    private val WEAK_OPENERS = listOf(
        "so", "ok", "okay", "hey", "hi", "hello", "guys", "yo", "alright", "welcome", "today", "basically",
        "honestly", "look", "listen", "um", "just", "let", "lets", "let's", "i wanted", "i want", "one of",
        "have you", "did you", "do you", "are you", "in this", "in today", "the thing", "a lot", "there is",
        "there are", "this is", "it is", "as a", "when it", "if you've", "you know",
        // Indonesia
        "halo", "hai", "hei", "hello", "guys", "teman", "oke", "nah", "jadi", "hari ini", "kali ini", "di video",
        "di reel", "sebenarnya", "jujur", "begini", "gini", "kalian tahu", "tahukah", "pernah nggak",
        "pernah gak", "apakah kamu", "aku mau", "saya mau", "aku akan", "saya akan", "ini adalah", "ada banyak",
        "banyak yang", "selamat datang", "assalamualaikum",
    )
    private val IMPERATIVES = setOf(
        "stop", "steal", "copy", "delete", "try", "watch", "read", "save", "use", "build", "make", "write",
        "send", "take", "start", "quit", "never", "always", "don't", "dont", "do", "put", "run", "check",
        "berhenti", "jangan", "coba", "tonton", "baca", "simpan", "pakai", "gunakan", "bikin", "buat", "tulis",
        "kirim", "ambil", "mulai", "hapus", "cek", "catat", "contek", "tiru", "stop", "salin",
    )
    private val YOU_RE = Regex("\\b(you|your|you're|youre|yourself|kamu|kau|anda|kalian|lo|lu|engkau|dirimu)\\b")
    private val ME_RE = Regex("\\b(i|my|me|we|our|aku|saya|gue|gua|gw|kami|kita)\\b")

    private class Breaker(val regex: Regex, val message: String)
    private val DEALBREAKERS = listOf(
        Breaker(Regex("(?i)^\\s*(?:stop scrolling|don'?t scroll)"), "Dibuka dengan \"stop scrolling\". Meminta perhatian membuktikan kamu belum layak mendapatkannya."),
        Breaker(Regex("(?i)\\b(?:in (?:this|today'?s) (?:video|reel)|i'?m going to show you|i'?ll show you how)\\b"), "Pembukaan ala video. Hapus dan mulai dari isinya."),
        Breaker(Regex("(?i)^\\s*(?:hey |hi |what'?s up |welcome )"), "Sapaan. Tidak ada yang membuka feed untuk disapa."),
        Breaker(Regex("(?i)^\\s*(?:stop scroll|jangan scroll|berhenti scroll)"), "Dibuka dengan \"jangan scroll\". Meminta perhatian membuktikan kamu belum layak mendapatkannya."),
        Breaker(Regex("(?i)\\b(?:(?:di|dalam) (?:video|reel) (?:ini|kali ini)|kali ini (?:aku|saya|kita) (?:akan|mau)|(?:aku|saya) (?:akan|mau) (?:kasih|tunjuk\\w*|ajar\\w*))\\b"), "Pembukaan ala video. Hapus dan mulai dari isinya."),
        Breaker(Regex("(?i)^\\s*(?:halo|hai|hei|selamat datang|assalamualaikum)\\b"), "Sapaan. Tidak ada yang membuka feed untuk disapa."),
        Breaker(HASHTAG_RE, "Ada hashtag di hook. Hashtag ada di bawah caption, kalau perlu."),
        Breaker(EMOJI_RE, "Ada emoji di hook. Teks layar seukuran hook cukup untuk kata atau emoji, tidak keduanya."),
    )

    private fun clamp(n: Double) = max(0.0, min(100.0, n))

    fun words(text: String): List<String> {
        // "$18,000" dan "Rp18.000.000" diucapkan sebagai satu kata, jadi dihitung satu kata.
        val t = text.replace(Regex("(?<=\\d),(?=\\d)"), "").replace(Regex("(?<=\\d)\\.(?=\\d{3}(?!\\d))"), "")
        return WORD_RE.findAll(t).map { it.value }.toList()
    }

    private fun norm(w: String) = w.lowercase().trim('\'', '’')

    private fun checkLength(text: String): CheckResult {
        val n = words(text).size
        val secs = n / 2.75
        val chars = text.trim().length
        var score = when {
            n in 5..12 -> 100.0
            n < 5 -> clamp(100.0 - (5 - n) * 20)
            else -> clamp(100.0 - (n - 12) * 11)
        }
        if (chars > 60) score -= 12.0
        return CheckResult(clamp(score), "$n kata, $chars karakter, ~${String.format(Locale.US, "%.1f", secs)} detik diucapkan (target 5-12 kata)")
    }

    private fun checkSpecificity(text: String): CheckResult {
        val nums = NUMBER_RE.findAll(text).map { it.value.trim() }.filter { it.isNotEmpty() }.toList()
        val propers = PROPER_RE.findAll(text).map { it.value }.toSet()
        val low = words(text).map { norm(it) }
        val spoken = low.filter { it in SPOKEN_NUMBERS || it in MONEY_WORDS }
        val hits = nums.size + propers.size + spoken.size
        val score = if (hits == 0) 15.0 else clamp(45.0 + hits * 30)
        val found = (nums.take(2) + propers.sorted().take(2) + spoken.take(2)).joinToString(", ")
        val detail = "$hits penanda konkret" + if (found.isNotEmpty()) ": $found" else " - tanpa angka, nama, atau hal yang bisa dicek"
        return CheckResult(score, detail)
    }

    private fun checkStakes(text: String): CheckResult {
        val hits = words(text).map { norm(it) }.filter { it in STAKES }
        val markers = hits.toSortedSet().toMutableList()
        if (PRICE_RE.containsMatchIn(text)) markers.add("harga")
        val n = markers.size
        val score = when (n) { 0 -> 20.0; 1 -> 70.0; else -> 100.0 }
        val detail = "$n penanda ketegangan" + if (markers.isNotEmpty()) ": ${markers.take(4).joinToString(", ")}" else " - tidak ada yang dipertaruhkan di baris ini"
        return CheckResult(clamp(score), detail)
    }

    private fun weakOpener(low: List<String>): String? {
        val opener = low.take(2).joinToString(" ")
        for (weak in WEAK_OPENERS) {
            if (opener == weak || opener.startsWith("$weak ") || low[0] == weak) return weak
        }
        return null
    }

    private fun checkFrontload(text: String): CheckResult {
        val w = words(text)
        if (w.isEmpty()) return CheckResult(0.0, "kosong")
        val low = w.map { norm(it) }
        val hitOpener = weakOpener(low)
        val penalty = if (hitOpener != null) 30.0 else 0.0
        // Aslinya juga menguji nama diri (PROPER_RE.match pada token), tetapi lookbehind (?<!^) membuatnya tak pernah cocok.
        val payload = low.indices.firstOrNull { i ->
            val t = low[i]
            t in STAKES || t in SPOKEN_NUMBERS || t in MONEY_WORDS || NUMBER_RE.matchAt(w[i], 0) != null
        }
        val (base, where) = when {
            payload == null -> 30.0 to "tidak ada kata inti di seluruh baris"
            payload <= 3 -> 100.0 to "kata inti di kata ke-${payload + 1}"
            payload <= 6 -> 70.0 to "kata inti di kata ke-${payload + 1}, bisa dimajukan"
            else -> 40.0 to "kata inti di kata ke-${payload + 1}, terlalu terlambat"
        }
        return CheckResult(clamp(base - penalty), where + if (hitOpener != null) "; pembuka lemah \"$hitOpener\"" else "")
    }

    private fun checkAddress(text: String): CheckResult {
        val low = text.lowercase()
        val w = words(text).map { norm(it) }
        if (YOU_RE.containsMatchIn(low)) return CheckResult(100.0, "berbicara ke penonton")
        if (w.isNotEmpty() && w[0] in IMPERATIVES) return CheckResult(90.0, "pembuka perintah (\"${w[0]}\")")
        if (ME_RE.containsMatchIn(low)) return CheckResult(70.0, "sudut pandang pertama, penonton tidak disebut")
        return CheckResult(35.0, "sudut pandang ketiga, tidak ada orang di ruangan")
    }

    fun run(text: String): HookResult {
        val results = linkedMapOf(
            "PANJANG" to checkLength(text),
            "KONKRET" to checkSpecificity(text),
            "TARUHAN" to checkStakes(text),
            "DEPAN" to checkFrontload(text),
            "SAPAAN" to checkAddress(text),
        )
        val flags = DEALBREAKERS.filter { it.regex.containsMatchIn(text) }.map { it.message }.distinct()
        val scores = CHECKS.map { results.getValue(it).score }
        val overall = clamp(scores.average() * 0.6 + scores.min() * 0.4 - flags.size * 15)
        val verdict = when {
            overall >= 70 && scores.min() >= 55 && flags.isEmpty() -> "KUAT"
            overall >= 50 -> "CUKUP"
            else -> "LEMAH"
        }
        return HookResult(text.trim(), results, overall, verdict, flags, TextLang.isIndonesian(text))
    }

    /** Papan skor beberapa hook, terbaik di atas. */
    fun rank(hooks: List<String>): List<HookResult> = hooks.map { run(it) }.sortedByDescending { it.overall }

    fun report(ranked: List<HookResult>): String = buildString {
        append("PENILAIAN HOOK LOKAL (heuristik di perangkat, bukan prediksi views)\n")
        ranked.forEachIndexed { i, r ->
            val mark = if (i == 0) "->" else "  "
            append(mark).append(' ').append(String.format(Locale.US, "%5.1f", r.overall)).append(' ')
                .append(r.verdict.padEnd(6)).append(' ').append(r.hook.take(70)).append('\n')
            append("      terlemah: ").append(r.weakest).append(" (").append(r.checks.getValue(r.weakest).score.roundToInt())
                .append("): ").append(r.checks.getValue(r.weakest).detail).append('\n')
            r.flags.forEach { append("      pelanggaran: ").append(it).append('\n') }
        }
        if (ranked.isNotEmpty() && ranked.first().overall < 50) append("Hook teratas di bawah 50: tak satu pun dari ini hook-nya.\n")
    }
}
