package com.udyneos.agentsoffice.ui

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.udyneos.agentsoffice.data.AgentConfig
import com.udyneos.agentsoffice.data.AgentState
import com.udyneos.agentsoffice.office.Looks

/** Avatar 2D beranimasi per state. Phase 2 menggantikannya dengan karakter di scene 3D. */
@Composable
fun AgentAvatar(agent: AgentConfig, state: AgentState, size: Dp = 56.dp) {
    val t = rememberInfiniteTransition(label = "avatar")
    val bounce by t.animateFloat(
        0f, -10f,
        infiniteRepeatable(tween(320, easing = FastOutSlowInEasing), RepeatMode.Reverse), label = "bounce",
    )
    val pulse by t.animateFloat(
        0.92f, 1.14f,
        infiniteRepeatable(tween(650), RepeatMode.Reverse), label = "pulse",
    )
    val sway by t.animateFloat(
        -7f, 7f,
        infiniteRepeatable(tween(480), RepeatMode.Reverse), label = "sway",
    )

    val mod = Modifier.graphicsLayer {
        when (state) {
            AgentState.WALKING -> { translationY = bounce; translationX = sway * 0.6f }
            AgentState.THINKING -> { scaleX = pulse; scaleY = pulse }
            AgentState.READING -> rotationZ = sway
            AgentState.WRITING -> translationX = sway
            else -> Unit
        }
    }

    Box(contentAlignment = Alignment.BottomEnd) {
        Box(
            modifier = mod
                .size(size)
                .clip(CircleShape)
                .background(Color(agent.color).copy(alpha = if (agent.enabled) 0.32f else 0.12f)),
            contentAlignment = Alignment.Center,
        ) {
            PixelAgent(Looks.of(agent.look), Modifier.fillMaxSize().padding(size * 0.06f))
        }
        if (state != AgentState.IDLE) {
            Surface(
                shape = CircleShape,
                color = MaterialTheme.colorScheme.surfaceContainerHighest,
                tonalElevation = 2.dp,
                modifier = Modifier.size(size * 0.42f),
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Text(state.emoji, fontSize = (size.value * 0.26f).sp)
                }
            }
        }
    }
}
