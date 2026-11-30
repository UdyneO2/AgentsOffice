package com.udyneos.agentsoffice

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Dashboard
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.Groups
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.lifecycle.viewmodel.compose.viewModel
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.Scope
import com.udyneos.agentsoffice.google.GoogleAuth
import com.udyneos.agentsoffice.google.GoogleDocs
import com.udyneos.agentsoffice.office.OfficeScreen
import com.udyneos.agentsoffice.ui.AgentsTab
import com.udyneos.agentsoffice.ui.DashboardTab
import com.udyneos.agentsoffice.ui.DraftsTab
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

private data class TabItem(val label: String, val icon: ImageVector)

@Composable
private fun App(vm: AppViewModel = viewModel()) {
    val tabs = remember {
        listOf(
            TabItem("Dashboard", Icons.Outlined.Dashboard),
            TabItem("Agen", Icons.Outlined.Groups),
            TabItem("Draft", Icons.Outlined.Description),
            TabItem("Settings", Icons.Outlined.Settings),
        )
    }
    var selected by rememberSaveable { mutableIntStateOf(0) }
    var office by rememberSaveable { mutableStateOf(false) }

    BackHandler(enabled = office) { office = false }
    if (office) {
        OfficeScreen(vm, onClose = { office = false })
        return
    }

    Scaffold(
        bottomBar = {
            NavigationBar {
                tabs.forEachIndexed { i, t ->
                    NavigationBarItem(
                        selected = selected == i,
                        onClick = { selected = i },
                        icon = { Icon(t.icon, contentDescription = t.label) },
                        label = { Text(t.label) },
                    )
                }
            }
        },
    ) { pad ->
        val m = Modifier.padding(pad)
        when (selected) {
            0 -> DashboardTab(vm, m, onOpenOffice = { office = true })
            1 -> AgentsTab(vm, m)
            2 -> DraftsTab(vm, m)
            else -> SettingsTab(vm, m)
        }
    }
}
