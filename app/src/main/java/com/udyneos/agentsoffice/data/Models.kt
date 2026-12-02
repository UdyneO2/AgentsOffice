package com.udyneos.agentsoffice.data

import org.json.JSONObject

enum class AgentState(val label: String, val emoji: String) {
    IDLE("Santai", "🙂"),
    WALKING("Berjalan", "🚶"),
    READING("Membaca", "📖"),
    THINKING("Berpikir", "🤔"),
    WRITING("Menulis", "✍️"),
    WAITING("Menunggu jawaban", "💬"),
    DONE("Selesai", "✅"),
    ERROR("Error", "⚠️");

    val busy: Boolean get() = this == WALKING || this == READING || this == THINKING || this == WRITING
}

/** Peran dalam tim. Tugas utama ada di leader; co leader dan staf melanjutkan perintah leader lewat handler masing-masing. */
enum class Rank(val label: String, val emoji: String) {
    LEADER("Leader", "👑"),
    CO_LEADER("Co Leader", "⭐"),
    STAFF("Staf", "🧑‍💼");

    companion object {
        fun parse(name: String?): Rank? = entries.firstOrNull { it.name == name }
    }
}

data class AgentConfig(
    val id: String,
    val name: String,
    val role: String,
    val room: String,
    val emoji: String,
    val prompt: String,
    val color: Long,
    val provider: String? = null,
    val model: String? = null,
    val enabled: Boolean = true,
    /** Indeks tampilan karakter 0..7 (lihat office/Looks.kt). */
    val look: Int = 0,
    val rank: Rank = Rank.STAFF,
    /** Id agen yang boleh menerima tugas dari agen ini (hubungan keluar). */
    val links: List<String> = emptyList(),
    /** Id skill dari pustaka skill (SkillDoc) yang aktif untuk agen ini. */
    val skills: List<String> = emptyList(),
    /** Cara agen menangani tugas yang diterima dari agen lain (handler). */
    val handler: String = "",
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id); put("name", name); put("role", role); put("room", room)
        put("emoji", emoji); put("prompt", prompt); put("color", color)
        put("provider", provider ?: JSONObject.NULL)
        put("model", model ?: JSONObject.NULL)
        put("enabled", enabled)
        put("look", look)
        put("rank", rank.name)
        put("links", org.json.JSONArray(links))
        put("skills", org.json.JSONArray(skills))
        put("handler", handler)
    }

    companion object {
        private fun strings(a: org.json.JSONArray?): List<String> =
            if (a == null) emptyList() else List(a.length()) { a.optString(it) }.filter { it.isNotBlank() }

        fun fromJson(o: JSONObject): AgentConfig {
            val id = o.getString("id")
            // Data lama (sebelum v2) belum punya peran dan hubungan: pakai template tim bila id-nya dikenal.
            val tpl = Defaults.template(id)
            return AgentConfig(
            id = id,
            name = o.getString("name"),
            role = o.optString("role"),
            room = o.optString("room"),
            emoji = o.optString("emoji", "🙂"),
            prompt = o.optString("prompt"),
            color = o.optLong("color", 0xFF6750A4),
            provider = if (o.isNull("provider")) null else o.optString("provider").ifBlank { null },
            model = if (o.isNull("model")) null else o.optString("model").ifBlank { null },
            enabled = o.optBoolean("enabled", true),
            look = o.optInt("look", 0),
            rank = Rank.parse(o.optString("rank")) ?: tpl?.first ?: Rank.STAFF,
            links = if (o.has("links")) strings(o.optJSONArray("links")) else tpl?.second ?: emptyList(),
            skills = strings(o.optJSONArray("skills")),
            handler = o.optString("handler"),
            )
        }
    }
}

data class AgentRuntime(
    val state: AgentState = AgentState.IDLE,
    val message: String = "",
    val task: String = "",
    /** Saat DONE dalam pipeline: id agen tujuan serah-terima. */
    val handoffTo: String? = null,
)

data class ProgressEvent(val time: Long, val agentId: String, val agentName: String, val text: String)

data class Draft(
    val id: String,
    val agentId: String,
    val agentName: String,
    val title: String,
    val task: String,
    val content: String,
    val skill: String?,
    val provider: String,
    val createdAt: Long,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id); put("agentId", agentId); put("agentName", agentName)
        put("title", title); put("task", task); put("content", content)
        put("skill", skill ?: JSONObject.NULL); put("provider", provider)
        put("createdAt", createdAt)
    }

    companion object {
        fun fromJson(o: JSONObject) = Draft(
            id = o.getString("id"),
            agentId = o.optString("agentId"),
            agentName = o.optString("agentName"),
            title = o.optString("title"),
            task = o.optString("task"),
            content = o.optString("content"),
            skill = if (o.isNull("skill")) null else o.optString("skill"),
            provider = o.optString("provider"),
            createdAt = o.optLong("createdAt"),
        )
    }
}
