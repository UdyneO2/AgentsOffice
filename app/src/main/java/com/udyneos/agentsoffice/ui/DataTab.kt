package com.udyneos.agentsoffice.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.unit.dp
import com.udyneos.agentsoffice.AppViewModel
import com.udyneos.agentsoffice.data.DataItem
import java.util.UUID

private val SUGGESTIONS = listOf("Niche", "Audiens", "Nama bisnis", "Rekening", "No WA", "Email", "Alamat", "Link toko")

/** Tab Data: bahan yang sesekali diminta agen (niche, rekening, no WA, dll). Nilainya dienkripsi di perangkat. */
@OptIn(ExperimentalLayoutApi::class, ExperimentalFoundationApi::class)
@Composable
fun DataTab(vm: AppViewModel, modifier: Modifier = Modifier) {
    val items by vm.data.collectAsState()
    var editing by remember { mutableStateOf<DataItem?>(null) }
    var revealed by remember { mutableStateOf(setOf<String>()) }

    LazyColumn(modifier = modifier, contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item {
            Text(
                "Simpan data yang kadang diminta agen. Nilainya dienkripsi dengan Keystore di perangkat ini. " +
                    "Data hanya dikirim ke model bila kamu menyetujuinya.",
                style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
                SUGGESTIONS.forEach { s ->
                    AssistChip(onClick = { editing = DataItem(UUID.randomUUID().toString(), s, "") }, label = { Text("+ $s") })
                }
            }
            Button(
                onClick = { editing = DataItem(UUID.randomUUID().toString(), "", "") },
                modifier = Modifier.padding(top = 8.dp),
            ) { Text("Tambah data") }
        }
        if (items.isEmpty()) {
            item { Text("Belum ada data.", style = MaterialTheme.typography.bodyMedium) }
        }
        items(items, key = { it.id }) { d ->
            val shown = d.id in revealed
            Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow)) {
                Row(Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(d.label.ifBlank { "(tanpa label)" }, style = MaterialTheme.typography.titleSmall)
                        Text(
                            if (shown) d.value.ifBlank { "(kosong)" } else if (d.value.isBlank()) "(kosong)" else "••••••••",
                            style = MaterialTheme.typography.bodyMedium,
                        )
                        if (d.note.isNotBlank()) Text(d.note, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    TextButton(onClick = { revealed = if (shown) revealed - d.id else revealed + d.id }) { Text(if (shown) "Sembunyi" else "Lihat") }
                    TextButton(onClick = { editing = d }) { Text("Ubah") }
                }
            }
        }
    }

    editing?.let { d ->
        var label by remember(d.id) { mutableStateOf(d.label) }
        var value by remember(d.id) { mutableStateOf(d.value) }
        var note by remember(d.id) { mutableStateOf(d.note) }
        val exists = items.any { it.id == d.id }
        AlertDialog(
            onDismissRequest = { editing = null },
            title = { Text(if (exists) "Ubah data" else "Data baru") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(label, { label = it }, label = { Text("Label") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                    OutlinedTextField(value, { value = it }, label = { Text("Nilai") }, minLines = 2, modifier = Modifier.fillMaxWidth())
                    OutlinedTextField(
                        note, { note = it }, label = { Text("Catatan (kapan boleh dipakai)") }, singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            },
            confirmButton = {
                TextButton(
                    onClick = { vm.saveDataItem(DataItem(d.id, label.trim(), value.trim(), note.trim())); editing = null },
                    enabled = label.isNotBlank(),
                ) { Text("Simpan") }
            },
            dismissButton = {
                Row {
                    if (exists) TextButton(onClick = { vm.deleteDataItem(d.id); editing = null }) { Text("Hapus") }
                    TextButton(onClick = { editing = null }) { Text("Batal") }
                }
            },
        )
    }
}
