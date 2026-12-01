package com.udyneos.agentsoffice.data

import android.content.Context
import org.json.JSONArray
import java.io.File

/** Penyimpanan JSON sederhana di filesDir. */
class Store(ctx: Context) {
    private val agentsFile = File(ctx.filesDir, "agents_v2.json")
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
}
