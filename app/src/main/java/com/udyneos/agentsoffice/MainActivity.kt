package com.udyneos.agentsoffice

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.Scope
import com.udyneos.agentsoffice.google.GoogleAuth
import com.udyneos.agentsoffice.google.GoogleDocs
import com.udyneos.agentsoffice.office.OfficeScreen
import com.udyneos.agentsoffice.ui.AgentsTab
import com.udyneos.agentsoffice.ui.DataTab
import com.udyneos.agentsoffice.ui.DraftsTab
import com.udyneos.agentsoffice.ui.FloatingMenu
import com.udyneos.agentsoffice.ui.Panel
import com.udyneos.agentsoffice.ui.PanelScreen
import com.udyneos.agentsoffice.ui.SettingsTab
import com.udyneos.agentsoffice.ui.theme.AgentsOfficeTheme

class MainActivity : ComponentActivity(), GoogleAuth {
    private val vm: AppViewModel by viewModels()

    private var pendingOk: ((String) -> Unit)? = null
    private var pendingErr: ((String) -> Unit)? = null

    private val consent = registerForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { res ->
        try {
            val r = Identity.getAuthorizationClient(this).getAuthorizationResultFromIntent(res.data)
            val token = r.accessToken
            if (token != null) pendingOk?.invoke(token) else pendingErr?.invoke("Token kosong")
        } catch (e: ApiException) {
            pendingErr?.invoke(e.message ?: "Izin ditolak")
        }
    }

    override fun authorize(onToken: (String) -> Unit, onError: (String) -> Unit) {
        pendingOk = onToken
        pendingErr = onError
        val req = AuthorizationRequest.builder()
            .setRequestedScopes(listOf(Scope(GoogleDocs.SCOPE_DRIVE_FILE)))
            .build()
        Identity.getAuthorizationClient(this).authorize(req)
            .addOnSuccessListener { r ->
                val pi = r.pendingIntent
                val token = r.accessToken
                if (r.hasResolution() && pi != null) {
                    consent.launch(IntentSenderRequest.Builder(pi.intentSender).build())
                } else if (token != null) {
                    onToken(token)
                } else {
                    onError("Token kosong")
                }
            }
            .addOnFailureListener { onError(it.message ?: "Otorisasi gagal") }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        vm.googleAuth = this
        enableEdgeToEdge()
        setContent {
            AgentsOfficeTheme { App() }
        }
    }

    override fun onDestroy() {
        if (vm.googleAuth === this) vm.googleAuth = null
        super.onDestroy()
    }
}

@Composable
private fun App(vm: AppViewModel = viewModel()) {
    var panel by rememberSaveable { mutableStateOf<Panel?>(null) }

    BackHandler(enabled = panel != null) { panel = null }
    Box(Modifier.fillMaxSize()) {
        // Beranda: kantor 3D. Tombol melayang membuka Pengaturan, Artefak, Agen, dan Data.
        OfficeScreen(vm)
        FloatingMenu(onOpen = { panel = it }, modifier = Modifier.align(Alignment.CenterEnd).padding(end = 12.dp))
        panel?.let { p ->
            Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.surface) {
                PanelScreen(p.title, onBack = { panel = null }) { m ->
                    when (p) {
                        Panel.SETTINGS -> SettingsTab(vm, m)
                        Panel.ARTIFACTS -> DraftsTab(vm, m)
                        Panel.AGENTS -> AgentsTab(vm, m)
                        Panel.DATA -> DataTab(vm, m)
                    }
                }
            }
        }
    }
}
