package com.udyneos.agentsoffice.data

/**
 * Aturan kantor: maks 16 agen, 1 ruangan = 2 kamar dengan maks 6 agen, 4 ruangan per lantai, maks 2 lantai.
 * Ruangan ditentukan dari nama ruangan agen (nama sama = ruangan sama). Lantai 2 baru muncul saat ruangan ke-5 dibutuhkan.
 */
object OfficeRules {
    const val MAX_AGENTS = 16
    const val ROOM_CAPACITY = 6
    const val ROOMS_PER_FLOOR = 4
    const val MAX_FLOORS = 2
    const val MAX_ROOMS = ROOMS_PER_FLOOR * MAX_FLOORS

    fun roomKey(name: String): String = name.trim().lowercase().ifEmpty { "ruang" }

    /** Penempatan agen: id -> indeks ruangan dan slot meja (0..5; 0-2 kamar kiri, 3-5 kamar kanan). */
    class Plan(val roomNames: List<String>, val roomOf: Map<String, Int>, val slotOf: Map<String, Int>) {
        val rooms: Int get() = roomNames.size
        val floors: Int get() = if (rooms == 0) 1 else (rooms - 1) / ROOMS_PER_FLOOR + 1
        fun members(room: Int): List<String> = roomOf.filterValues { it == room }.keys.toList()
    }

    fun plan(agents: List<AgentConfig>): Plan {
        val keys = ArrayList<String>()
        val names = ArrayList<String>()
        val counts = ArrayList<Int>()
        val roomOf = LinkedHashMap<String, Int>()
        val slotOf = HashMap<String, Int>()
        for (a in agents) {
            val key = roomKey(a.room)
            var idx = -1
            for (i in keys.indices) if (keys[i] == key && counts[i] < ROOM_CAPACITY) { idx = i; break }
            if (idx < 0) {
                if (keys.size >= MAX_ROOMS) continue // tidak ada tempat: agen tidak ditampilkan di 3D
                keys += key
                names += a.room.trim().ifEmpty { "Ruang" }
                counts += 0
                idx = keys.lastIndex
            }
            roomOf[a.id] = idx
            slotOf[a.id] = counts[idx]
            counts[idx] = counts[idx] + 1
        }
        return Plan(names, roomOf, slotOf)
    }

    /** Nama ruangan untuk agen baru: ruangan pertama yang belum penuh, atau ruangan baru. Null bila semua penuh. */
    fun pickRoom(agents: List<AgentConfig>): String? {
        val p = plan(agents)
        val counts = IntArray(p.rooms)
        p.roomOf.values.forEach { counts[it]++ }
        val free = counts.indexOfFirst { it < ROOM_CAPACITY }
        if (free >= 0) return p.roomNames[free]
        if (p.rooms >= MAX_ROOMS) return null
        val used = p.roomNames.map { roomKey(it) }.toSet()
        return generateSequence(p.rooms + 1) { it + 1 }.map { "Ruang $it" }.first { roomKey(it) !in used }
    }

    /** Pesan error bila memindahkan agen ke [room] melanggar batas; null bila boleh. */
    fun roomError(agents: List<AgentConfig>, agentId: String, room: String): String? {
        val key = roomKey(room)
        val others = agents.filter { it.id != agentId }
        if (others.count { roomKey(it.room) == key } >= ROOM_CAPACITY) {
            return "Ruangan \"${room.trim()}\" sudah berisi $ROOM_CAPACITY agen"
        }
        val keys = others.map { roomKey(it.room) }.toSet()
        if (key !in keys && keys.size >= MAX_ROOMS) return "Maksimal $MAX_ROOMS ruangan (2 lantai)"
        return null
    }
}
