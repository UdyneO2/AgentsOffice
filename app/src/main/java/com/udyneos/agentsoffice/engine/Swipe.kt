package com.udyneos.agentsoffice.engine

import org.json.JSONObject
import java.util.Locale

class SwipeRow(
    val account: String,
    val views: Long,
    val baseline: Long,
    val outlier: Double?,
    val formulaId: Int?,
    val formula: String,
    val hook: String,
    val words: Int,
    val hookScore: Double,
)

class SwipeReport(
    val baseline: String,
    val rows: List<SwipeRow>,
    val accounts: Int,
    val topFormulas: List<Pair<String, Int>>,
    val topHookScore: Double?,
    val bottomHookScore: Double?,
    val topWords: Double?,
    val bottomWords: Double?,
    val unclassified: Int,
    /** Baris TSV yang dilewati beserta alasannya. */
    val skipped: List<String>,
) {
    /** Ringkasan teks untuk disuntikkan ke prompt agen dan ditampilkan di draft. */
    fun render(limit: Int = 12): String = buildString {
        append("DATA TEMPELAN, DIRANGKING LOKAL  ·  ${rows.size} reel  ·  $accounts akun  ·  baseline: $baseline\n")
        append("Multiple = views dibagi baseline akun itu sendiri. Di atas 3x layak ditiru; di bawah 1.5x hari biasa.\n")
        rows.take(limit).forEach { r ->
            val mult = r.outlier?.let { String.format(Locale.US, "%.1fx", it) } ?: "?"
            val fid = r.formulaId?.let { "#$it " } ?: ""
            append("  ").append(mult.padStart(7)).append("  hook ").append(String.format(Locale.US, "%3.0f", r.hookScore))
                .append("  ").append(fid).append(r.formula).append("  ").append(r.account).append("  ")
                .append(String.format(Locale.US, "%,d", r.views)).append(" views\n")
            append("           \"").append(r.hook.take(110)).append("\"\n")
        }
        if (rows.size > limit) append("  ... dan ${rows.size - limit} baris lain\n")
        if (topFormulas.isNotEmpty()) append("Formula di sepertiga teratas: ").append(topFormulas.take(4).joinToString(", ") { "${it.first} x${it.second}" }).append('\n')
        if (topHookScore != null && bottomHookScore != null) {
            append("Median skor hook lokal: teratas ${topHookScore.toInt()} vs terbawah ${bottomHookScore.toInt()}\n")
        }
        append("Panjang hook median: teratas $topWords kata vs terbawah $bottomWords kata\n")
        append("Tak terklasifikasi: $unclassified dari ${rows.size}. Pola Indonesia baru ada untuk formula 1 sampai 5; sisanya hanya dikenali dalam bahasa Inggris, jadi baca yang tak terklasifikasi secara manual.\n")
        append("Ini bukti, bukan kepastian: 12 reel belum menunjukkan apa pun, 40 reel dari enam akun mulai menunjukkan sesuatu.\n")
        if (skipped.isNotEmpty()) append("Baris dilewati: ").append(skipped.size).append(" (").append(skipped.first()).append(")\n")
    }
}

/**
 * Port Kotlin dari swipe.py (skill ig-viral, MIT): peringkat reel yang kamu kumpulkan berdasarkan seberapa jauh ia
 * melampaui baseline akunnya sendiri, bukan views mentah. Akun 2 juta follower dengan 400 ribu views itu hari sepi;
 * akun 4 ribu follower dengan 400 ribu views menemukan sesuatu.
 * Masukan TSV: account, followers, median, views, hook. Hanya views dan hook yang wajib. median baseline lebih baik daripada followers.
 * Tidak mengambil data dari Instagram. Kamu yang menempelnya.
 */
object Swipe {
    private class Formula(val id: Int, val name: String, val regex: Regex)

    private var formulas: List<Formula>? = null
    private val WORD_RE = Regex("[A-Za-z0-9$%'’-]+")

    fun loadFormulas(json: String) {
        formulas = runCatching {
            val o = JSONObject(json)
            val arr = o.getJSONArray("hooks")
            val byId = HashMap<Int, Formula>()
            for (i in 0 until arr.length()) {
                val h = arr.getJSONObject(i)
                runCatching { byId[h.getInt("id")] = Formula(h.getInt("id"), h.getString("name"), Regex(h.getString("match"), RegexOption.IGNORE_CASE)) }
            }
            val order = o.optJSONArray("classify_order")
            val ids = if (order != null) List(order.length()) { order.getInt(it) } else byId.keys.sorted()
            ids.mapNotNull { byId[it] }
        }.getOrNull()
    }

    private fun classify(hook: String): Pair<Int?, String> {
        val f = formulas ?: return null to "tak terklasifikasi"
        for (x in f) if (x.regex.containsMatchIn(hook)) return x.id to x.name
        return null to "tak terklasifikasi"
    }

    private fun digits(s: String): Long? = s.filter { it.isDigit() }.toLongOrNull()

    private class Raw(val account: String, val followers: Long?, val median: Long?, val views: Long, val hook: String)

    /** Kolom dikenali dari baris header; tanpa header, urutannya: akun, followers, views, hook. */
    private fun parse(raw: String, skipped: MutableList<String>): List<Raw> {
        val lines = raw.lines().filter { it.isNotBlank() && !it.trimStart().startsWith("#") }
        if (lines.isEmpty()) return emptyList()
        val head = lines[0].split("\t").map { it.trim().lowercase() }
        val hasHeader = "views" in head && "hook" in head
        val cols = if (hasHeader) head else listOf("account", "followers", "views", "hook")
        val body = if (hasHeader) lines.drop(1) else lines
        val out = ArrayList<Raw>()
        body.forEachIndexed { i, line ->
            val cells = line.split("\t").map { it.trim() }
            fun cell(name: String) = cols.indexOf(name).let { if (it in cells.indices) cells[it] else "" }
            val views = digits(cell("views"))
            val hook = cell("hook")
            if (views == null || views == 0L || hook.isBlank()) {
                skipped += "baris ${i + 1} tanpa views atau hook"
                return@forEachIndexed
            }
            out += Raw(cell("account"), digits(cell("followers")), digits(cell("median")), views, hook)
        }
        return out
    }

    private fun median(v: List<Double>): Double? {
        if (v.isEmpty()) return null
        val s = v.sorted()
        return if (s.size % 2 == 1) s[s.size / 2] else (s[s.size / 2 - 1] + s[s.size / 2]) / 2
    }

    /** Mengembalikan null bila tidak ada baris yang bisa dipakai. */
    fun analyse(tsv: String): SwipeReport? {
        val skipped = ArrayList<String>()
        val raws = parse(tsv, skipped)
        if (raws.isEmpty()) return null
        val usedMedian = raws.any { it.median != null }
        val rows = raws.map { r ->
            val base = r.median ?: r.followers ?: 0L
            val (fid, fname) = classify(r.hook)
            SwipeRow(
                r.account, r.views, base,
                if (base > 0) Math.round(r.views.toDouble() / base * 100) / 100.0 else null,
                fid, fname, r.hook, WORD_RE.findAll(r.hook).count(), HookScore.run(r.hook).overall,
            )
        }.sortedByDescending { it.outlier ?: 0.0 }
        val third = maxOf(1, rows.size / 3)
        val top = rows.take(third)
        val bottom = rows.takeLast(third)
        val counts = LinkedHashMap<String, Int>()
        top.forEach { counts[it.formula] = (counts[it.formula] ?: 0) + 1 }
        return SwipeReport(
            baseline = if (usedMedian) "median akun" else "jumlah follower",
            rows = rows,
            accounts = rows.map { it.account }.toSet().size,
            topFormulas = counts.entries.sortedByDescending { it.value }.map { it.key to it.value },
            topHookScore = median(top.map { it.hookScore }),
            bottomHookScore = median(bottom.map { it.hookScore }),
            topWords = median(top.map { it.words.toDouble() }),
            bottomWords = median(bottom.map { it.words.toDouble() }),
            unclassified = rows.count { it.formulaId == null },
            skipped = skipped,
        )
    }
}
