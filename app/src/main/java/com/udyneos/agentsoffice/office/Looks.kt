package com.udyneos.agentsoffice.office

enum class Hair { SHORT, SWEPT, BOB, BUN, LONG, PONYTAIL }

/** Satu tampilan karakter: gaya rambut, warna rambut, kemeja/rompi, dasi. Warna ARGB. */
data class Look(val hair: Hair, val hairColor: Long, val shirt: Long, val tie: Long)

/**
 * Delapan tampilan dasar, mengikuti sprite referensi: 4 kombinasi warna (hitam, marun, cokelat muda, indigo)
 * dikali 2 gaya rambut (baris atas pendek/bob, baris bawah cepol/panjang/kuncir/panjang).
 */
object Looks {
    private const val DARK = 0xFF2B2830
    private const val MAROON = 0xFF6E3B3F
    private const val BROWN = 0xFFA8644F
    private const val INDIGO = 0xFF41305E

    val all = listOf(
        Look(Hair.SHORT, DARK, 0xFF2E2B33, 0xFF2F5AA8),
        Look(Hair.SWEPT, MAROON, 0xFF8F8B8A, 0xFF7A3B2E),
        Look(Hair.BOB, BROWN, 0xFF3E2F63, 0xFF8A4FB0),
        Look(Hair.BOB, INDIGO, 0xFFABA7A1, 0xFF22222A),
        Look(Hair.BUN, DARK, 0xFF2E2B33, 0xFF2F5AA8),
        Look(Hair.LONG, MAROON, 0xFF8F8B8A, 0xFF7A3B2E),
        Look(Hair.PONYTAIL, BROWN, 0xFF3E2F63, 0xFF8A4FB0),
        Look(Hair.LONG, INDIGO, 0xFFABA7A1, 0xFF22222A),
    )

    const val COUNT = 8

    fun of(index: Int): Look = all[((index % COUNT) + COUNT) % COUNT]
}
