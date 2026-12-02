package com.udyneos.agentsoffice.data

import android.content.Context

class Prefs(ctx: Context) {
    private val sp = ctx.getSharedPreferences("ao_prefs", Context.MODE_PRIVATE)

    private fun str(key: String, def: String) = sp.getString(key, def) ?: def
    private fun put(key: String, v: String) = sp.edit().putString(key, v).apply()

    var openrouterKey: String
        get() = str("openrouter_key", "")
        set(v) = put("openrouter_key", v)

    var openrouterModel: String
        get() = str("openrouter_model", "")
        set(v) = put("openrouter_model", v)

    /** "gemini", "9router", atau "openrouter" */
    var provider: String
        get() = str("provider", "gemini")
        set(v) = put("provider", v)

    var geminiKey: String
        get() = str("gemini_key", "")
        set(v) = put("gemini_key", v)

    var geminiModel: String
        get() = str("gemini_model", "gemini-2.5-flash")
        set(v) = put("gemini_model", v)

    var routerUrl: String
        get() = str("router_url", "http://localhost:20128/v1")
        set(v) = put("router_url", v)

    var routerKey: String
        get() = str("router_key", "")
        set(v) = put("router_key", v)

    var routerModel: String
        get() = str("router_model", "")
        set(v) = put("router_model", v)

    /** Profil suara pengguna (gaya bicara, kata terlarang, audiens). Dibaca semua agen konten. */
    var voice: String
        get() = str("voice", "")
        set(v) = put("voice", v)

    /** Pakai Google Search (grounding Gemini) untuk agen riset. Hanya berlaku di provider Gemini. */
    var geminiSearch: Boolean
        get() = sp.getBoolean("gemini_search", false)
        set(v) = sp.edit().putBoolean("gemini_search", v).apply()

    /** Data reel tempelan (TSV: account, followers, median, views, hook) untuk peringkat outlier lokal. */
    var researchData: String
        get() = str("research_data", "")
        set(v) = put("research_data", v)
}
