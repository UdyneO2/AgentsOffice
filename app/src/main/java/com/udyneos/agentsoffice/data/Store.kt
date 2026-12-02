package com.udyneos.agentsoffice.data

import android.content.Context
import org.json.JSONArray
import java.io.File

/** Penyimpanan JSON sederhana di filesDir. */
class Store(ctx: Context) {
    private val agentsFile = File(ctx.filesDir, "agents_v2.json")
    private val skillsFile = File(ctx.filesDir, "skills.json")
    private val dir = ctx.filesDir
    private val draftsFile = File(ctx.filesDir, "drafts.json")

    fun loadAgents(): List<AgentConfig> = runCatching {
        if (!agentsFile.exists()) return Defaults.agents()
        val arr = JSONArray(agentsFile.readText())
        List(arr.length()) { AgentConfig.fromJson(arr.getJSONObject(it)) }.ifEmpty { Defaults.agents() }
    }.getOrElse { Defaults.agents() }

    fun saveAgents(list: List<AgentConfig>) {
        val arr = JSONArray()
        list.forEach { arr.put(it.toJson()) }
        agentsFile.writeText(arr.toString())
    }

    fun loadDrafts(): List<Draft> = runCatching {
        if (!draftsFile.exists()) return emptyList()
        val arr = JSONArray(draftsFile.readText())
        List(arr.length()) { Draft.fromJson(arr.getJSONObject(it)) }
    }.getOrElse { emptyList() }

    fun saveDrafts(list: List<Draft>) {
        val arr = JSONArray()
        list.forEach { arr.put(it.toJson()) }
        draftsFile.writeText(arr.toString())
    }

    fun loadSkills(): List<SkillDoc> = runCatching {
        if (!skillsFile.exists()) return emptyList()
        val arr = JSONArray(skillsFile.readText())
        List(arr.length()) { SkillDoc.fromJson(arr.getJSONObject(it)) }
    }.getOrElse { emptyList() }

    fun saveSkills(list: List<SkillDoc>) {
        val arr = JSONArray()
        list.forEach { arr.put(it.toJson()) }
        skillsFile.writeText(arr.toString())
    }

    /** Daftar model hasil fetch per provider, disimpan agar tersedia tanpa jaringan. */
    fun loadModels(provider: String): List<com.udyneos.agentsoffice.llm.ModelInfo> = runCatching {
        val f = File(dir, "models_$provider.json")
        if (!f.exists()) return emptyList()
        val arr = JSONArray(f.readText())
        List(arr.length()) {
            val o = arr.getJSONObject(it)
            com.udyneos.agentsoffice.llm.ModelInfo(
                o.getString("id"), o.optString("name"),
                o.optJSONArray("in")?.let { a -> List(a.length()) { i -> a.optString(i) } } ?: emptyList(),
                o.optJSONArray("out")?.let { a -> List(a.length()) { i -> a.optString(i) } } ?: emptyList(),
            )
        }
    }.getOrElse { emptyList() }

    fun saveModels(provider: String, list: List<com.udyneos.agentsoffice.llm.ModelInfo>) {
        val arr = JSONArray()
        list.forEach {
            arr.put(
                org.json.JSONObject().put("id", it.id).put("name", it.name)
                    .put("in", JSONArray(it.inputs)).put("out", JSONArray(it.outputs))
            )
        }
        File(dir, "models_$provider.json").writeText(arr.toString())
    }
}
