package com.udyneos.agentsoffice.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.Groups
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.graphics.vector.ImageVector

/** Layar yang dibuka dari tombol melayang di atas tampilan 3D. */
enum class Panel(val title: String, val icon: ImageVector) {
    SETTINGS("Pengaturan", Icons.Outlined.Settings),
    ARTIFACTS("Artefak", Icons.Outlined.Description),
    AGENTS("Agen", Icons.Outlined.Groups),
    DATA("Data", Icons.Outlined.Lock),
}

@Composable
fun FloatingMenu(onOpen: (Panel) -> Unit, modifier: Modifier = Modifier) {
    var open by remember { mutableStateOf(false) }
    Column(modifier, horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        AnimatedVisibility(
            visible = open,
            enter = fadeIn() + expandVertically(),
            exit = fadeOut() + shrinkVertically(),
        ) {
            Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Panel.entries.forEach { panel ->
                    ExtendedFloatingActionButton(
                        onClick = { open = false; onOpen(panel) },
                        icon = { Icon(panel.icon, contentDescription = null) },
                        text = { Text(panel.title) },
                    )
                }
            }
        }
        FloatingActionButton(onClick = { open = !open }) {
            Icon(if (open) Icons.Filled.Close else Icons.Filled.Menu, contentDescription = "Menu")
        }
    }
}

/** Kerangka layar penuh untuk tiap panel: bilah judul dengan tombol kembali. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PanelScreen(title: String, onBack: () -> Unit, content: @Composable (Modifier) -> Unit) {
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(title) },
                navigationIcon = {
                    IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Kembali") }
                },
            )
        },
    ) { pad -> content(Modifier.padding(pad)) }
}
