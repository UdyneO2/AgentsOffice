package com.udyneos.agentsoffice.engine

import android.content.Context

/** Bahan dari skill ig-* yang dibawa di aset: daftar 26 hook dan leksikon humanizer. */
class Knowledge(val hooks: String, val humanizer: LocalHumanizer) {
    companion object {
        fun load(ctx: Context): Knowledge {
            fun read(name: String) =
                runCatching { ctx.assets.open(name).bufferedReader().use { it.readText() } }.getOrDefault("")
            return Knowledge(read("hooks.txt"), LocalHumanizer(read("slop.json")))
        }
    }
}
