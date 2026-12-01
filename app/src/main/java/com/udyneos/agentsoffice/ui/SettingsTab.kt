package com.udyneos.agentsoffice.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.udyneos.agentsoffice.AppViewModel

@Composable
fun SettingsTab(vm: AppViewModel, modifier: Modifier = Modifier) {
    val p = vm.prefs
    var provider by remember { mutableStateOf(p.provider) }
    var gKey by remember { mutableStateOf(p.geminiKey) }
    var gModel by remember { mutableStateOf(p.geminiModel) }
    var rUrl by remember { mutableStateOf(p.routerUrl) }
    var rKey by remember { mutableStateOf(p.routerKey) }
    var rModel by remember { mutableStateOf(p.routerModel) }
    var voice by remember { mutableStateOf(p.voice) }
    var saved by remember { mutableStateOf(false) }
    val google by vm.google.collectAsState()

    Column(
        modifier = modifier.verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Settings", style = MaterialTheme.typography.headlineMedium)

        Text("Provider default", style = MaterialTheme.typography.titleMedium)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(provider == "gemini", { provider = "gemini"; saved = false }, label = { Text("Gemini") })
            FilterChip(provider == "9router", { provider = "9router"; saved = false }, label = { Text("9router") })
        }

        Text("Gemini", style = MaterialTheme.typography.titleMedium)
        OutlinedTextField(
            gKey, { gKey = it; saved = false }, label = { Text("API key") }, singleLine = true,
            visualTransformation = PasswordVisualTransformation(), modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            gModel, { gModel = it; saved = false }, label = { Text("Model") }, singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )

        Text("9router", style = MaterialTheme.typography.titleMedium)
        OutlinedTextField(
            rUrl, { rUrl = it; saved = false }, label = { Text("Base URL (kompatibel OpenAI)") }, singleLine = true,
            modifier = Modifier.fillMaxWidth(),
            supportingText = { Text("Contoh: http://192.168.1.10:20128/v1") },
        )
        OutlinedTextField(
            rKey, { rKey = it; saved = false }, label = { Text("API key (opsional)") }, singleLine = true,
            visualTransformation = PasswordVisualTransformation(), modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            rModel, { rModel = it; saved = false }, label = { Text("Model") }, singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )

        Text("Profil niche dan suara", style = MaterialTheme.typography.titleMedium)
        OutlinedTextField(
            voice, { voice = it; saved = false }, minLines = 4, modifier = Modifier.fillMaxWidth(),
            label = { Text("Dipakai semua agen konten") },
            supportingText = {
                Text("Isi: apa yang kamu jual dan ke siapa, 3-4 tema, cara bicaramu (kontraksi, kata yang tidak pernah kamu pakai).")
            },
        )

        Button(
            onClick = {
                p.provider = provider
                p.geminiKey = gKey.trim(); p.geminiModel = gModel.trim()
                p.routerUrl = rUrl.trim(); p.routerKey = rKey.trim(); p.routerModel = rModel.trim()
                p.voice = voice.trim()
                saved = true
            },
            modifier = Modifier.fillMaxWidth(),
        ) { Text(if (saved) "Tersimpan ✓" else "Simpan") }

        Text("Google Workspace", style = MaterialTheme.typography.titleMedium)
        Text(
            "Dipakai /google-workspace dan tombol \"Ke Docs\" di tab Draft. Hanya meminta izin drive.file " +
                "(file yang dibuat aplikasi ini). Perlu OAuth client Android di Google Cloud; lihat SETUP_GOOGLE.md.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        OutlinedButton(onClick = { vm.testGoogle() }, modifier = Modifier.fillMaxWidth()) { Text("Tes koneksi Google") }
        google?.let { Text(it.message, style = MaterialTheme.typography.bodySmall) }

        Text(
            "Kunci API disimpan lokal di perangkat ini. Pada HP, 9router harus bisa dijangkau lewat jaringan " +
                "(localhost hanya berlaku jika 9router berjalan di HP yang sama).",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
