package com.udyneos.agentsoffice.ui

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.udyneos.agentsoffice.AppViewModel
import com.udyneos.agentsoffice.data.AgentConfig
import com.udyneos.agentsoffice.data.AgentRuntime
import com.udyneos.agentsoffice.data.Defaults
import com.udyneos.agentsoffice.data.Rank

private fun readText(ctx: Context, uri: Uri): Pair<String, String>? = runCatching {
    var name = "skill"
    ctx.contentResolver.query(uri, null, null, null, null)?.use { c ->
        val i = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
        if (i >= 0 && c.moveToFirst()) name = c.getString(i) ?: name
    }
    val text = ctx.contentResolver.openInputStream(uri)?.bufferedReader()?.use { it.readText() } ?: return null
    name to text
}.getOrNull()

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AgentsTab(vm: AppViewModel, modifier: Modifier = Modifier) {
    val ctx = LocalContext.current
    val agents by vm.agents.collectAsState()
    val skills by vm.skills.collectAsState()
    val runtime by vm.engine.runtime.collectAsState()
    var editing by remember { mutableStateOf<AgentConfig?>(null) }
    var notice by remember { mutableStateOf<String?>(null) }
    var confirmTemplate by remember { mutableStateOf(false) }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        val r = readText(ctx, uri)
        notice = if (r == null) "File tidak bisa dibaca." else {
            val doc = vm.importSkill(r.first, r.second)
            "Skill \"${doc.name}\" ditambahkan. Aktifkan di pengaturan agen."
        }
    }

    LazyColumn(modifier = modifier, contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item {
            Text(
                "Atur tim: tambah, hapus, ubah nama dan tugas, tentukan peran, hubungan, dan skill tiap agen.",
                style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
                Button(onClick = {
                    val a = vm.addAgent()
                    if (a == null) notice = "Batas tercapai: maks ${vm.maxAgents} agen, 6 agen per ruangan, 8 ruangan (2 lantai)." else editing = a
                }) { Text("Tambah agen") }
                OutlinedButton(onClick = { confirmTemplate = true }) { Text("Template Tim Instagram") }
            }
            notice?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(top = 6.dp)) }
        }

        item { Text("Pustaka skill (skill.md)", style = MaterialTheme.typography.titleMedium) }
        item {
            OutlinedButton(onClick = { picker.launch(arrayOf("*/*")) }) { Text("Impor skill.md") }
        }
        if (skills.isEmpty()) {
            item {
                Text(
                    "Belum ada skill. Impor file SKILL.md (frontmatter name dan description opsional), lalu aktifkan per agen.",
                    style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        items(skills, key = { "sk-" + it.id }) { s ->
            Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow)) {
                Row(Modifier.padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(s.name, style = MaterialTheme.typography.titleSmall)
                        if (s.description.isNotBlank()) {
                            Text(s.description, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        }
                        Text("${s.content.length} karakter", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.outline)
                    }
                    TextButton(onClick = { vm.deleteSkill(s.id) }) { Text("Hapus") }
                }
            }
        }

        item { HorizontalDivider(Modifier.padding(top = 4.dp)) }
        item { Text("Agen (${agents.size})", style = MaterialTheme.typography.titleMedium) }
        items(agents.sortedBy { it.rank.ordinal }, key = { it.id }) { a ->
            val rt = runtime[a.id] ?: AgentRuntime()
            Card(
                modifier = Modifier.fillMaxWidth().clickable { editing = a },
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
            ) {
                Row(Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                    AgentAvatar(a, rt.state, size = 48.dp)
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f)) {
                        Text("${a.rank.emoji} ${a.name} · ${a.role}", style = MaterialTheme.typography.titleSmall)
                        Text(
                            "${a.rank.label} · ${a.room}", style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        val to = a.links.mapNotNull { id -> agents.firstOrNull { it.id == id }?.name }
                        if (to.isNotEmpty()) Text("Meneruskan ke: ${to.joinToString()}", style = MaterialTheme.typography.bodySmall)
                        if (a.skills.isNotEmpty()) Text("${a.skills.size} skill aktif", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary)
                        val over = listOfNotNull(a.provider, a.model).joinToString(" / ")
                        if (over.isNotEmpty()) Text("Override: $over", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary)
                    }
                    Switch(checked = a.enabled, onCheckedChange = { vm.saveAgent(a.copy(enabled = it)) })
                }
            }
        }
    }

    editing?.let { a ->
        // Ambil versi terbaru dari daftar bila agen masih ada.
        val current = agents.firstOrNull { it.id == a.id } ?: a
        EditAgentScreen(
            vm = vm, agent = current, agents = agents,
            onDismiss = { editing = null },
            onSave = { vm.saveAgent(it); editing = null },
            onDelete = { vm.deleteAgent(a.id); editing = null },
            onReset = { vm.resetAgent(a.id); editing = null },
        )
    }

    if (confirmTemplate) {
        AlertDialog(
            onDismissRequest = { confirmTemplate = false },
            title = { Text("Pakai template Tim Instagram?") },
            text = { Text("Semua agen sekarang diganti dengan 8 agen template (Pandu sebagai leader, Hana dan Eka co leader). Pustaka skill tidak berubah.") },
            confirmButton = { TextButton(onClick = { vm.applyInstagramTemplate(); confirmTemplate = false }) { Text("Ganti") } },
            dismissButton = { TextButton(onClick = { confirmTemplate = false }) { Text("Batal") } },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun EditAgentScreen(
    vm: AppViewModel,
    agent: AgentConfig,
    agents: List<AgentConfig>,
    onDismiss: () -> Unit,
    onSave: (AgentConfig) -> Unit,
    onDelete: () -> Unit,
    onReset: () -> Unit,
) {
    val skills by vm.skills.collectAsState()
    val models by vm.models.collectAsState()
    var name by remember { mutableStateOf(agent.name) }
    var role by remember { mutableStateOf(agent.role) }
    var room by remember { mutableStateOf(agent.room) }
    var emoji by remember { mutableStateOf(agent.emoji) }
    var rank by remember { mutableStateOf(agent.rank) }
    var prompt by remember { mutableStateOf(agent.prompt) }
    var handler by remember { mutableStateOf(agent.handler) }
    var provider by remember { mutableStateOf(agent.provider) }
    var model by remember { mutableStateOf(agent.model.orEmpty()) }
    var look by remember { mutableStateOf(agent.look) }
    var links by remember { mutableStateOf(agent.links) }
    var active by remember { mutableStateOf(agent.skills) }
    var pick by remember { mutableStateOf(false) }
    var roomErr by remember { mutableStateOf<String?>(null) }
    var confirmDelete by remember { mutableStateOf(false) }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxSize().systemBarsPadding(), color = MaterialTheme.colorScheme.surface) {
            Column {
                Row(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("Atur ${agent.emoji} ${agent.name}", style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
                    TextButton(onClick = onDismiss) { Text("Batal") }
                    Button(
                        onClick = {
                            val newRoom = room.trim().ifEmpty { agent.room }
                            val err = vm.roomError(agent.id, newRoom)
                            if (err != null) roomErr = err else onSave(
                                agent.copy(
                                    name = name.trim().ifEmpty { agent.name }, role = role.trim(), room = room.trim().ifEmpty { agent.room },
                                    emoji = emoji.trim().ifEmpty { agent.emoji }, rank = rank, prompt = prompt.trim(), handler = handler.trim(),
                                    provider = provider, model = model.trim().ifEmpty { null }, look = look,
                                    links = links.filter { id -> agents.any { it.id == id } }, skills = active,
                                )
                            )
                        },
                    ) { Text("Simpan") }
                }
                HorizontalDivider()
                Column(
                    Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    OutlinedTextField(name, { name = it }, label = { Text("Nama") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                    OutlinedTextField(role, { role = it }, label = { Text("Nama tugas") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            room, { room = it; roomErr = null }, label = { Text("Ruangan (maks 6 agen)") }, singleLine = true,
                            isError = roomErr != null, supportingText = roomErr?.let { e -> { Text(e) } },
                            modifier = Modifier.weight(1f),
                        )
                        OutlinedTextField(emoji, { emoji = it }, label = { Text("Emoji") }, singleLine = true, modifier = Modifier.width(96.dp))
                    }

                    Text("Peran", style = MaterialTheme.typography.titleSmall)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Rank.entries.forEach { r -> FilterChip(rank == r, { rank = r }, label = { Text("${r.emoji} ${r.label}") }) }
                    }
                    Text(
                        "Leader memegang tugas utama dan memecahnya. Co leader dan staf melanjutkan perintah dari leader memakai handler masing-masing.",
                        style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )

                    Text("Rupa karakter", style = MaterialTheme.typography.titleSmall)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        (0 until 8).forEach { i -> FilterChip(look == i, { look = i }, label = { Text("${i + 1}") }) }
                    }

                    OutlinedTextField(prompt, { prompt = it }, label = { Text("System prompt (keahlian agen)") }, minLines = 4, modifier = Modifier.fillMaxWidth())
                    OutlinedTextField(
                        handler, { handler = it }, label = { Text("Handler (cara menangani tugas dari agen lain)") },
                        minLines = 3, modifier = Modifier.fillMaxWidth(),
                        supportingText = { Text("Contoh: ambil bagian tugasmu, kerjakan, kembalikan hasil siap pakai tanpa pembuka.") },
                    )

                    Text("Meneruskan tugas ke", style = MaterialTheme.typography.titleSmall)
                    val others = agents.filter { it.id != agent.id }
                    if (others.isEmpty()) Text("Belum ada agen lain.", style = MaterialTheme.typography.bodySmall)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        others.forEach { o ->
                            FilterChip(
                                o.id in links,
                                { links = if (o.id in links) links - o.id else links + o.id },
                                label = { Text("${o.rank.emoji} ${o.name}") },
                            )
                        }
                    }

                    Text("Skill aktif", style = MaterialTheme.typography.titleSmall)
                    if (skills.isEmpty()) Text("Belum ada skill. Impor skill.md dulu di layar Agen.", style = MaterialTheme.typography.bodySmall)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        skills.forEach { s ->
                            FilterChip(s.id in active, { active = if (s.id in active) active - s.id else active + s.id }, label = { Text(s.name) })
                        }
                    }

                    Text("Provider dan model khusus agen", style = MaterialTheme.typography.titleSmall)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        FilterChip(provider == null, { provider = null }, label = { Text("Global") })
                        listOf("openrouter" to "OpenRouter", "9router" to "9router", "gemini" to "Gemini").forEach { (id, label) ->
                            FilterChip(provider == id, { provider = id }, label = { Text(label) })
                        }
                    }
                    OutlinedTextField(
                        model, { model = it }, label = { Text("Model (kosong = ikut Pengaturan)") },
                        singleLine = true, modifier = Modifier.fillMaxWidth(),
                    )
                    val listProvider = provider ?: vm.prefs.provider
                    OutlinedButton(onClick = { pick = true }, enabled = models[listProvider].orEmpty().isNotEmpty()) {
                        Text("Pilih dari daftar $listProvider")
                    }

                    HorizontalDivider()
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (Defaults.agents().any { it.id == agent.id }) OutlinedButton(onClick = onReset) { Text("Reset ke bawaan") }
                        OutlinedButton(onClick = { confirmDelete = true }) { Text("Hapus agen") }
                    }
                }
            }
        }
    }

    if (pick) {
        ModelPickerDialog(models[provider ?: vm.prefs.provider].orEmpty(), onDismiss = { pick = false }, onPick = { model = it.id; pick = false })
    }
    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("Hapus ${agent.name}?") },
            text = { Text("Agen dan hubungannya dihapus. Artefak yang sudah dibuat tetap ada.") },
            confirmButton = { TextButton(onClick = { confirmDelete = false; onDelete() }) { Text("Hapus") } },
            dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text("Batal") } },
        )
    }
}
