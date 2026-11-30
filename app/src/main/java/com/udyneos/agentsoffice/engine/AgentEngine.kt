package com.udyneos.agentsoffice.engine

import com.udyneos.agentsoffice.data.AgentConfig
import com.udyneos.agentsoffice.data.AgentRuntime
import com.udyneos.agentsoffice.data.AgentState
import com.udyneos.agentsoffice.data.Draft
import com.udyneos.agentsoffice.data.Prefs
import com.udyneos.agentsoffice.data.ProgressEvent
import com.udyneos.agentsoffice.data.Store
import com.udyneos.agentsoffice.llm.LlmClient
import com.udyneos.agentsoffice.llm.Msg
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.UUID

/**
 * Menjalankan tugas agen dan memancarkan state + teks progres singkat.
 * Scene 3D membaca [runtime]; kolom input membaca [questions] untuk sesi interaktif.
 * Semua fungsi publik dipanggil dari main thread (viewModelScope).
 */
class AgentEngine(
    private val prefs: Prefs,
    private val store: Store,
    private val scope: CoroutineScope,
) {
    /** Sesi tanya-jawab interaktif (/grill-me, /grilling) per agen. */
    private class Session(val skill: Skill, val topic: String, val input: String, val msgs: MutableList<Msg>) {
        var answers = 0
    }

    private val sessions = HashMap<String, Session>()

    private val _runtime = MutableStateFlow<Map<String, AgentRuntime>>(emptyMap())
    val runtime: StateFlow<Map<String, AgentRuntime>> = _runtime

    private val _feed = MutableStateFlow<List<ProgressEvent>>(emptyList())
    val feed: StateFlow<List<ProgressEvent>> = _feed

    private val _drafts = MutableStateFlow(store.loadDrafts())
    val drafts: StateFlow<List<Draft>> = _drafts

    /** agentId -> pertanyaan terakhir, selama sesi interaktif aktif. */
    private val _questions = MutableStateFlow<Map<String, String>>(emptyMap())
    val questions: StateFlow<Map<String, String>> = _questions

    /** Dipanggil setiap draft baru tersimpan (dipakai untuk auto-export /google-workspace). */
    var onDraftReady: ((Draft) -> Unit)? = null

    fun isBusy(agentId: String) = _runtime.value[agentId]?.state?.busy == true

    fun submit(agent: AgentConfig, input: String) {
        if (isBusy(agent.id) || input.isBlank()) return
        val parsed = Skill.parse(input)
        // Perintah slash baru membatalkan sesi yang sedang berjalan.
        if (parsed.skill != null) clearSession(agent.id)
        val session = sessions[agent.id]
        set(agent, AgentState.WALKING, if (session != null) "Membaca jawabanmu…" else "Berjalan ke meja…", input)
        scope.launch {
            try {
                if (session != null) answer(agent, session, input) else start(agent, input, parsed)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                fail(agent, input, e)
            }
        }
    }

    /** Akhiri sesi interaktif lebih awal dan minta ringkasan. */
    fun endSession(agent: AgentConfig) {
        val s = sessions[agent.id] ?: return
        if (isBusy(agent.id)) return
        set(agent, AgentState.THINKING, "Menyusun ringkasan…", s.input)
        scope.launch {
            try {
                s.msgs += Msg("user", FINISH_NOW)
                turn(agent, s)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                fail(agent, s.input, e)
            }
        }
    }

    fun deleteDraft(id: String) {
        _drafts.update { list -> list.filterNot { it.id == id } }
        store.saveDrafts(_drafts.value)
    }

    // ---- alur ----

    private suspend fun start(agent: AgentConfig, input: String, parsed: Skill.Companion.Parsed) {
        val skill = parsed.skill
        val task = parsed.task
        if (task.isBlank()) throw IllegalArgumentException("Isi tugas setelah perintah, contoh: /deep-research topik")
        delay(900)

        when {
            skill != null && skill.interactive -> {
                set(agent, AgentState.READING, "Membaca ${skill.label}", input)
                delay(700)
                val s = Session(skill, task, input, mutableListOf(Msg("user", "Topik/rencana saya:\n$task")))
                sessions[agent.id] = s
                turn(agent, s)
            }
            skill == Skill.DEEP_RESEARCH -> deepResearch(agent, input, task)
            else -> single(agent, input, skill, task)
        }
    }

    private suspend fun single(agent: AgentConfig, input: String, skill: Skill?, task: String) {
        set(agent, AgentState.READING, if (skill != null) "Membaca skill ${skill.label}" else "Membaca tugas", input)
        delay(900)

        val body = if (skill == Skill.HANDOFF) task + handoffContext(agent) else task
        set(agent, AgentState.THINKING, "Sedang berpikir…", input)
        val result = LlmClient.generate(prefs, agent, systemFor(agent), skill?.buildPrompt(body) ?: body)

        finish(agent, input, skill, titleOf(skill, task), result)
    }

    private suspend fun deepResearch(agent: AgentConfig, input: String, topic: String) {
        set(agent, AgentState.THINKING, "Menyusun rencana riset…", input)
        val planRaw = LlmClient.generate(prefs, agent, systemFor(agent), ResearchPrompts.plan(topic))
        val questions = planRaw.lines()
            .map { it.trim().trimStart('-', '*', ' ').replace(Regex("^\\d+[.)]\\s*"), "").trim() }
            .filter { it.length > 8 }
            .take(5)
            .ifEmpty { listOf(topic) }

        val notes = StringBuilder()
        questions.forEachIndexed { i, q ->
            set(agent, AgentState.READING, "Riset ${i + 1}/${questions.size}: ${q.take(50)}", input)
            val a = LlmClient.generate(prefs, agent, systemFor(agent), ResearchPrompts.step(topic, q))
            notes.append("## ").append(q).append('\n').append(a).append("\n\n")
        }

        set(agent, AgentState.THINKING, "Menyusun laporan…", input)
        val report = LlmClient.generate(prefs, agent, systemFor(agent), ResearchPrompts.report(topic, notes.toString()))
        finish(agent, input, Skill.DEEP_RESEARCH, titleOf(Skill.DEEP_RESEARCH, topic), report)
    }

    private suspend fun answer(agent: AgentConfig, s: Session, input: String) {
        delay(500)
        s.answers++
        s.msgs += Msg("user", input)
        val done = input.trim().lowercase() in setOf("selesai", "done", "stop", "cukup")
        if (done || s.answers >= MAX_ANSWERS) s.msgs += Msg("user", FINISH_NOW)
        turn(agent, s)
    }

    /** Satu giliran model: bisa berupa pertanyaan berikutnya atau RINGKASAN akhir. */
    private suspend fun turn(agent: AgentConfig, s: Session) {
        set(agent, AgentState.THINKING, "Menyiapkan pertanyaan…", s.input)
        val system = systemFor(agent) + "\n\n" + s.skill.interviewRules()
        val reply = LlmClient.generate(prefs, agent, system, s.msgs)
        s.msgs += Msg("assistant", reply)

        if (reply.contains(SUMMARY_TAG)) {
            val summary = reply.substringAfter(SUMMARY_TAG).trim()
            val transcript = s.msgs.joinToString("\n\n") {
                (if (it.role == "assistant") "Agen: " else "Kamu: ") + it.content
            }
            clearSession(agent.id)
            finish(
                agent, s.input, s.skill, titleOf(s.skill, s.topic),
                summary + "\n\n---\nTranskrip sesi:\n\n" + transcript,
            )
        } else {
            _questions.update { it + (agent.id to reply) }
            set(agent, AgentState.WAITING, reply, s.input)
        }
    }

    private suspend fun finish(agent: AgentConfig, input: String, skill: Skill?, title: String, content: String) {
        set(agent, AgentState.WRITING, "Menulis draft…", input)
        delay(600)

        val draft = Draft(
            id = UUID.randomUUID().toString(),
            agentId = agent.id,
            agentName = agent.name,
            title = title,
            task = input,
            content = content,
            skill = skill?.command,
            provider = LlmClient.providerFor(prefs, agent),
            createdAt = System.currentTimeMillis(),
        )
        _drafts.update { listOf(draft) + it }
        store.saveDrafts(_drafts.value)
        onDraftReady?.invoke(draft)

        set(agent, AgentState.DONE, "Draft selesai", input)
        delay(2500)
        settle(agent)
    }

    private suspend fun fail(agent: AgentConfig, input: String, e: Exception) {
        // Buang giliran yang gagal agar pengguna bisa mengirim ulang.
        val s = sessions[agent.id]
        if (s != null) {
            if (s.msgs.size <= 1) {
                clearSession(agent.id)
            } else if (s.msgs.last().role == "user") {
                s.msgs.removeAt(s.msgs.lastIndex)
            }
        }
        set(agent, AgentState.ERROR, e.message ?: "Terjadi kesalahan", input)
        delay(4000)
        settle(agent)
    }

    /** Kembali ke WAITING jika sesi masih hidup, selain itu IDLE. */
    private fun settle(agent: AgentConfig) {
        val q = _questions.value[agent.id]
        if (sessions.containsKey(agent.id) && q != null) {
            _runtime.update { it + (agent.id to AgentRuntime(AgentState.WAITING, q, "")) }
        } else {
            _runtime.update { it + (agent.id to AgentRuntime(AgentState.IDLE, "", "")) }
        }
    }

    // ---- util ----

    private fun clearSession(agentId: String) {
        sessions.remove(agentId)
        _questions.update { it - agentId }
    }

    private fun systemFor(agent: AgentConfig) =
        agent.prompt + "\n\nJawab dalam bahasa yang sama dengan permintaan. Langsung ke hasil, tanpa basa-basi."

    private fun handoffContext(agent: AgentConfig): String {
        val recent = _drafts.value.filter { it.agentId == agent.id }.take(3)
        if (recent.isEmpty()) return ""
        return "\n\nDraft terbaru agen ini:\n" + recent.joinToString("\n\n") {
            "### ${it.title}\n${it.content.take(1500)}"
        }
    }

    private fun titleOf(skill: Skill?, task: String): String {
        val base = task.lineSequence().firstOrNull { it.isNotBlank() }.orEmpty().trim().take(60)
        return if (skill != null) "${skill.label}: $base" else base
    }

    private fun set(agent: AgentConfig, state: AgentState, message: String, task: String) {
        _runtime.update { it + (agent.id to AgentRuntime(state, message, task)) }
        if (message.isNotBlank()) {
            val ev = ProgressEvent(
                System.currentTimeMillis(), agent.id, agent.name, "${state.emoji} ${message.take(120)}",
            )
            _feed.update { (listOf(ev) + it).take(100) }
        }
    }

    companion object {
        private const val SUMMARY_TAG = "RINGKASAN:"
        private const val MAX_ANSWERS = 10
        private const val FINISH_NOW = "Cukup. Tulis \"RINGKASAN:\" sekarang, jangan bertanya lagi."
    }
}
