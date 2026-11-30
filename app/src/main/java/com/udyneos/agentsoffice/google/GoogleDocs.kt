package com.udyneos.agentsoffice.google

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.MultipartBody
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.util.concurrent.TimeUnit

/** Implementasi di MainActivity: minta access token Drive (scope drive.file), tampilkan consent bila perlu. */
interface GoogleAuth {
    fun authorize(onToken: (String) -> Unit, onError: (String) -> Unit)
}

data class GoogleResult(val message: String, val url: String? = null, val busy: Boolean = false)

object GoogleDocs {
    const val SCOPE_DRIVE_FILE = "https://www.googleapis.com/auth/drive.file"

    private val http = OkHttpClient.Builder()
        .connectTimeout(30, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .writeTimeout(60, TimeUnit.SECONDS)
        .build()

    /**
     * Membuat Google Docs baru: Drive mengonversi HTML yang diunggah menjadi dokumen.
     * @return tautan dokumen (webViewLink)
     */
    suspend fun createDoc(accessToken: String, title: String, text: String): String = withContext(Dispatchers.IO) {
        val name = title.ifBlank { "Draft Agents Office" }.take(100)
        val meta = JSONObject()
            .put("name", name)
            .put("mimeType", "application/vnd.google-apps.document")
            .toString()
            .toRequestBody("application/json; charset=utf-8".toMediaType())
        val media = toHtml(name, text).toRequestBody("text/html; charset=utf-8".toMediaType())

        val body = MultipartBody.Builder()
            .setType("multipart/related".toMediaType())
            .addPart(meta)
            .addPart(media)
            .build()

        val req = Request.Builder()
            .url("https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart&fields=id,webViewLink")
            .header("Authorization", "Bearer $accessToken")
            .post(body)
            .build()

        http.newCall(req).execute().use { res ->
            val raw = res.body?.string().orEmpty()
            if (!res.isSuccessful) {
                val msg = runCatching { JSONObject(raw).getJSONObject("error").getString("message") }.getOrDefault(raw)
                throw IllegalStateException("Drive ${res.code}: ${msg.take(200)}")
            }
            val o = JSONObject(raw)
            o.optString("webViewLink").ifBlank { "https://docs.google.com/document/d/${o.getString("id")}/edit" }
        }
    }

    /** Markdown ringan (#, ##, ###, "- ", **tebal**) menjadi HTML sederhana. */
    fun toHtml(title: String, text: String): String {
        val sb = StringBuilder("<html><body><h1>").append(esc(title)).append("</h1>")
        var inList = false
        fun closeList() { if (inList) { sb.append("</ul>"); inList = false } }

        text.lines().forEach { raw ->
            val l = raw.trimEnd()
            when {
                l.isBlank() -> closeList()
                l.startsWith("### ") -> { closeList(); sb.append("<h3>").append(inline(l.drop(4))).append("</h3>") }
                l.startsWith("## ") -> { closeList(); sb.append("<h2>").append(inline(l.drop(3))).append("</h2>") }
                l.startsWith("# ") -> { closeList(); sb.append("<h2>").append(inline(l.drop(2))).append("</h2>") }
                l.startsWith("- ") || l.startsWith("* ") -> {
                    if (!inList) { sb.append("<ul>"); inList = true }
                    sb.append("<li>").append(inline(l.drop(2))).append("</li>")
                }
                else -> { closeList(); sb.append("<p>").append(inline(l)).append("</p>") }
            }
        }
        closeList()
        return sb.append("</body></html>").toString()
    }

    private fun inline(s: String) = esc(s).replace(Regex("\\*\\*(.+?)\\*\\*"), "<b>$1</b>")

    private fun esc(s: String) = s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
}
