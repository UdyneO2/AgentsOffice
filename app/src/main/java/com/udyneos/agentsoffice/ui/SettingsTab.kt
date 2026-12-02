package com.udyneos.agentsoffice.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.udyneos.agentsoffice.AppViewModel
import com.udyneos.agentsoffice.engine.Swipe
import com.udyneos.agentsoffice.llm.ModelInfo

/** Pengaturan: provider, kunci API (dengan tombol untuk mendapatkannya), daftar model dari provider, profil suara, riset. */
@Composable
fun SettingsTab(vm: AppViewModel, modifier: Modifier = Modifier) {
    val p = vm.prefs
    // Setiap ubahan langsung ditulis ke Prefs, supaya tombol "Ambil daftar model" memakai kunci yang baru diketik.
    var provider by remember { mutableStateOf(p.provider) }
    var gKey by remember { mutableStateOf(p.geminiKey) }
    var gModel by remember { mutableStateOf(p.geminiModel) }
    var rUrl by remember { mutableStateOf(p.routerUrl) }
    var rKey by remember { mutableStateOf(p.routerKey) }
    var rModel by remember { mutableStateOf(p.routerModel) }
    var oKey by remember { mutableStateOf(p.openrouterKey) }
    var oModel by remember { mutableStateOf(p.openrouterModel) }
    var voice by remember { mutableStateOf(p.voice) }
    var search by remember { mutableStateOf(p.geminiSearch) }
    var research by remember { mutableStateOf(p.researchData) }
    val google by vm.google.collectAsState()
    val uri = LocalUriHandler.current

    Column(
        modifier = modifier.verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Provider default", style = MaterialTheme.typography.titleMedium)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("openrouter" to "OpenRouter", "9router" to "9router", "gemini" to "Gemini").forEach { (id, label) ->
                FilterChip(provider == id, { provider = id; p.provider = id }, label = { Text(label) })
            }
        }
        Text(
            "Tiap agen bisa memakai provider dan model lain di pengaturannya (Agen).",
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )

        ProviderCard("OpenRouter") {
            KeyField("API key", oKey) { oKey = it; p.openrouterKey = it }
            Button(onClick = { uri.openUri("https://openrouter.ai/keys") }) { Text("Dapatkan API") }
            ModelField(vm, "openrouter", oModel) { oModel = it; p.openrouterModel = it }
        }

        ProviderCard("9router") {
            OutlinedTextField(
                rUrl, { rUrl = it; p.routerUrl = it }, label = { Text("Base URL (kompatibel OpenAI)") }, singleLine = true,
                modifier = Modifier.fillMaxWidth(),
                supportingText = { Text("Contoh: http://192.168.1.10:20128/v1. localhost hanya berlaku bila 9router jalan di HP ini.") },
            )
            KeyField("API key", rKey) { rKey = it; p.routerKey = it }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = { uri.openUri(rUrl.trim().trimEnd('/').removeSuffix("/v1") + "/dashboard") }) { Text("Dapatkan API") }
                TextButton(onClick = { uri.openUri("https://github.com/decolua/9router") }) { Text("Panduan 9router") }
            }
            Text(
                "\"Dapatkan API\" membuka dashboard 9router di alamat di atas; buat kunci di sana, lalu tempel ke sini.",
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            ModelField(vm, "9router", rModel) { rModel = it; p.routerModel = it }
        }

        ProviderCard("Gemini") {
            KeyField("API key", gKey) { gKey = it; p.geminiKey = it }
            Button(onClick = { uri.openUri("https://aistudio.google.com/apikey") }) { Text("Dapatkan API") }
            ModelField(vm, "gemini", gModel) { gModel = it; p.geminiModel = it }
        }

        HorizontalDivider()
        Text("Profil niche dan suara", style = MaterialTheme.typography.titleMedium)
        OutlinedTextField(
            voice, { voice = it; p.voice = it }, minLines = 4, modifier = Modifier.fillMaxWidth(),
            label = { Text("Niche, audiens, gaya bicara, kata terlarang") },
            supportingText = { Text("Dibaca semua agen konten. Data pribadi (rekening, no WA) taruh di Data, bukan di sini.") },
        )

        Text("Riset web", style = MaterialTheme.typography.titleMedium)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Switch(search, { search = it; p.geminiSearch = it })
            Text("Google Search untuk agen riset (Gemini saja)", style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        }
        Text(
            "Bila aktif dan provider agen riset adalah Gemini, agen mencari di web dan sumbernya dicantumkan di hasil. " +
                "Di provider lain pencarian tidak tersedia; riset kembali ke hipotesis. Sumber perlu kamu periksa sendiri.",
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        OutlinedTextField(
            research, { research = it; p.researchData = it.trim() }, minLines = 4, modifier = Modifier.fillMaxWidth(),
            label = { Text("Data reel tempelan (TSV)") },
            supportingText = {
                val n = remember(research) { if (research.isBlank()) 0 else Swipe.analyse(research)?.rows?.size ?: -1 }
                Text(
                    when {
                        n == 0 -> "Kolom dipisah TAB: account, followers, median, views, hook. Hanya views dan hook yang wajib."
                        n < 0 -> "Tidak ada baris yang bisa dibaca. Pastikan dipisah TAB dan ada views dan hook."
                        else -> "$n reel terbaca. Dirangking lokal berdasarkan views dibagi median akun."
                    },
                )
            },
        )

        HorizontalDivider()
        Text("Google Docs", style = MaterialTheme.typography.titleMedium)
        Text(
            "Menyimpan hasil ke Google Docs memakai izin drive.file (hanya file yang dibuat aplikasi ini). " +
                "Perlu OAuth client Android di Google Cloud; lihat SETUP_GOOGLE.md.",
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        OutlinedButton(onClick = { vm.testGoogle() }, modifier = Modifier.fillMaxWidth()) { Text("Tes koneksi Google") }
        google?.let { Text(it.message, style = MaterialTheme.typography.bodySmall) }

        Text(
            "Kunci API disimpan di penyimpanan privat aplikasi ini (tidak dienkripsi tambahan). Hanya tab Data yang dienkripsi dengan Keystore.",
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun ProviderCard(title: String, content: @Composable () -> Unit) {
    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            content()
        }
    }
}

@Composable
private fun KeyField(label: String, value: String, onValue: (String) -> Unit) {
    OutlinedTextField(
        value, onValue, label = { Text(label) }, singleLine = true,
        visualTransformation = PasswordVisualTransformation(), modifier = Modifier.fillMaxWidth(),
    )
}

@Composable
private fun ModelField(vm: AppViewModel, provider: String, value: String, onValue: (String) -> Unit) {
    val models by vm.models.collectAsState()
    val status by vm.modelStatus.collectAsState()
    var pick by remember { mutableStateOf(false) }
    val list = models[provider].orEmpty()
    OutlinedTextField(
        value, onValue, label = { Text("Model") }, singleLine = true, modifier = Modifier.fillMaxWidth(),
        supportingText = {
            Text(status[provider] ?: if (list.isEmpty()) "Belum ada daftar. Tekan Ambil daftar model." else "${list.size} model tersimpan")
        },
    )
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = { vm.fetchModels(provider) }) { Text("Ambil daftar model") }
        OutlinedButton(onClick = { pick = true }, enabled = list.isNotEmpty()) { Text("Pilih model") }
    }
    if (pick) ModelPickerDialog(list, onDismiss = { pick = false }, onPick = { onValue(it.id); pick = false })
}

/** Dialog pilih model dengan pencarian. Modalitas input/output ditampilkan bila provider menyebutkannya. */
@Composable
fun ModelPickerDialog(models: List<ModelInfo>, onDismiss: () -> Unit, onPick: (ModelInfo) -> Unit) {
    var q by remember { mutableStateOf("") }
    val shown = remember(q, models) {
        val t = q.trim().lowercase()
        if (t.isEmpty()) models else models.filter { it.id.lowercase().contains(t) || it.name.lowercase().contains(t) }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Pilih model (${shown.size})") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(q, { q = it }, singleLine = true, label = { Text("Cari") }, modifier = Modifier.fillMaxWidth())
                LazyColumn(Modifier.heightIn(max = 380.dp)) {
                    items(shown.take(300), key = { it.id }) { m ->
                        Column(Modifier.fillMaxWidth().clickable { onPick(m) }.padding(vertical = 8.dp)) {
                            Text(m.name, style = MaterialTheme.typography.bodyMedium)
                            Text(m.id, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            val mods = m.inputs.filter { it != "text" }
                            if (mods.isNotEmpty() || m.outputs.any { it != "text" }) {
                                Text(
                                    "masuk: ${m.inputs.joinToString()}  keluar: ${m.outputs.joinToString()}",
                                    style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary,
                                )
                            }
                        }
                        HorizontalDivider()
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Tutup") } },
    )
}
