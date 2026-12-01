package com.udyneos.agentsoffice.engine

import android.content.Context

/** Bahan dari skill ig-* yang dibawa di aset: 26 hook, leksikon humanizer (Inggris + Indonesia), dan pola formula hook. */
class Knowledge(val hooks: String, val humanizer: LocalHumanizer, val lexicon: Lexicon) {
    companion object {
        fun load(ctx: Context): Knowledge {
            fun read(name: String) =
                runCatching { ctx.assets.open(name).bufferedReader().use { it.readText() } }.getOrDefault("")
            val en = read("slop.json")
            val id = read("slop_id.json")
            Swipe.loadFormulas(read("hooks_match.json"))
            return Knowledge(read("hooks.txt"), LocalHumanizer(en, id), Lexicon(en, id))
        }
    }
}
