package com.udyneos.agentsoffice.ui

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import com.udyneos.agentsoffice.office.Hair
import com.udyneos.agentsoffice.office.Look
import kotlin.math.min

/** Sprite pixel 16x16 untuk daftar 2D; bentuknya sama dengan karakter 3D (kepala besar, mata, pipi, kemeja + dasi). */
@Composable
fun PixelAgent(look: Look, modifier: Modifier = Modifier) {
    Canvas(modifier) {
        val u = min(size.width, size.height) / 16f
        val ox = (size.width - u * 16f) / 2f
        val oy = (size.height - u * 16f) / 2f
        fun r(x: Int, y: Int, w: Int, h: Int, c: Color) {
            drawRect(c, Offset(ox + x * u, oy + y * u), Size(w * u, h * u))
        }

        val ol = Color(0xFF1B1F2E)
        val skin = Color(0xFFF2C79B)
        val blush = Color(0xFFE8A0A0)
        val navy = Color(0xFF1B1F33)
        val hair = Color(look.hairColor)

        // Kepala: kontur, wajah, rambut atas + poni.
        r(2, 1, 12, 10, ol)
        r(3, 3, 10, 7, skin)
        r(3, 2, 10, 2, hair)
        r(3, 4, 10, 1, hair)
        when (look.hair) {
            Hair.SHORT -> { r(3, 4, 1, 3, hair); r(12, 4, 1, 3, hair) }
            Hair.SWEPT -> { r(3, 4, 1, 3, hair); r(12, 4, 1, 3, hair); r(14, 3, 1, 3, hair) }
            Hair.BOB -> { r(2, 3, 2, 6, hair); r(12, 3, 2, 6, hair) }
            Hair.BUN -> { r(3, 4, 1, 3, hair); r(12, 4, 1, 3, hair); r(2, 0, 4, 2, hair) }
            Hair.LONG -> { r(2, 3, 2, 9, hair); r(12, 3, 2, 9, hair) }
            Hair.PONYTAIL -> { r(3, 4, 1, 3, hair); r(12, 4, 1, 3, hair); r(14, 3, 2, 8, hair) }
        }
        r(5, 6, 1, 2, ol)
        r(10, 6, 1, 2, ol)
        r(4, 8, 1, 1, blush)
        r(11, 8, 1, 1, blush)

        // Badan: kemeja, kerah putih, dasi, tangan terentang.
        r(4, 11, 8, 4, ol)
        r(5, 11, 6, 3, Color(look.shirt))
        r(7, 11, 2, 1, Color(0xFFF5F5F5))
        r(7, 12, 2, 2, Color(look.tie))
        r(2, 12, 2, 2, skin)
        r(12, 12, 2, 2, skin)

        // Kaki.
        r(5, 14, 2, 2, navy)
        r(9, 14, 2, 2, navy)
    }
}
