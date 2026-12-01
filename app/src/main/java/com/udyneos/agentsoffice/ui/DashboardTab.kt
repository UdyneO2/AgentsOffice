package com.udyneos.agentsoffice.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.outlined.ViewInAr
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.udyneos.agentsoffice.AppViewModel
import com.udyneos.agentsoffice.data.AgentRuntime
import com.udyneos.agentsoffice.data.AgentState
import com.udyneos.agentsoffice.engine.Skill
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DashboardTab(vm: AppViewModel, modifier: Modifier = Modifier, onOpenOffice: () -> Unit = {}) {
    val agents by vm.agents.collectAsState()
    val runtime by vm.engine.runtime.collectAsState()
    val pipeline by vm.engine.pipeline.collectAsState()
    val feed by vm.engine.feed.collectAsState()
    val active = agents.filter { it.enabled }

    var selectedId by rememberSaveable { mutableStateOf<String?>(null) }
    var input by rememberSaveable { mutableStateOf("") }
    val target = active.firstOrNull { it.id == selectedId } ?: active.firstOrNull()
    val targetBusy = target?.let { runtime[it.id]?.state?.busy } == true
    val fmt = remember { SimpleDateFormat("HH:mm:ss", Locale.getDefault()) }

    LazyColumn(
        modifier = modifier,
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Text("Kantor Agen", style = MaterialTheme.typography.headlineMedium)
            Text(
                "${active.count { runtime[it.id]?.state?.busy == true }} dari ${active.size} agen sedang bekerja",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        item {
            Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.primaryContainer)) {
                Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Kantor 3D", style = MaterialTheme.typography.titleMedium)
                        Text(
                            "Lihat agen berjalan, membaca, dan berpikir di ruangannya. Geser untuk memutar, dua jari untuk menggeser dan zoom.",
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                    Spacer(Modifier.width(12.dp))
                    Button(onClick = onOpenOffice) {
                        Icon(Icons.Outlined.ViewInAr, contentDescription = null)
                        Spacer(Modifier.width(6.dp))
                        Text("Buka")
                    }
                }
            }
        }

        pipeline?.let { p ->
            item {
                Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.tertiaryContainer)) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("Pipeline ${p.step} dari ${p.total}", style = MaterialTheme.typography.titleMedium)
                        Text(p.label, style = MaterialTheme.typography.bodyMedium)
                        Text(
                            p.idea,
                            style = MaterialTheme.typography.bodySmall,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        LinearProgressIndicator(
                            progress = { (p.step - 1f) / p.total },
                            modifier = Modifier.fillMaxWidth(),
                        )
                        TextButton(onClick = { vm.engine.cancelPipeline() }) { Text("Batalkan pipeline") }
                    }
                }
            }
        }

        item {
            Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer)) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("Beri tugas", style = MaterialTheme.typography.titleMedium)
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        items(active, key = { it.id }) { a ->
                            FilterChip(
                                selected = a.id == target?.id,
                                onClick = { selectedId = a.id },
                                label = { Text("${a.emoji} ${a.name}") },
                            )
                        }
                    }
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Skill.entries.forEach { s ->
                            AssistChip(onClick = { input = s.command + " " }, label = { Text(s.command) })
                        }
                    }
                    Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = input,
                            onValueChange = { input = it },
                            modifier = Modifier.weight(1f),
                            placeholder = {
                                val waiting = target != null && runtime[target.id]?.state == AgentState.WAITING
                                Text(if (waiting) "Jawab pertanyaan ${target?.name}…" else "Tugas, /perintah, atau /pipeline ide…")
                            },
                            maxLines = 5,
                            supportingText = {
                                val s = Skill.parse(input).skill
                                if (s != null) Text(s.hint)
                            },
                        )
                        FilledIconButton(
                            onClick = {
                                if (target != null) {
                                    vm.engine.submit(target, input)
                                    input = ""
                                }
                            },
                            enabled = target != null && !targetBusy && input.isNotBlank(),
                        ) { Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Kirim") }
                    }
                }
            }
        }

        item { Text("Status agen", style = MaterialTheme.typography.titleMedium) }
        items(active, key = { "s-" + it.id }) { a ->
            val rt = runtime[a.id] ?: AgentRuntime()
            Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow)) {
                Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        AgentAvatar(a, rt.state)
                        Spacer(Modifier.width(14.dp))
                        Column(Modifier.weight(1f)) {
                            Text("${a.name} · ${a.role}", style = MaterialTheme.typography.titleSmall)
                            Text(a.room, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            AnimatedContent(
                                targetState = rt.state.label + if (rt.message.isNotBlank()) " — ${rt.message}" else "",
                                transitionSpec = { fadeIn() togetherWith fadeOut() },
                                label = "msg",
                            ) { text ->
                                Text(
                                    text,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = if (rt.state == AgentState.ERROR) MaterialTheme.colorScheme.error
                                    else MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = if (rt.state == AgentState.WAITING) 8 else 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                    if (rt.state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                    if (rt.state == AgentState.WAITING) {
                        TextButton(onClick = { vm.engine.endSession(a) }) { Text("Akhiri dan ringkas") }
                    }
                }
            }
        }

        item { Text("Aktivitas terbaru", style = MaterialTheme.typography.titleMedium) }
        if (feed.isEmpty()) {
            item {
                Text(
                    "Belum ada aktivitas. Beri tugas ke salah satu agen.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        } else {
            items(feed.take(30)) { e ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(fmt.format(Date(e.time)), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.outline)
                    Text("${e.agentName}: ${e.text}", style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}
