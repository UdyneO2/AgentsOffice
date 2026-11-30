package com.udyneos.agentsoffice.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.udyneos.agentsoffice.AppViewModel
import com.udyneos.agentsoffice.data.AgentConfig
import com.udyneos.agentsoffice.data.AgentRuntime

@Composable
fun AgentsTab(vm: AppViewModel, modifier: Modifier = Modifier) {
    val agents by vm.agents.collectAsState()
    val runtime by vm.engine.runtime.collectAsState()
    var editing by remember { mutableStateOf<AgentConfig?>(null) }

    LazyColumn(
        modifier = modifier,
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Text("Agen", style = MaterialTheme.typography.headlineMedium)
            Text(
                "Ketuk agen untuk mengubah nama, peran, prompt, dan model.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        items(agents, key = { it.id }) { a ->
            val rt = runtime[a.id] ?: AgentRuntime()
            Card(
                modifier = Modifier.fillMaxWidth().clickable { editing = a },
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
            ) {
                Row(Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                    AgentAvatar(a, rt.state, size = 48.dp)
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f)) {
                        Text("${a.name} · ${a.role}", style = MaterialTheme.typography.titleSmall)
                        Text(a.room, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        Text(
                            a.prompt, style = MaterialTheme.typography.bodySmall,
                            maxLines = 2, overflow = TextOverflow.Ellipsis,
                        )
                        val over = listOfNotNull(a.provider, a.model).joinToString(" / ")
                        if (over.isNotEmpty()) Text("Override: $over", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary)
                    }
                    Switch(checked = a.enabled, onCheckedChange = { vm.saveAgent(a.copy(enabled = it)) })
                }
            }
        }
    }

    editing?.let { a ->
        EditAgentDialog(
            agent = a,
            onDismiss = { editing = null },
            onSave = { vm.saveAgent(it); editing = null },
            onReset = { vm.resetAgent(a.id); editing = null },
        )
    }
}

@Composable
private fun EditAgentDialog(agent: AgentConfig, onDismiss: () -> Unit, onSave: (AgentConfig) -> Unit, onReset: () -> Unit) {
    var name by remember { mutableStateOf(agent.name) }
    var role by remember { mutableStateOf(agent.role) }
    var prompt by remember { mutableStateOf(agent.prompt) }
    var provider by remember { mutableStateOf(agent.provider) }
    var model by remember { mutableStateOf(agent.model.orEmpty()) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Atur ${agent.emoji} ${agent.name}") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(name, { name = it }, label = { Text("Nama") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                OutlinedTextField(role, { role = it }, label = { Text("Peran") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                OutlinedTextField(prompt, { prompt = it }, label = { Text("System prompt") }, minLines = 4, modifier = Modifier.fillMaxWidth())
                Text("Provider khusus agen", style = MaterialTheme.typography.labelMedium)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(provider == null, { provider = null }, label = { Text("Global") })
                    FilterChip(provider == "gemini", { provider = "gemini" }, label = { Text("Gemini") })
                    FilterChip(provider == "9router", { provider = "9router" }, label = { Text("9router") })
                }
                OutlinedTextField(
                    model, { model = it }, label = { Text("Model khusus (kosong = ikut Settings)") },
                    singleLine = true, modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = {
                    onSave(
                        agent.copy(
                            name = name.trim().ifEmpty { agent.name },
                            role = role.trim(),
                            prompt = prompt.trim(),
                            provider = provider,
                            model = model.trim().ifEmpty { null },
                        )
                    )
                },
            ) { Text("Simpan") }
        },
        dismissButton = {
            Row {
                TextButton(onClick = onReset) { Text("Reset") }
                TextButton(onClick = onDismiss) { Text("Batal") }
            }
        },
    )
}
