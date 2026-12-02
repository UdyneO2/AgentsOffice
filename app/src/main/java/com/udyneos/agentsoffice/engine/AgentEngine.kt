package com.udyneos.agentsoffice.engine

import com.udyneos.agentsoffice.data.AgentConfig
import com.udyneos.agentsoffice.data.AgentRuntime
import com.udyneos.agentsoffice.data.AgentState
import com.udyneos.agentsoffice.data.Defaults
import com.udyneos.agentsoffice.data.Draft
import com.udyneos.agentsoffice.data.Prefs
import com.udyneos.agentsoffice.data.ProgressEvent
import com.udyneos.agentsoffice.data.Rank
import com.udyneos.agentsoffice.data.SkillDoc
import com.udyneos.agentsoffice.data.Store
import com.udyneos.agentsoffice.llm.LlmClient
import com.udyneos.agentsoffice.llm.Msg
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject
import java.util.UUID
import kotlin.math.abs

/**
 * Menjalankan tugas agen dan memancarkan state + teks progres singkat.
 * Scene 3D membaca [runtime]; kolom input membaca [questions] untuk sesi interaktif;
 * Dashboard dan 3D membaca [pipeline] untuk rantai /pipeline.
 * Semua fungsi publik dipanggil dari main thread (viewModelScope).
 */
class AgentEngine(
    private val prefs: Prefs,
    private val store: Store,
    private val scope: CoroutineScope,
    private val knowledge: Knowledge,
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

    private val _pipeline = MutableStateFlow<PipelineStatus?>(null)
    val pipeline: StateFlow<PipelineStatus?> = _pipeline

    /** Kerja tim: leader membagi tugas lewat hubungan; langkah = tugas anggota yang sudah selesai. */
    private val _team = MutableStateFlow<PipelineStatus?>(null)
    val team: StateFlow<PipelineStatus?> = _team

    private var teamJob: Job? = null
    private val teamAgents = HashSet<String>()
    private var teamTotal = 0
    private var teamDone = 0

    /** Antrean per agen: tugas dari beberapa pemberi tugas dikerjakan satu per satu. */
    private val locks = HashMap<String, Mutex>()
    private fun lockOf(id: String) = locks.getOrPut(id) { Mutex() }

    private var pipelineJob: Job? = null
    private var pipelineAgents: Set<String> = emptySet()

    /** Daftar agen terkini (urutan = urutan ruangan). Diisi AppViewModel. */
    var agentsProvider: () -> List<AgentConfig> = { emptyList() }

    /** Pustaka skill (skill.md) yang diimpor pengguna; agen memakai yang dipilih di pengaturannya. */
    var skillsProvider: () -> List<SkillDoc> = { emptyList() }

    /** Dipanggil setiap draft baru tersimpan (dipakai untuk auto-export /google-workspace). */
    var onDraftReady: ((Draft) -> Unit)? = null

    fun isBusy(agentId: String) = _runtime.value[agentId]?.state?.busy == true

    fun submit(agent: AgentConfig, input: String) {
        if (input.isBlank()) return
        val parsed = Skill.parse(input)
        if (parsed.skill == Skill.PIPELINE) {
            startPipeline(parsed.task)
            return
        }
        if (isBusy(agent.id)) return
        if (agent.id in pipelineAgents) {
            note("${agent.name} sedang dipakai pipeline")
            return
        }
        // Leader dengan hubungan keluar: tugas biasa (tanpa perintah slash) dibagi ke tim.
        if (parsed.skill == null && agent.rank == Rank.LEADER && !sessions.containsKey(agent.id) &&
            linkedAgents(agent, emptySet()).isNotEmpty()
        ) {
            startTeam(agent, input.trim())
            return
        }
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

    // ---- pipeline ----

    /** Menjalankan semua agen berurutan; output tiap agen menjadi bahan agen berikutnya. */
    fun startPipeline(idea: String) {
        if (idea.isBlank()) {
            note("Isi ide setelah /pipeline, contoh: /pipeline reel tentang harga freelance")
            return
        }
        if (pipelineJob?.isActive == true) {
            note("Pipeline masih berjalan")
            return
        }
        val agents = agentsProvider()
        val steps = Pipeline.steps.mapNotNull { st ->
            agents.firstOrNull { it.id == st.agentId && it.enabled }?.let { st to it }
        }
        if (steps.isEmpty()) {
            note("Tidak ada agen pipeline yang aktif")
            return
        }
        val busy = steps.firstOrNull { (_, a) -> isBusy(a.id) || sessions.containsKey(a.id) }
        if (busy != null) {
            note("Pipeline menunggu: ${busy.second.name} masih sibuk")
            return
        }
        pipelineAgents = steps.map { it.second.id }.toSet()
        pipelineJob = scope.launch { runPipeline(steps, idea) }
    }

    fun cancelPipeline() {
        pipelineJob?.cancel()
    }

    private suspend fun runPipeline(steps: List<Pair<PipelineStep, AgentConfig>>, idea: String) {
        val outputs = LinkedHashMap<String, String>()
        var current: AgentConfig? = null
        val riset = steps.firstOrNull { it.first.agentId == Defaults.RISET }?.second
        if (riset != null) {
            val wantSearch = prefs.geminiSearch
            if (wantSearch && LlmClient.canSearch(prefs, riset)) outputs[Pipeline.KEY_GROUNDED] = "1"
            else if (wantSearch) note("Google Search hanya untuk Gemini. ${riset.name} memakai provider lain, jadi riset berupa hipotesis")
        }
        prefs.researchData.takeIf { it.isNotBlank() }?.let { tsv ->
            val rep = Swipe.analyse(tsv)
            if (rep != null) {
                outputs[Pipeline.KEY_SWIPE] = rep.render()
                note("Data tempelan: ${rep.rows.size} reel dirangking lokal")
            } else note("Data tempelan tidak terbaca (butuh kolom views dan hook, dipisah TAB)")
        }
        try {
            for ((i, pair) in steps.withIndex()) {
                val st = pair.first
                val agent = pair.second
                current = agent
                val next = steps.getOrNull(i + 1)?.second
                _pipeline.value = PipelineStatus(i + 1, steps.size, "${agent.name} · ${st.label}", idea)

                set(agent, AgentState.WALKING, "Berjalan ke meja…", idea)
                delay(900)
                set(
                    agent, AgentState.READING,
                    if (i == 0) "Membaca idemu" else "Membaca hasil ${steps[i - 1].second.name}", idea,
                )
                delay(900)
                set(agent, AgentState.THINKING, "${st.label}…", idea)
                var extra = ""
                var text: String
                if (st.agentId == Defaults.REEL) {
                    val r = reelWithChecks(agent, idea, outputs, st)
                    text = r.first
                    extra = r.second
                    outputs[Pipeline.KEY_REEL_REPORT] = r.second
                } else {
                    val search = agent.id == Defaults.RISET && outputs[Pipeline.KEY_GROUNDED] == "1"
                    if (search) set(agent, AgentState.THINKING, "Mencari di web…", idea)
                    text = LlmClient.generate(prefs, agent, systemFor(agent), st.build(idea, outputs), search)
                }
                if (st.clean) {
                    val r = knowledge.humanizer.clean(text)
                    text = r.text
                    if (r.flags.isNotEmpty()) {
                        text += "\n\n---\nTELL STRUKTURAL YANG MASIH ADA (tulis ulang sendiri):\n" + r.flags.joinToString("\n") { "- $it" }
                    }
                }
                if (st.lint) text += lintFooter(text)
                outputs[agent.id] = text

                set(agent, AgentState.WRITING, "Menulis draft…", idea)
                delay(600)
                saveDraft(agent, idea, "/pipeline", "Pipeline · ${st.label}: ${idea.take(40)}", text + extra)

                set(
                    agent, AgentState.DONE,
                    if (next != null) "Menyerahkan ke ${next.name}" else "Pipeline selesai", idea,
                    handoffTo = next?.id,
                )
                delay(handoffMillis(agent, next))
                settle(agent)
            }
            val last = steps.last().second
            saveDraft(last, idea, "/pipeline", "Paket konten: ${idea.take(50)}", Pipeline.combine(idea, outputs))
            note("Pipeline selesai. Paket konten ada di tab Draft")
        } catch (e: CancellationException) {
            steps.forEach { (_, a) ->
                if (isBusy(a.id) || _runtime.value[a.id]?.state == AgentState.DONE) {
                    _runtime.update { it + (a.id to AgentRuntime()) }
                }
            }
            note("Pipeline dibatalkan")
            throw e
        } catch (e: Exception) {
            current?.let { fail(it, idea, e) }
            note("Pipeline berhenti: ${e.message}")
        } finally {
            _pipeline.value = null
            pipelineAgents = emptySet()
        }
    }

    /** Perkiraan waktu jalan ke meja agen berikutnya (lewat lorong), agar serah-terima terlihat di 3D. */
    private fun handoffMillis(from: AgentConfig, to: AgentConfig?): Long {
        if (to == null) return 2500
        val list = agentsProvider()
        val a = list.indexOfFirst { it.id == from.id }.coerceAtLeast(0)
        val b = list.indexOfFirst { it.id == to.id }.coerceAtLeast(0)
        val dist = 5.1f + abs((a % COLS) - (b % COLS)) * 8f + 5.1f
        return ((dist / 5f + 0.8f) * 1000f).toLong()
    }

    private fun lintFooter(text: String): String {
        val caption = text.substringAfter(Pipeline.CAPTION_MARK, "").substringBefore(Pipeline.STORY_MARK).trim()
        val sb = StringBuilder()
        if (caption.isNotBlank()) sb.append("\n\n---\nLINT LOKAL CAPTION\n").append(CaptionLint.report(caption))
        val body = text.replace(Regex("=== [A-Z ]+ ==="), "").trim()
        if (body.isNotBlank()) sb.append("\n\n---\n").append(Detect.report(body, knowledge.lexicon))
        return sb.toString()
    }

    /**
     * Reno dalam dua fase dengan pemeriksaan lokal: (1) tiga hook, dinilai HookScore di perangkat; (2) naskah di hook pemenang;
     * lalu Beats memeriksa naskah lisan dan, bila ada masalah nyata, satu putaran perbaikan. Mengembalikan naskah dan laporan lokal.
     */
    private suspend fun reelWithChecks(
        agent: AgentConfig, idea: String, outputs: Map<String, String>, st: PipelineStep,
    ): Pair<String, String> {
        val sys = systemFor(agent)
        val first = st.build(idea, outputs)
        val raw = LlmClient.generate(prefs, agent, sys, first)
        val hooks = Pipeline.parseHooks(raw)
        val report = StringBuilder()

        if (hooks.isEmpty()) {
            // Format tak terbaca: jatuh ke satu panggilan biasa dan jujur soal pemeriksaannya.
            report.append("\n\n---\nPENILAIAN LOKAL: hook tidak terbaca dari jawaban model, jadi penilaian dan pemeriksaan beat dilewati.")
            val text = LlmClient.generate(
                prefs, agent, sys,
                Pipeline.reelScriptPrompt(idea, outputs[Defaults.PLANNER].orEmpty(), raw.take(300), "(tidak dinilai)"),
            )
            return text to report.toString()
        }

        set(agent, AgentState.READING, "Menilai hook di perangkat…", idea)
        delay(700)
        val ranked = HookScore.rank(hooks)
        val board = HookScore.report(ranked)
        report.append("\n\n---\n").append(board)

        set(agent, AgentState.THINKING, "Menulis naskah di hook terbaik…", idea)
        var script = LlmClient.generate(
            prefs, agent, sys,
            Pipeline.reelScriptPrompt(idea, outputs[Defaults.PLANNER].orEmpty(), ranked.first().hook, board),
        )

        val spoken = Pipeline.spokenScript(script)
        if (spoken == null) {
            report.append("\nBEAT LOKAL: blok NASKAH LISAN tidak ditemukan, pemeriksaan dilewati.\n")
            return script to report.toString()
        }
        set(agent, AgentState.READING, "Memeriksa beat dan waktu…", idea)
        delay(600)
        var beats = Beats.analyse(spoken)
        if (beats != null && beats.problems.isNotEmpty()) {
            set(agent, AgentState.THINKING, "Memperbaiki naskah…", idea)
            val fixed = LlmClient.generate(prefs, agent, sys, listOf(
                Msg("user", first), Msg("assistant", script), Msg("user", Pipeline.reelRepairPrompt(script, beats.problems)),
            ))
            val fixedSpoken = Pipeline.spokenScript(fixed)
            val fixedBeats = fixedSpoken?.let { Beats.analyse(it) }
            if (fixedBeats != null && fixedBeats.problems.size < beats.problems.size) {
                script = fixed
                beats = fixedBeats
                report.append("\nBEAT LOKAL: satu putaran perbaikan dipakai (masalah berkurang).\n")
            } else {
                report.append("\nBEAT LOKAL: satu putaran perbaikan tidak membuat naskah lebih baik, naskah awal dipertahankan.\n")
            }
        }
        if (beats != null) report.append(beats.render())
        return script to report.toString()
    }

    // ---- kerja tim: leader membagi, co leader dan staf melanjutkan lewat handler masing-masing ----

    /** Agen aktif yang boleh menerima tugas dari [agent] (hubungan keluar), tanpa agen yang sudah ada di rantai [path]. */
    private fun linkedAgents(agent: AgentConfig, path: Set<String>): List<AgentConfig> {
        val all = agentsProvider()
        return agent.links.mapNotNull { id -> all.firstOrNull { it.id == id && it.enabled } }
            .filter { it.id !in path && it.id != agent.id }
    }

    fun startTeam(leader: AgentConfig, task: String) {
        if (task.isBlank()) return
        if (teamJob?.isActive == true) {
            note("Tim masih bekerja; tunggu atau batalkan dulu")
            return
        }
        if (pipelineJob?.isActive == true) {
            note("Pipeline masih berjalan")
            return
        }
        teamAgents.clear()
        teamTotal = 1
        teamDone = 0
        publishTeam(leader, "${leader.name} menyusun rencana", task)
        teamJob = scope.launch {
            try {
                val result = runNode(leader, task, task, null, 0, setOf(leader.id))
                note("Tim selesai: ${leader.name} menyerahkan hasil (${result.length} karakter)")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                fail(leader, task, e)
            } finally {
                _team.value = null
                // Pulihkan agen yang terputus (dibatalkan) ke IDLE.
                teamAgents.forEach { id ->
                    if (_runtime.value[id]?.state?.busy == true) {
                        _runtime.update { it + (id to AgentRuntime(AgentState.IDLE, "", "")) }
                    }
                }
            }
        }
    }

    fun cancelTeam() {
        teamJob?.cancel()
    }

    private fun publishTeam(agent: AgentConfig, label: String, task: String) {
        _team.value = PipelineStatus(teamDone.coerceAtMost(teamTotal), teamTotal, label, task)
    }

    /**
     * Satu simpul rantai tugas. Bila agen punya hubungan keluar dan kedalaman belum habis, agen memecah tugas ke
     * penerima (paralel), menunggu hasilnya, lalu menggabungkannya. Bila tidak, agen mengerjakannya sendiri.
     * Kegagalan satu anggota tidak menghentikan tim: hasilnya ditandai gagal dan dikirim ke atasannya.
     */
    private suspend fun runNode(
        agent: AgentConfig,
        task: String,
        userTask: String,
        parent: AgentConfig?,
        depth: Int,
        path: Set<String>,
    ): String {
        teamAgents += agent.id
        return try {
            val kids = if (depth < MAX_TEAM_DEPTH) linkedAgents(agent, path) else emptyList()
            set(agent, AgentState.WALKING, if (parent != null) "Menerima tugas dari ${parent.name}" else "Berjalan ke meja…", task)
            delay(700)

            var assignments: List<Pair<AgentConfig, String>> = emptyList()
            if (kids.isNotEmpty()) {
                set(agent, AgentState.THINKING, "Membagi tugas ke ${kids.size} anggota…", task)
                val plan = lockOf(agent.id).withLock {
                    LlmClient.generate(prefs, agent, systemFor(agent, parent), planPrompt(task, userTask, kids))
                }
                assignments = parseAssignments(plan, kids)
            }

            val out: String
            if (assignments.isEmpty()) {
                set(agent, AgentState.READING, "Membaca tugas", task)
                delay(500)
                set(agent, AgentState.THINKING, "Sedang berpikir…", task)
                out = lockOf(agent.id).withLock {
                    LlmClient.generate(prefs, agent, systemFor(agent, parent), workPrompt(task, userTask, parent))
                }
            } else {
                teamTotal += assignments.size
                publishTeam(agent, "${agent.name} membagi ke ${assignments.size} anggota", userTask)
                set(agent, AgentState.READING, "Menunggu ${assignments.size} anggota…", task)
                val results = coroutineScope {
                    assignments.map { (kid, sub) ->
                        async { kid to runNode(kid, sub, userTask, agent, depth + 1, path + kid.id) }
                    }.awaitAll()
                }
                set(agent, AgentState.THINKING, "Menggabungkan hasil tim…", task)
                out = lockOf(agent.id).withLock {
                    LlmClient.generate(prefs, agent, systemFor(agent, parent), mergePrompt(task, userTask, results))
                }
            }

            set(agent, AgentState.WRITING, "Menulis hasil…", task)
            delay(400)
            val title = (if (parent == null) "Tim" else "Tugas dari ${parent.name}") + ": " + task.lineSequence()
                .firstOrNull { it.isNotBlank() }.orEmpty().trim().take(50)
            val draft = saveDraft(agent, task, null, title, out)
            onDraftReady?.invoke(draft)
            teamDone++
            publishTeam(agent, "${agent.name} selesai", userTask)
            // Serah-terima: agen berjalan ke meja atasannya, lalu kembali santai.
            set(agent, AgentState.DONE, if (parent != null) "Hasil dikirim ke ${parent.name}" else "Hasil akhir siap", task, parent?.id)
            scope.launch {
                delay(HANDOFF_MS)
                if (_runtime.value[agent.id]?.state == AgentState.DONE) settle(agent)
            }
            out
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            teamDone++
            set(agent, AgentState.ERROR, e.message ?: "Terjadi kesalahan", task)
            scope.launch {
                delay(4000)
                if (_runtime.value[agent.id]?.state == AgentState.ERROR) settle(agent)
            }
            if (parent == null) throw e
            "[GAGAL: ${agent.name}: ${e.message ?: "kesalahan"}]"
        }
    }

    private fun planPrompt(task: String, userTask: String, kids: List<AgentConfig>): String = buildString {
        append("Tugas yang harus kamu urus:\n").append(task).append("\n\n")
        if (task != userTask) append("Konteks tugas utama pengguna:\n").append(userTask.take(1500)).append("\n\n")
        append("Anggota yang bisa kamu beri tugas (id | nama | peran | jabatan):\n")
        kids.forEach { append("- ${it.id} | ${it.name} | ${it.role} | ${it.rank.label}\n") }
        append("\nBagi tugas hanya ke anggota yang relevan. Tiap instruksi harus lengkap dan bisa dikerjakan sendiri tanpa melihat percakapan ini. ")
        append("Balas HANYA dengan JSON, tanpa teks lain:\n")
        append("{\"assignments\":[{\"agent\":\"<id>\",\"task\":\"<instruksi>\"}]}\n")
        append("Bila tugas tidak perlu dibagi, balas {\"assignments\":[]}.")
    }

    private fun workPrompt(task: String, userTask: String, parent: AgentConfig?): String = buildString {
        if (parent != null) append("Tugas dari ${parent.name} (${parent.rank.label}):\n")
        append(task)
        if (task != userTask) append("\n\nKonteks tugas utama pengguna:\n").append(userTask.take(1500))
    }

    private fun mergePrompt(task: String, userTask: String, results: List<Pair<AgentConfig, String>>): String = buildString {
        append("Tugas:\n").append(task).append("\n\n")
        if (task != userTask) append("Konteks tugas utama pengguna:\n").append(userTask.take(1500)).append("\n\n")
        append("Hasil dari anggota timmu:\n")
        results.forEach { (a, r) -> append("\n### ${a.name} (${a.role})\n").append(r.take(4000)).append('\n') }
        append("\nGabungkan menjadi satu hasil akhir yang utuh untuk tugas di atas. Perbaiki yang kurang, jangan mengarang di luar hasil anggota, ")
        append("dan tandai bagian yang gagal (ditandai [GAGAL]) bila ada.")
    }

    /** Ambil penugasan dari jawaban planner. Id tak dikenal diabaikan; tugas untuk agen yang sama digabung. */
    private fun parseAssignments(text: String, kids: List<AgentConfig>): List<Pair<AgentConfig, String>> {
        val a = text.indexOf('{')
        val b = text.lastIndexOf('}')
        if (a < 0 || b <= a) return emptyList()
        val arr = runCatching { JSONObject(text.substring(a, b + 1)).optJSONArray("assignments") }.getOrNull() ?: return emptyList()
        val merged = LinkedHashMap<String, StringBuilder>()
        for (i in 0 until arr.length()) {
            val o = arr.optJSONObject(i) ?: continue
            val id = o.optString("agent")
            val t = o.optString("task").trim()
            if (t.isEmpty() || kids.none { it.id == id }) continue
            merged.getOrPut(id) { StringBuilder() }.also { if (it.isNotEmpty()) it.append("\n\n") }.append(t)
        }
        return merged.mapNotNull { (id, t) -> kids.firstOrNull { it.id == id }?.let { it to t.toString() } }
    }

    // ---- alur satu agen ----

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
        val search = prefs.geminiSearch && LlmClient.canSearch(prefs, agent)
        questions.forEachIndexed { i, q ->
            set(agent, AgentState.READING, "Riset ${i + 1}/${questions.size}: ${q.take(50)}", input)
            val a = LlmClient.generate(prefs, agent, systemFor(agent), ResearchPrompts.step(topic, q), search)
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

        val draft = saveDraft(agent, input, skill?.command, title, content)
        onDraftReady?.invoke(draft)

        set(agent, AgentState.DONE, "Draft selesai", input)
        delay(2500)
        settle(agent)
    }

    private fun saveDraft(agent: AgentConfig, input: String, skillCmd: String?, title: String, content: String): Draft {
        val draft = Draft(
            id = UUID.randomUUID().toString(),
            agentId = agent.id,
            agentName = agent.name,
            title = title,
            task = input,
            content = content,
            skill = skillCmd,
            provider = LlmClient.providerFor(prefs, agent),
            createdAt = System.currentTimeMillis(),
        )
        _drafts.update { listOf(draft) + it }
        store.saveDrafts(_drafts.value)
        return draft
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

    private fun systemFor(agent: AgentConfig, parent: AgentConfig? = null): String {
        val sb = StringBuilder(agent.prompt)
        val voice = prefs.voice.trim()
        if (voice.isNotEmpty()) {
            sb.append("\n\nProfil niche dan suara pengguna (ikuti, jangan salin mentah):\n").append(voice)
        }
        if (agent.id in HOOK_AGENTS && knowledge.hooks.isNotBlank()) {
            sb.append("\n\n26 formula hook Reels (rujuk dengan nomor):\n").append(knowledge.hooks)
        }
        if (parent != null) {
            sb.append("\n\nKamu menerima tugas ini dari ${parent.name} (${parent.rank.label}). Kerjakan bagianmu saja dan kembalikan hasil yang siap digabung.")
        }
        if (agent.handler.isNotBlank()) {
            sb.append("\n\nCara kamu menangani tugas yang diterima dari agen lain:\n").append(agent.handler.trim())
        }
        val library = skillsProvider()
        agent.skills.mapNotNull { id -> library.firstOrNull { it.id == id } }.forEach {
            sb.append("\n\n# Skill: ").append(it.name).append('\n').append(it.content.take(8000))
        }
        sb.append("\n\nJawab dalam bahasa yang sama dengan permintaan pengguna. Langsung ke hasil, tanpa basa-basi.")
        return sb.toString()
    }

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

    private fun note(text: String) {
        val ev = ProgressEvent(System.currentTimeMillis(), "", "Sistem", text.take(160))
        _feed.update { (listOf(ev) + it).take(100) }
    }

    private fun set(
        agent: AgentConfig,
        state: AgentState,
        message: String,
        task: String,
        handoffTo: String? = null,
    ) {
        _runtime.update { it + (agent.id to AgentRuntime(state, message, task, handoffTo)) }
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
        private const val MAX_TEAM_DEPTH = 3
        private const val HANDOFF_MS = 3000L
        private const val COLS = 4
        private const val FINISH_NOW = "Cukup. Tulis \"RINGKASAN:\" sekarang, jangan bertanya lagi."
        private val HOOK_AGENTS = setOf(Defaults.RISET, Defaults.PLANNER, Defaults.REEL)
    }
}
