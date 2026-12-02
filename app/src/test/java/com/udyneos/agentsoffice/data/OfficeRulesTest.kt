package com.udyneos.agentsoffice.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class OfficeRulesTest {
    private fun agent(id: String, room: String) =
        AgentConfig(id = id, name = id, role = "", room = room, emoji = "🙂", prompt = "", color = 0xFF2196F3)

    @Test
    fun `agen dengan nama ruangan sama berbagi ruangan dan mengisi slot berurutan`() {
        val plan = OfficeRules.plan(listOf(agent("a", "Studio"), agent("b", " studio "), agent("c", "Lain")))
        assertEquals(2, plan.rooms)
        assertEquals(plan.roomOf["a"], plan.roomOf["b"])
        assertEquals(0, plan.slotOf["a"])
        assertEquals(1, plan.slotOf["b"])
        assertEquals(0, plan.slotOf["c"])
    }

    @Test
    fun `ruangan ketujuh meluap ke ruangan baru dan lantai 2 muncul pada ruangan kelima`() {
        val seven = (1..7).map { agent("s$it", "Satu") }
        assertEquals(2, OfficeRules.plan(seven).rooms)
        val five = (1..5).map { agent("r$it", "Ruang $it") }
        assertEquals(2, OfficeRules.plan(five).floors)
        assertEquals(1, OfficeRules.plan(five.take(4)).floors)
    }

    @Test
    fun `pickRoom memilih ruangan yang belum penuh lalu ruangan baru, null bila semua penuh`() {
        val six = (1..6).map { agent("a$it", "Utama") }
        assertEquals("Ruang 2", OfficeRules.pickRoom(six))
        assertEquals("Utama", OfficeRules.pickRoom(six.take(3)))
        val full = (1..8).flatMap { r -> (1..6).map { agent("r${r}_$it", "R$r") } }
        assertNull(OfficeRules.pickRoom(full))
    }

    @Test
    fun `roomError menolak ruangan penuh dan ruangan kesembilan`() {
        val six = (1..6).map { agent("a$it", "Utama") } + agent("x", "Sepi")
        assertNotNull(OfficeRules.roomError(six, "x", "Utama"))
        assertNull(OfficeRules.roomError(six, "a1", "Utama"))
        val eight = (1..8).map { agent("e$it", "R$it") }
        assertNotNull(OfficeRules.roomError(eight, "e1", "Baru"))
        assertNull(OfficeRules.roomError(eight, "e1", "R2"))
    }
}
