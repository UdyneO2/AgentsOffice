package com.udyneos.agentsoffice.engine

import org.json.JSONObject
import java.util.Locale
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/** Leksikon gabungan dari satu atau beberapa berkas JSON berskema slop.json (words, phrases, structures). */
class Lexicon(vararg jsons: String) {
    class Struct(val id: String, val regex: Regex)

    companion object {
        /** slop.json ditulis dengan sintaks Python (\\U0001F680); Java/ICU memakai \\x{1F680}. */
        fun fixRegex(r: String) = r.replace(Regex("\\\\U0*([0-9A-Fa-f]{1,8})"), "\\\\x{$1}")
    }

    val finds = ArrayList<Regex>()
    val findNames = ArrayList<String>()
    val structs = ArrayList<Struct>()

    init {
        for (json in jsons) runCatching {
            val o = JSONObject(json)
            for (key in listOf("words", "phrases")) {
                val a = o.optJSONArray(key) ?: continue
                for (i in 0 until a.length()) {
                    val find = a.getJSONObject(i).getString("find")
                    val body = find.trim().split(Regex("\\s+")).joinToString("\\s+") { Regex.escape(it) }
                    finds += Regex("\\b$body\\b", RegexOption.IGNORE_CASE)
                    findNames += find
                }
            }
            val s = o.optJSONArray("structures")
            if (s != null) for (i in 0 until s.length()) {
                val e = s.getJSONObject(i)
                runCatching { structs += Struct(e.getString("id"), Regex(fixRegex(e.getString("regex")), RegexOption.MULTILINE)) }
            }
        }
    }
}

class DetectResult(val checks: Map<String, CheckResult>, val overall: Double, val verdict: String, val indonesian: Boolean) {
    val weakest: String get() = Detect.CHECKS.minByOrNull { checks.getValue(it).score } ?: Detect.CHECKS.first()
}

/**
 * Port Kotlin dari detect.py (skill ig-human, MIT): lima heuristik lokal tentang seberapa "tertulis mesin" sebuah draf:
 * variasi panjang kalimat, kekonkretan, kosakata klise, sidik jari tipografi, dan suara. Skor 0-100, makin tinggi makin manusiawi.
 * Ini BUKAN GPTZero, Originality, Turnitin atau detektor mana pun, tidak memanggil API mereka, dan tidak menjanjikan hasilnya.
 * Untuk teks Indonesia, kontraksi diganti penanda informal (nggak, banget, aja, ...) dan kata ganti Indonesia dihitung.
 * Ambang untuk teks Indonesia adalah kalibrasi saya sendiri dan belum diuji pada korpus; perlakukan sebagai petunjuk kasar.
 */
object Detect {
    val CHECKS = listOf("VARIASI", "KONKRET", "KLISE", "TIPOGRAFI", "SUARA")

    private val SENT_RE = Regex("[^.!?\\n]+[.!?]*")
    private val WORD_RE = Regex("[A-Za-z']+")
    private val CONTRACTIONS = Regex("\\b\\w+'(?:s|t|re|ve|ll|d|m)\\b", RegexOption.IGNORE_CASE)
    private val INFORMAL_ID = Regex(
        "\\b(?:nggak|gak|ga|enggak|udah|nih|sih|dong|deh|kok|banget|bgt|aja|lho|loh|kan|tuh|yuk|nah|emang|gimana|gini|gitu|kayak|kalo|gue|gua|lo|lu)\\b",
        RegexOption.IGNORE_CASE,
    )
    private val PRONOUNS = Regex("\\b(i|me|my|mine|we|us|our|you|your)\\b", RegexOption.IGNORE_CASE)
    private val PRONOUNS_ID = Regex("\\b(aku|saya|gue|gua|gw|kami|kita|kamu|kau|kalian|anda|lo|lu)\\b", RegexOption.IGNORE_CASE)
    private val NUMBERS = Regex("\\b\\d[\\d,.]*%?\\b|\\$\\d|\\bRp\\s?\\d")
    private val PROPER = Regex("(?<![.!?]\\s)(?<!^)\\b[A-Z][a-z]{2,}\\b", RegexOption.MULTILINE)
    private val BULLET = Regex("(?m)^\\s*[-*•]\\s+(.+)$")

    private fun clamp(n: Double) = max(0.0, min(100.0, n))

    /** Peta nilai ke 0-100 dengan [human] -> 100 dan [machine] -> 0. */
    private fun scale(value: Double, human: Double, machine: Double): Double {
        if (human == machine) return 50.0
        return clamp((value - machine) / (human - machine) * 100)
    }

    private fun wordCount(s: String) = s.trim().split(Regex("\\s+")).count { it.isNotEmpty() }
    private fun sentences(text: String) = SENT_RE.findAll(text).map { it.value.trim() }.filter { wordCount(it) > 2 }.toList()
    private fun words(text: String) = WORD_RE.findAll(text).map { it.value }.toList()
    private fun pstdev(v: List<Int>): Double {
        val m = v.average()
        return sqrt(v.sumOf { (it - m) * (it - m) } / v.size)
    }

    private fun burstiness(text: String): CheckResult {
        val lens = sentences(text).map { wordCount(it) }
        if (lens.size < 4) return CheckResult(50.0, "terlalu pendek untuk dinilai")
        val mean = lens.average()
        val cv = if (mean != 0.0) pstdev(lens) / mean else 0.0
        return CheckResult(scale(cv, 0.70, 0.22), "variasi ${String.format(Locale.US, "%.2f", cv)} pada ${lens.size} kalimat (target 0.55+)")
    }

    private fun specificity(text: String): CheckResult {
        val w = words(text)
        if (w.size < 25) return CheckResult(50.0, "terlalu pendek untuk dinilai")
        val hits = NUMBERS.findAll(text).count() + PROPER.findAll(text).map { it.value }.toSet().size
        val density = hits * 100.0 / w.size
        return CheckResult(scale(density, 6.0, 0.5), "$hits penanda konkret, ${String.format(Locale.US, "%.1f", density)} per 100 kata (target 4+)")
    }

    private fun slop(text: String, lex: Lexicon): CheckResult {
        val w = words(text)
        if (w.isEmpty()) return CheckResult(50.0, "kosong")
        var hits = 0
        val found = ArrayList<String>()
        lex.finds.forEachIndexed { i, re ->
            val n = re.findAll(text).count()
            if (n > 0) { hits += n; found += lex.findNames[i] }
        }
        val density = hits * 100.0 / w.size
        var detail = "$hits istilah klise, ${String.format(Locale.US, "%.1f", density)} per 100 kata"
        if (found.isNotEmpty()) detail += " (" + found.sorted().take(4).joinToString(", ") + (if (found.size > 4) ", ..." else "") + ")"
        return CheckResult(scale(density, 0.0, 4.0), detail)
    }

    private fun fingerprint(text: String): CheckResult {
        var invisible = 0
        for (cp in text.codePoints().toArray()) if (Character.getType(cp) == Character.FORMAT.toInt()) invisible++
        val em = text.count { it == '—' }
        val curly = text.count { it in "‘’“”" }
        val ellip = text.count { it == '…' }
        val nbsp = text.count { it in "   " }
        val total = invisible * 4 + em * 2 + curly + ellip + nbsp
        val per1k = total * 1000.0 / max(text.length, 1)
        return CheckResult(
            scale(per1k, 0.0, 12.0),
            "$invisible tak terlihat, $em tanda pisah panjang, $curly kutip lengkung, $ellip elipsis, $nbsp spasi keras",
        )
    }

    private fun voice(text: String, lex: Lexicon, id: Boolean): CheckResult {
        val w = words(text)
        if (w.size < 25) return CheckResult(50.0, "terlalu pendek untuk dinilai")
        val per100 = 100.0 / w.size
        val informal = (if (id) INFORMAL_ID.findAll(text).count() else CONTRACTIONS.findAll(text).count()) * per100
        val person = (if (id) PRONOUNS_ID.findAll(text).count() else PRONOUNS.findAll(text).count()) * per100
        var tells = 0
        val names = ArrayList<String>()
        for (s in lex.structs) {
            val n = s.regex.findAll(text).count()
            if (n > 0) { tells += n; names += s.id }
        }
        val bullets = BULLET.findAll(text).map { wordCount(it.groupValues[1]) }.toList()
        val uniform = bullets.size >= 3 && pstdev(bullets) < 1.6
        var score = scale(informal, if (id) 4.0 else 3.0, 0.0) * 0.35 +
            scale(person, 8.0, 1.0) * 0.35 +
            clamp(100 - tells * 22.0) * 0.30
        if (uniform) { score -= 12; names += "bullet-seragam" }
        var detail = "${String.format(Locale.US, "%.1f", informal)} ${if (id) "penanda informal" else "kontraksi"}, " +
            "${String.format(Locale.US, "%.1f", person)} kata ganti orang per 100 kata, $tells pola struktural"
        if (names.isNotEmpty()) detail += " [" + names.take(4).joinToString(", ") + "]"
        return CheckResult(clamp(score), detail)
    }

    fun run(text: String, lex: Lexicon): DetectResult {
        val id = TextLang.isIndonesian(text)
        val r = linkedMapOf(
            "VARIASI" to burstiness(text),
            "KONKRET" to specificity(text),
            "KLISE" to slop(text, lex),
            "TIPOGRAFI" to fingerprint(text),
            "SUARA" to voice(text, lex, id),
        )
        val scores = CHECKS.map { r.getValue(it).score }
        val overall = scores.average() * 0.6 + scores.min() * 0.4
        val verdict = when {
            overall >= 70 && scores.min() >= 55 -> "LOLOS"
            overall >= 50 -> "TINJAU"
            else -> "TERTANDAI"
        }
        return DetectResult(r, overall, verdict, id)
    }

    fun report(text: String, lex: Lexicon): String {
        val r = run(text, lex)
        return buildString {
            append("PANEL LOKAL (lima heuristik, bukan detektor AI dan tanpa jaminan hasil di detektor mana pun)\n")
            for (c in CHECKS) {
                val s = r.checks.getValue(c)
                append("  ").append(c.padEnd(10)).append(String.format(Locale.US, "%5.1f", s.score)).append("  ").append(s.detail).append('\n')
            }
            append("  SKOR MANUSIAWI ").append(String.format(Locale.US, "%.1f", r.overall)).append("  ").append(r.verdict)
            if (r.verdict != "LOLOS") append("\n  Sinyal terlemah: ").append(r.weakest).append(". Perbaiki itu dulu.")
            append('\n')
        }
    }
}
