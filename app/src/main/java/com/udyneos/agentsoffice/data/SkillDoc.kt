package com.udyneos.agentsoffice.data

import org.json.JSONObject
import java.util.UUID

/** Satu skill dari pustaka: isi file skill.md yang diimpor pengguna. Tiap agen memilih skill mana yang aktif. */
data class SkillDoc(val id: String, val name: String, val description: String, val content: String) {
    fun toJson(): JSONObject = JSONObject().put("id", id).put("name", name).put("description", description).put("content", content)

    companion object {
        fun fromJson(o: JSONObject) = SkillDoc(o.getString("id"), o.optString("name"), o.optString("description"), o.optString("content"))
    }
}

/** Membaca skill.md bergaya SKILL.md: frontmatter YAML opsional (name, description) lalu isi Markdown. */
object SkillParser {
    fun parse(text: String, fallbackName: String): SkillDoc {
        var name = ""
        var description = ""
        var body = text.trim()
        if (body.startsWith("---")) {
            val end = body.indexOf("\n---", 3)
            if (end > 0) {
                body.substring(3, end).lines().forEach { line ->
                    val i = line.indexOf(':')
                    if (i > 0) {
                        val key = line.substring(0, i).trim().lowercase()
                        val v = line.substring(i + 1).trim().trim('"', '\'')
                        if (key == "name") name = v
                        if (key == "description") description = v
                    }
                }
                body = body.substring(end + 4).trim()
            }
        }
        if (name.isBlank()) name = body.lineSequence().firstOrNull { it.startsWith("#") }?.trimStart('#', ' ').orEmpty()
        if (name.isBlank()) name = fallbackName
        return SkillDoc(UUID.randomUUID().toString().take(8), name.take(60), description.take(200), body)
    }
}
