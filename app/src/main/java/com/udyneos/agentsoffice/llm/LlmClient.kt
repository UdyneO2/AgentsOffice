package com.udyneos.agentsoffice.llm

import com.udyneos.agentsoffice.data.AgentConfig
import com.udyneos.agentsoffice.data.Prefs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.TimeUnit

class LlmException(message: String) : Exception(message)

/** Model dari daftar provider. [inputs]/[outputs] berisi modalitas (text, image, audio, video, file) bila provider menyebutkannya. */
data class ModelInfo(val id: String, val name: String, val inputs: List<String> = emptyList(), val outputs: List<String> = emptyList())

/** role: "user" atau "assistant". */
data class Msg(val role: String, val content: String)

object LlmClient {
    private val http = OkHttpClient.Builder()
        .connectTimeout(30, TimeUnit.SECONDS)
        .readTimeout(180, TimeUnit.SECONDS)
        .writeTimeout(60, TimeUnit.SECONDS)
        .build()

    private val json = "application/json; charset=utf-8".toMediaType()

    /** Provider efektif untuk agen ini (override agen, jika tidak ada pakai global). */
    fun providerFor(prefs: Prefs, agent: AgentConfig): String = agent.provider ?: prefs.provider

    suspend fun generate(prefs: Prefs, agent: AgentConfig, system: String, user: String, search: Boolean = false): String =
        generate(prefs, agent, system, listOf(Msg("user", user)), search)

    /** True bila pencarian Google bisa dipakai untuk agen ini: hanya provider Gemini yang mendukungnya. */
    fun canSearch(prefs: Prefs, agent: AgentConfig) = providerFor(prefs, agent) == "gemini"

    /** [search]: aktifkan grounding Google Search (hanya Gemini; diabaikan di 9router). Sumber ditambahkan di akhir jawaban. */
    suspend fun generate(prefs: Prefs, agent: AgentConfig, system: String, messages: List<Msg>, search: Boolean = false): String =
        withContext(Dispatchers.IO) {
            when (providerFor(prefs, agent)) {
                "9router" -> router(prefs, agent, system, messages)
                "openrouter" -> openRouter(prefs, agent, system, messages)
                else -> gemini(prefs, agent, system, messages, search)
            }
        }

    private fun gemini(prefs: Prefs, agent: AgentConfig, system: String, messages: List<Msg>, search: Boolean): String {
        val key = prefs.geminiKey.trim()
        if (key.isEmpty()) throw LlmException("API key Gemini belum diisi (Settings).")
        val model = (agent.model ?: prefs.geminiModel).trim().ifEmpty { "gemini-2.5-flash" }

        val contents = JSONArray()
        messages.forEach { m ->
            contents.put(
                JSONObject()
                    .put("role", if (m.role == "assistant") "model" else "user")
                    .put("parts", JSONArray().put(JSONObject().put("text", m.content)))
            )
        }
        val body = JSONObject().apply {
            put("systemInstruction", JSONObject().put("parts", JSONArray().put(JSONObject().put("text", system))))
            put("contents", contents)
            if (search) put("tools", JSONArray().put(JSONObject().put("google_search", JSONObject())))
        }
        val req = Request.Builder()
            .url("https://generativelanguage.googleapis.com/v1beta/models/$model:generateContent")
            .header("x-goog-api-key", key)
            .post(body.toString().toRequestBody(json))
            .build()

        http.newCall(req).execute().use { res ->
            val text = res.body?.string().orEmpty()
            if (!res.isSuccessful) throw LlmException("Gemini ${res.code}: ${errorMessage(text)}")
            val root = JSONObject(text)
            val cands = root.optJSONArray("candidates")
            if (cands == null || cands.length() == 0) {
                val reason = root.optJSONObject("promptFeedback")?.optString("blockReason").orEmpty()
                throw LlmException("Gemini tidak mengembalikan jawaban" + if (reason.isNotEmpty()) " ($reason)" else "")
            }
            val parts = cands.getJSONObject(0).optJSONObject("content")?.optJSONArray("parts")
                ?: throw LlmException("Jawaban Gemini kosong.")
            val answer = buildString {
                for (i in 0 until parts.length()) append(parts.getJSONObject(i).optString("text"))
            }.trim().ifEmpty { throw LlmException("Jawaban Gemini kosong.") }
            return if (search) answer + sources(cands.getJSONObject(0)) else answer
        }
    }

    /** Daftar sumber dari groundingMetadata. Kosong bila model tidak mencari apa pun. */
    private fun sources(candidate: JSONObject): String {
        val meta = candidate.optJSONObject("groundingMetadata") ?: return "\n\n(Pencarian web aktif, tetapi model tidak memakai sumber web untuk jawaban ini.)"
        val chunks = meta.optJSONArray("groundingChunks")
        val seen = LinkedHashSet<String>()
        if (chunks != null) for (i in 0 until chunks.length()) {
            val web = chunks.optJSONObject(i)?.optJSONObject("web") ?: continue
            val uri = web.optString("uri")
            if (uri.isEmpty()) continue
            seen += "- ${web.optString("title").ifEmpty { uri }}: $uri"
            if (seen.size >= 8) break
        }
        val queries = meta.optJSONArray("webSearchQueries")
        val q = if (queries != null && queries.length() > 0) {
            "Kueri: " + (0 until queries.length()).joinToString("; ") { queries.optString(it) } + "\n"
        } else ""
        if (seen.isEmpty()) return "\n\n(Pencarian web aktif, tetapi tidak ada sumber yang dikembalikan.)"
        return "\n\nSUMBER (Google Search lewat Gemini; tautan berupa pengalihan Google, buka untuk memeriksa):\n$q" + seen.joinToString("\n")
    }

    /** 9router: endpoint kompatibel OpenAI (/chat/completions). */
    private fun router(prefs: Prefs, agent: AgentConfig, system: String, messages: List<Msg>): String {
        val base = prefs.routerUrl.trim().trimEnd('/')
        if (base.isEmpty()) throw LlmException("URL 9router belum diisi (Pengaturan).")
        val model = (agent.model ?: prefs.routerModel).trim()
        if (model.isEmpty()) throw LlmException("Model 9router belum dipilih (Pengaturan).")
        return openAi("9router", base, prefs.routerKey.trim(), model, system, messages)
    }

    private const val OPENROUTER = "https://openrouter.ai/api/v1"

    private fun openRouter(prefs: Prefs, agent: AgentConfig, system: String, messages: List<Msg>): String {
        val key = prefs.openrouterKey.trim()
        if (key.isEmpty()) throw LlmException("API key OpenRouter belum diisi (Pengaturan).")
        val model = (agent.model ?: prefs.openrouterModel).trim()
        if (model.isEmpty()) throw LlmException("Model OpenRouter belum dipilih (Pengaturan).")
        return openAi("OpenRouter", OPENROUTER, key, model, system, messages)
    }

    private fun openAi(label: String, base: String, key: String, model: String, system: String, messages: List<Msg>): String {
        val msgs = JSONArray().put(JSONObject().put("role", "system").put("content", system))
        messages.forEach { msgs.put(JSONObject().put("role", it.role).put("content", it.content)) }
        val body = JSONObject().apply {
            put("model", model)
            put("stream", false)
            put("messages", msgs)
        }
        val rb = Request.Builder().url("$base/chat/completions").post(body.toString().toRequestBody(json))
        if (key.isNotEmpty()) rb.header("Authorization", "Bearer $key")
        if (label == "OpenRouter") rb.header("X-Title", "Agents Office")

        http.newCall(rb.build()).execute().use { res ->
            val text = res.body?.string().orEmpty()
            if (!res.isSuccessful) throw LlmException("$label ${res.code}: ${errorMessage(text)}")
            val choices = JSONObject(text).optJSONArray("choices")
            val content = choices?.optJSONObject(0)?.optJSONObject("message")?.optString("content").orEmpty()
            return content.trim().ifEmpty { throw LlmException("Jawaban $label kosong.") }
        }
    }

    /** Ambil daftar model dari provider. OpenRouter tidak butuh kunci; 9router dan Gemini butuh kunci bila diaktifkan. */
    suspend fun listModels(prefs: Prefs, provider: String): List<ModelInfo> = withContext(Dispatchers.IO) {
        val rb = Request.Builder()
        when (provider) {
            "openrouter" -> {
                rb.url("$OPENROUTER/models")
                prefs.openrouterKey.trim().takeIf { it.isNotEmpty() }?.let { rb.header("Authorization", "Bearer $it") }
            }
            "9router" -> {
                val base = prefs.routerUrl.trim().trimEnd('/')
                if (base.isEmpty()) throw LlmException("URL 9router belum diisi.")
                rb.url("$base/models")
                prefs.routerKey.trim().takeIf { it.isNotEmpty() }?.let { rb.header("Authorization", "Bearer $it") }
            }
            else -> {
                val key = prefs.geminiKey.trim()
                if (key.isEmpty()) throw LlmException("API key Gemini belum diisi.")
                rb.url("https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000").header("x-goog-api-key", key)
            }
        }
        http.newCall(rb.build()).execute().use { res ->
            val text = res.body?.string().orEmpty()
            if (!res.isSuccessful) throw LlmException("Daftar model ${res.code}: ${errorMessage(text)}")
            val root = JSONObject(text)
            val out = ArrayList<ModelInfo>()
            if (provider == "gemini") {
                val arr = root.optJSONArray("models") ?: JSONArray()
                for (i in 0 until arr.length()) {
                    val m = arr.getJSONObject(i)
                    val methods = m.optJSONArray("supportedGenerationMethods")
                    val ok = methods != null && (0 until methods.length()).any { methods.optString(it) == "generateContent" }
                    if (!ok) continue
                    val id = m.optString("name").removePrefix("models/")
                    out += ModelInfo(id, m.optString("displayName").ifEmpty { id })
                }
            } else {
                val arr = root.optJSONArray("data") ?: JSONArray()
                for (i in 0 until arr.length()) {
                    val m = arr.getJSONObject(i)
                    val id = m.optString("id")
                    if (id.isEmpty()) continue
                    val arch = m.optJSONObject("architecture")
                    fun mods(k: String) = arch?.optJSONArray(k)?.let { a -> List(a.length()) { j -> a.optString(j) } } ?: emptyList()
                    out += ModelInfo(id, m.optString("name").ifEmpty { id }, mods("input_modalities"), mods("output_modalities"))
                }
            }
            if (out.isEmpty()) throw LlmException("Provider tidak mengembalikan model.")
            out.sortedBy { it.name.lowercase() }
        }
    }

    private fun errorMessage(body: String): String = runCatching {
        val e = JSONObject(body).opt("error")
        when (e) {
            is JSONObject -> e.optString("message", body)
            is String -> e
            else -> body
        }
    }.getOrDefault(body).take(300)
}
