package com.udyneos.agentsoffice.engine

import org.json.JSONObject

class HumanResult(val text: String, val fixed: Int, val flags: List<String>)

/**
 * Port Kotlin dari humanize.py (skill ig-human, MIT): membuang karakter tak terlihat, merapikan tipografi
 * (tanda pisah panjang, kutip lengkung), mengganti kosakata klise berbahasa Inggris dan Indonesia (assets/slop_id.json), dan menandai pola struktural.
 * Daftar kata ada di assets/slop.json. Ini heuristik lokal, bukan detektor AI, dan tidak menjanjikan apa pun soal deteksi.
 */
class LocalHumanizer(vararg jsons: String) {
    private class Inv(val from: Int, val to: Int, val space: Boolean)
    private class Rep(val regex: Regex, val repl: String)
    private class Struct(val regex: Regex, val name: String, val fix: String)

    private val inv = ArrayList<Inv>()
    private val typo = ArrayList<Pair<String, String>>()
    private val reps = ArrayList<Rep>()
    private val structs = ArrayList<Struct>()

    init {
        val entries = ArrayList<Pair<String, String>>()
        for (json in jsons) runCatching {
            val o = JSONObject(json)
            o.optJSONArray("invisible")?.let { a ->
                for (i in 0 until a.length()) {
                    val e = a.getJSONObject(i)
                    val parts = e.getString("cp").split("-")
                    val from = parts[0].removePrefix("U+").toInt(16)
                    val to = parts.getOrNull(1)?.removePrefix("U+")?.toInt(16) ?: from
                    inv += Inv(from, to, e.optString("action") == "space")
                }
            }
            o.optJSONArray("typographic")?.let { a ->
                for (i in 0 until a.length()) {
                    val e = a.getJSONObject(i)
                    typo += e.getString("from") to e.getString("to")
                }
            }
            for (key in listOf("phrases", "words")) {
                o.optJSONArray(key)?.let { a ->
                    for (i in 0 until a.length()) {
                        val e = a.getJSONObject(i)
                        entries += e.getString("find") to e.optString("replace")
                    }
                }
            }
            o.optJSONArray("structures")?.let { a ->
                for (i in 0 until a.length()) {
                    val e = a.getJSONObject(i)
                    runCatching {
                        structs += Struct(Regex(Lexicon.fixRegex(e.getString("regex")), RegexOption.MULTILINE), e.getString("name"), e.getString("fix"))
                    }
                }
            }
        }
        entries.sortedByDescending { it.first.length }.forEach { (find, repl) ->
            val body = find.trim().split(Regex("\\s+")).joinToString("\\s+") { Regex.escape(it) }
            reps += Rep(Regex("\\b$body\\b", RegexOption.IGNORE_CASE), repl)
        }
    }

    fun clean(text: String): HumanResult {
        var fixed = 0
        var t = stripInvisible(text) { fixed += it }

        // Tipografi.
        for ((ch, to) in typo) {
            if (!t.contains(ch)) continue
            fixed += t.split(ch).size - 1
            t = when (ch) {
                EM -> t.replace(Regex("\\s*$EM\\s*"), ", ")
                EN -> t.replace(Regex("\\s*$EN\\s*(?=\\d)"), "-")
                    .replace(Regex("\\s+$EN\\s+"), ", ")
                    .replace(EN, "-")
                else -> t.replace(ch, to)
            }
        }
        t = t.replace(Regex(",\\s*([,.;:!?])"), "$1").replace(Regex(",\\s*\\n"), "\n")

        // Kosakata klise.
        for (r in reps) {
            val src = t
            t = r.regex.replace(src) { m ->
                fixed++
                val mid = m.range.first > 0 && src.substring(0, m.range.first).trimEnd().lastOrNull()?.let { it !in ".!?\n:" } == true
                val title = m.value.length > 1 && m.value.first().isUpperCase() && m.value != m.value.uppercase()
                // Frasa pembuka yang dihapus ("Perlu dicatat bahwa kita ...") meninggalkan huruf kecil di awal kalimat.
                if (r.repl.isEmpty() && m.value.first().isUpperCase()) "\u0001"
                else if (mid && title) r.repl else matchCase(m.value, r.repl)
            }
        }
        t = Regex("\u0001\\s*(\\p{L})").replace(t) { it.groupValues[1].uppercase() }.replace("\u0001", "")

        // Rapikan sisa penghapusan.
        t = t.replace(Regex("[ \\t]{2,}"), " ")
            .replace(Regex("(?m)^[ \\t]*(?:[,.;:]+[ \\t]*)+"), "")
            .replace(Regex("(?m)^[ \\t](?=\\S)"), "")
            .replace(Regex("\\s+([,.;:!?])"), "$1")
            .replace(Regex(",\\s*([,.;:!?])"), "$1")
            .replace("...", "\u0000ELL\u0000")
            .replace(Regex("\\.\\s*\\.+"), ".")
            .replace(Regex("([!?])\\s*\\."), "$1")
            .replace("\u0000ELL\u0000", "...")
            .replace(Regex("(?m)^[ \\t]+$"), "")
            .replace(Regex("\\n{3,}"), "\n\n")
        t = Regex(",\\s*(also|so|still|basically|in the end)\\s*,\\s*").replace(t) { m ->
            ". " + m.groupValues[1].replaceFirstChar { it.uppercase() } + ", "
        }

        val flags = structs.mapNotNull { s ->
            val n = s.regex.findAll(t).count()
            if (n > 0) "${s.name} x$n: ${s.fix}" else null
        }
        return HumanResult(t.trim(), fixed, flags)
    }

    private inline fun stripInvisible(text: String, count: (Int) -> Unit): String {
        val sb = StringBuilder(text.length)
        var i = 0
        var prev = -1
        while (i < text.length) {
            val cp = text.codePointAt(i)
            val n = Character.charCount(cp)
            val rule = inv.firstOrNull { cp in it.from..it.to }
            val isFormat = Character.getType(cp) == Character.FORMAT.toInt()
            if (rule != null || isFormat) {
                // ZWJ di antara simbol emoji sengaja dipertahankan agar emoji gabungan tidak pecah.
                val keepZwj = cp == 0x200D && prev >= 0 && Character.getType(prev) == Character.OTHER_SYMBOL.toInt()
                if (!keepZwj) {
                    if (rule?.space == true) sb.append(' ')
                    count(1)
                    prev = cp
                    i += n
                    continue
                }
            }
            sb.appendCodePoint(cp)
            prev = cp
            i += n
        }
        return sb.toString()
    }

    private fun matchCase(src: String, repl: String): String = when {
        repl.isEmpty() -> repl
        src.length > 1 && src.any { it.isLetter() } && src == src.uppercase() -> repl.uppercase()
        src.first().isUpperCase() -> repl.replaceFirstChar { it.uppercase() }
        else -> repl
    }

    private companion object {
        const val EM = "—"
        const val EN = "–"
    }
}

/** Lint caption lokal: pratinjau 125 karakter, jumlah hashtag, tautan, panjang, dan jumlah ajakan. */
object CaptionLint {
    fun report(caption: String): String {
        val c = caption.trim()
        val out = ArrayList<String>()
        out += "Pratinjau 125 karakter pertama: \"" + c.take(125) + (if (c.length > 125) "..." else "") + "\""
        val tags = Regex("#\\w+").findAll(c).count()
        out += if (tags > 5) "GAGAL: $tags hashtag (maksimal 5 sejak Des 2025)" else "OK: $tags hashtag"
        if (Regex("https?://|www\\.", RegexOption.IGNORE_CASE).containsMatchIn(c)) {
            out += "GAGAL: ada tautan. Caption tidak bisa diklik; pindahkan ke bio atau DM"
        }
        if (c.length > 2200) out += "GAGAL: ${c.length} karakter (maksimal 2.200)"
        val first = c.firstOrNull()
        if (first == '#' || (first != null && !first.isLetterOrDigit() && first != '"' && first != '\'')) {
            out += "PERINGATAN: baris pertama diawali simbol, hashtag, atau emoji"
        }
        val asks = Regex("\\b(komentar|comment|simpan|save|dm|follow|ikuti)\\b", RegexOption.IGNORE_CASE)
            .findAll(c).map { it.value.lowercase() }.toSet()
        if (asks.size > 1) out += "PERINGATAN: lebih dari satu ajakan (${asks.joinToString()}); pilih satu"
        return out.joinToString("\n")
    }
}
