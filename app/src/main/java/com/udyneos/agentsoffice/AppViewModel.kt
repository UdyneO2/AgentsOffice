package com.udyneos.agentsoffice

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.udyneos.agentsoffice.data.AgentConfig
import com.udyneos.agentsoffice.data.Defaults
import com.udyneos.agentsoffice.data.Draft
import com.udyneos.agentsoffice.data.Prefs
import com.udyneos.agentsoffice.data.Store
import com.udyneos.agentsoffice.engine.AgentEngine
import com.udyneos.agentsoffice.engine.Knowledge
import com.udyneos.agentsoffice.google.GoogleAuth
import com.udyneos.agentsoffice.google.GoogleDocs
import com.udyneos.agentsoffice.google.GoogleResult
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

class AppViewModel(app: Application) : AndroidViewModel(app) {
    val prefs = Prefs(app)
    private val store = Store(app)
    val engine = AgentEngine(prefs, store, viewModelScope, Knowledge.load(app))

    private val _agents = MutableStateFlow(store.loadAgents())
    val agents: StateFlow<List<AgentConfig>> = _agents

    /** Diisi MainActivity saat dibuat, dibersihkan saat dihancurkan. */
    var googleAuth: GoogleAuth? = null

    private val _google = MutableStateFlow<GoogleResult?>(null)
    val google: StateFlow<GoogleResult?> = _google

    init {
        engine.agentsProvider = { _agents.value }
        // /google-workspace menyimpan hasilnya otomatis ke Google Docs.
        engine.onDraftReady = { d -> if (d.skill == "/google-workspace") exportToDocs(d) }
    }

    fun saveAgent(agent: AgentConfig) {
        _agents.value = _agents.value.map { if (it.id == agent.id) agent else it }
        store.saveAgents(_agents.value)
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
