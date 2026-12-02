package com.udyneos.agentsoffice

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.udyneos.agentsoffice.data.AgentConfig
import com.udyneos.agentsoffice.data.Defaults
import com.udyneos.agentsoffice.data.Draft
import com.udyneos.agentsoffice.data.OfficeRules
import com.udyneos.agentsoffice.data.DataItem
import com.udyneos.agentsoffice.data.Prefs
import com.udyneos.agentsoffice.data.Rank
import com.udyneos.agentsoffice.data.SecureData
import com.udyneos.agentsoffice.data.SkillDoc
import com.udyneos.agentsoffice.data.SkillParser
import com.udyneos.agentsoffice.data.Store
import com.udyneos.agentsoffice.engine.AgentEngine
import com.udyneos.agentsoffice.engine.Knowledge
import com.udyneos.agentsoffice.google.GoogleAuth
import com.udyneos.agentsoffice.google.GoogleDocs
import com.udyneos.agentsoffice.google.GoogleResult
import com.udyneos.agentsoffice.llm.LlmClient
import com.udyneos.agentsoffice.llm.ModelInfo
import java.util.UUID
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

class AppViewModel(app: Application) : AndroidViewModel(app) {
    val prefs = Prefs(app)
    private val store = Store(app)
    private val secure = SecureData(app)
    val engine = AgentEngine(prefs, store, viewModelScope, Knowledge.load(app))

    private val _agents = MutableStateFlow(store.loadAgents())
    val agents: StateFlow<List<AgentConfig>> = _agents

    /** Diisi MainActivity saat dibuat, dibersihkan saat dihancurkan. */
    var googleAuth: GoogleAuth? = null

    private val _google = MutableStateFlow<GoogleResult?>(null)
    val google: StateFlow<GoogleResult?> = _google

    private val _skills = MutableStateFlow(store.loadSkills())
    val skills: StateFlow<List<SkillDoc>> = _skills

    private val _data = MutableStateFlow(secure.load())
    val data: StateFlow<List<DataItem>> = _data

    private val _models = MutableStateFlow(
        listOf("gemini", "9router", "openrouter").associateWith { store.loadModels(it) }
    )
    val models: StateFlow<Map<String, List<ModelInfo>>> = _models

    /** Pesan status pengambilan daftar model, per provider. */
    private val _modelStatus = MutableStateFlow<Map<String, String>>(emptyMap())
    val modelStatus: StateFlow<Map<String, String>> = _modelStatus

    init {
        engine.agentsProvider = { _agents.value }
        engine.skillsProvider = { _skills.value }
        // /google-workspace menyimpan hasilnya otomatis ke Google Docs.
        engine.onDraftReady = { d -> if (d.skill == "/google-workspace") exportToDocs(d) }
    }

    fun saveAgent(agent: AgentConfig) {
        _agents.value = _agents.value.map { if (it.id == agent.id) agent else it }
        store.saveAgents(_agents.value)
    }

    /** Batas jumlah agen: 16 (maks 6 per ruangan, 8 ruangan, 2 lantai). */
    val maxAgents = OfficeRules.MAX_AGENTS

    /** Pesan error bila [room] untuk agen [agentId] melanggar batas ruangan; null bila boleh. */
    fun roomError(agentId: String, room: String): String? = OfficeRules.roomError(_agents.value, agentId, room)

    /** Tambah agen baru. Mengembalikan null bila batas agen atau ruangan tercapai. */
    fun addAgent(): AgentConfig? {
        val list = _agents.value
        if (list.size >= maxAgents) return null
        val room = OfficeRules.pickRoom(list) ?: return null
        val n = list.size + 1
        val colors = longArrayOf(0xFF2196F3, 0xFF9C27B0, 0xFFFF9800, 0xFF4CAF50, 0xFFE91E63, 0xFF00BCD4, 0xFFFF5722, 0xFF795548)
        val agent = AgentConfig(
            id = "agen-" + UUID.randomUUID().toString().take(8),
            name = "Agen $n", role = "Tugas baru", room = room, emoji = "🙂",
            prompt = "Kamu adalah agen yang membantu pengguna. Kerjakan tugasmu dengan jelas dan langsung ke hasil.",
            color = colors[(n - 1) % colors.size],
            look = (n - 1) % 8,
            rank = Rank.STAFF,
        )
        _agents.value = list + agent
        store.saveAgents(_agents.value)
        return agent
    }

    fun deleteAgent(id: String) {
        _agents.value = _agents.value.filter { it.id != id }.map { a -> if (id in a.links) a.copy(links = a.links - id) else a }
        store.saveAgents(_agents.value)
    }

    /** Terapkan template "Tim Instagram" menggantikan semua agen. */
    fun applyInstagramTemplate() {
        _agents.value = Defaults.agents()
        store.saveAgents(_agents.value)
    }

    fun importSkill(fileName: String, text: String): SkillDoc {
        val doc = SkillParser.parse(text, fileName.substringBeforeLast('.').ifBlank { "Skill" })
        _skills.value = _skills.value + doc
        store.saveSkills(_skills.value)
        return doc
    }

    fun deleteSkill(id: String) {
        _skills.value = _skills.value.filter { it.id != id }
        store.saveSkills(_skills.value)
        // Lepas dari agen yang memakainya.
        _agents.value = _agents.value.map { if (id in it.skills) it.copy(skills = it.skills - id) else it }
        store.saveAgents(_agents.value)
    }

    fun saveDataItem(item: DataItem) {
        val list = _data.value
        _data.value = if (list.any { it.id == item.id }) list.map { if (it.id == item.id) item else it } else list + item
        secure.save(_data.value)
    }

    fun deleteDataItem(id: String) {
        _data.value = _data.value.filter { it.id != id }
        secure.save(_data.value)
    }

    fun fetchModels(provider: String) {
        _modelStatus.value = _modelStatus.value + (provider to "Mengambil daftar model…")
        viewModelScope.launch {
            runCatching { LlmClient.listModels(prefs, provider) }
                .onSuccess {
                    store.saveModels(provider, it)
                    _models.value = _models.value + (provider to it)
                    _modelStatus.value = _modelStatus.value + (provider to "${it.size} model")
                }
                .onFailure { _modelStatus.value = _modelStatus.value + (provider to "Gagal: ${it.message}") }
        }
    }

    fun resetAgent(id: String) {
        val def = Defaults.agents().firstOrNull { it.id == id } ?: return
        saveAgent(def)
    }

    fun dismissGoogle() { _google.value = null }

    /** Tes koneksi: hanya meminta otorisasi Drive. */
    fun testGoogle() {
        withToken { _google.value = GoogleResult("Google terhubung. Siap menyimpan ke Docs.") }
    }

    fun exportToDocs(draft: Draft) {
        withToken { token ->
            _google.value = GoogleResult("Mengunggah ke Google Docs…", busy = true)
            viewModelScope.launch {
                runCatching { GoogleDocs.createDoc(token, draft.title, draft.content) }
                    .onSuccess { _google.value = GoogleResult("Tersimpan di Google Docs: ${draft.title.take(40)}", it) }
                    .onFailure { _google.value = GoogleResult("Gagal menyimpan: ${it.message}") }
            }
        }
    }

    private fun withToken(block: (String) -> Unit) {
        val auth = googleAuth
        if (auth == null) {
            _google.value = GoogleResult("Google belum siap. Coba lagi.")
            return
        }
        _google.value = GoogleResult("Menghubungkan ke Google…", busy = true)
        auth.authorize(onToken = block, onError = { _google.value = GoogleResult("Google gagal: $it") })
    }
}
