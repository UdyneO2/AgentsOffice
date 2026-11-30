package com.udyneos.agentsoffice.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.udyneos.agentsoffice.AppViewModel
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

@Composable
fun DraftsTab(vm: AppViewModel, modifier: Modifier = Modifier) {
    val drafts by vm.engine.drafts.collectAsState()
    val google by vm.google.collectAsState()
    var openId by remember { mutableStateOf<String?>(null) }
    val clipboard = LocalClipboardManager.current
    val ctx = LocalContext.current
    val fmt = remember { SimpleDateFormat("dd MMM HH:mm", Locale.getDefault()) }

    LazyColumn(
        modifier = modifier,
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Text("Draft", style = MaterialTheme.typography.headlineMedium)
            Text(
                "Hasil generate dari semua agen.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        google?.let { g ->
            item {
                Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.secondaryContainer)) {
                    Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(g.message, style = MaterialTheme.typography.bodyMedium)
                        if (g.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                        Row {
                            g.url?.let { url ->
                                TextButton(onClick = {
                                    ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                                }) { Text("Buka Docs") }
                            }
                            if (!g.busy) TextButton(onClick = { vm.dismissGoogle() }) { Text("Tutup") }
                        }
                    }
                }
            }
        }
        if (drafts.isEmpty()) {
            item {
                Text(
                    "Belum ada draft.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        items(drafts, key = { it.id }) { d ->
            val open = openId == d.id
            Card(
                modifier = Modifier.fillMaxWidth().clickable { openId = if (open) null else d.id },
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
            ) {
                Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(d.title.ifBlank { "(tanpa judul)" }, style = MaterialTheme.typography.titleSmall)
                    Text(
                        "${d.agentName} · ${d.provider} · ${fmt.format(Date(d.createdAt))}",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (open) {
                        SelectionContainer { Text(d.content, style = MaterialTheme.typography.bodyMedium) }
                        Row {
                            TextButton(onClick = { clipboard.setText(AnnotatedString(d.content)) }) { Text("Salin") }
                            TextButton(onClick = {
                                val send = Intent(Intent.ACTION_SEND).apply {
                                    type = "text/plain"
                                    putExtra(Intent.EXTRA_TEXT, d.content)
                                }
                                ctx.startActivity(Intent.createChooser(send, "Bagikan draft"))
                            }) { Text("Bagikan") }
                            TextButton(onClick = { vm.exportToDocs(d) }) { Text("Ke Docs") }
                            TextButton(onClick = { vm.engine.deleteDraft(d.id); openId = null }) { Text("Hapus") }
                        }
                    } else {
                        Text(d.content, maxLines = 3, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        }
    }
}
