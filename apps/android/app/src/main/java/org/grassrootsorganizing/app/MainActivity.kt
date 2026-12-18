package org.grassrootsorganizing.app

import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Map
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.PersonAdd
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme {
                GrassrootsAndroidShell(
                    onVaultVisibilityChanged = { inVault ->
                        if (inVault) {
                            window.setFlags(
                                WindowManager.LayoutParams.FLAG_SECURE,
                                WindowManager.LayoutParams.FLAG_SECURE
                            )
                        } else {
                            window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
                        }
                    }
                )
            }
        }
    }
}

@Composable
private fun GrassrootsAndroidShell(onVaultVisibilityChanged: (Boolean) -> Unit) {
    val scope = rememberCoroutineScope()
    var selectedTab by remember { mutableIntStateOf(0) }
    var isEs by remember { mutableStateOf(false) }
    var podUrl by remember { mutableStateOf("http://10.0.2.2:8788") }
    var statusMsg by remember { mutableStateOf("") }
    var summary by remember { mutableStateOf<AndroidPodSummary?>(null) }

    val tabs = if (isEs) {
        listOf(
            "Inicio" to Icons.Default.Home,
            "Registro" to Icons.Default.PersonAdd,
            "Mapa" to Icons.Default.Map,
            "Hablar" to Icons.Default.Mic,
            "Bóveda" to Icons.Default.Lock
        )
    } else {
        listOf(
            "Home" to Icons.Default.Home,
            "Check-In" to Icons.Default.PersonAdd,
            "Map" to Icons.Default.Map,
            "Speak" to Icons.Default.Mic,
            "Vault" to Icons.Default.Lock
        )
    }

    DisposableEffect(selectedTab) {
        onVaultVisibilityChanged(selectedTab == 4)
        onDispose { }
    }

    Scaffold(
        bottomBar = {
            NavigationBar {
                tabs.forEachIndexed { index, (label, icon) ->
                    NavigationBarItem(
                        selected = selectedTab == index,
                        onClick = { selectedTab = index },
                        icon = { Icon(icon, contentDescription = label) },
                        label = { Text(label) }
                    )
                }
            }
        }
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .padding(18.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(
                    text = summary?.orgName ?: "GrassrootsCheck",
                    style = MaterialTheme.typography.titleLarge
                )
                OutlinedButton(onClick = { isEs = !isEs }) {
                    Text(if (isEs) "ES → EN" else "EN → ES")
                }
            }
            if (statusMsg.isNotBlank()) {
                Text(statusMsg, color = MaterialTheme.colorScheme.primary)
            }

            when (selectedTab) {
                0 -> {
                    OutlinedTextField(
                        value = podUrl,
                        onValueChange = { podUrl = it },
                        label = { Text(if (isEs) "URL del Pod" else "Pod URL") },
                        modifier = Modifier.fillMaxWidth()
                    )
                    Button(onClick = {
                        scope.launch {
                            PodClient.fetchState(podUrl, null)
                                .onSuccess {
                                    summary = it
                                    statusMsg = "Connected: ${it.orgName} (ZK=${it.zkMode})"
                                }
                                .onFailure { statusMsg = it.message ?: "Connection failed" }
                        }
                    }) {
                        Text(if (isEs) "Conectar al Pod" else "Connect to Pod")
                    }
                }
                1 -> {
                    var handle by remember { mutableStateOf("") }
                    var contact by remember { mutableStateOf("") }
                    var district by remember { mutableStateOf("") }
                    OutlinedTextField(value = handle, onValueChange = { handle = it }, label = { Text(if (isEs) "Nombre o Seudónimo" else "Name or Handle") }, modifier = Modifier.fillMaxWidth())
                    OutlinedTextField(value = contact, onValueChange = { contact = it }, label = { Text(if (isEs) "Contacto (Opcional)" else "Contact (Optional)") }, modifier = Modifier.fillMaxWidth())
                    OutlinedTextField(value = district, onValueChange = { district = it }, label = { Text(if (isEs) "Distrito / Zona" else "District / Zone") }, modifier = Modifier.fillMaxWidth())
                    Button(onClick = {
                        scope.launch {
                            PodClient.checkIn(podUrl, null, handle, contact, district, "on_the_fence", summary?.orgPk)
                                .onSuccess { statusMsg = "Checked in: $it" }
                                .onFailure { statusMsg = it.message ?: "Saved offline" }
                        }
                    }) {
                        Text(if (isEs) "Registrar (Cero-Datos)" else "Check In (Zero-Data)")
                    }
                }
                2 -> {
                    Text(
                        if (isEs) "Mapa de Caminata y Paquetes de Campo (cifrados por dispositivo, expiran en 24h)."
                        else "Walk Map & Device-Wrapped Turf Packets (24h auto-expiry, zero master list exposure).",
                        style = MaterialTheme.typography.bodyLarge
                    )
                }
                3 -> {
                    var running by remember { mutableStateOf(false) }
                    var secs by remember { mutableIntStateOf(180) }
                    var draft by remember { mutableStateOf("") }
                    LaunchedEffect(running) {
                        while (running && secs > 0) {
                            delay(1000)
                            secs--
                        }
                    }
                    Text("${secs / 60}:${(secs % 60).toString().padStart(2, '0')}", style = MaterialTheme.typography.displaySmall)
                    OutlinedTextField(value = draft, onValueChange = { draft = it }, label = { Text(if (isEs) "Borrador de Testimonio" else "Testimony Draft") }, modifier = Modifier.fillMaxWidth())
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button(onClick = { running = !running }) { Text(if (running) "Pause" else "Start 3-Min Timer") }
                        OutlinedButton(onClick = { running = false; secs = 180 }) { Text("Reset") }
                    }
                }
                4 -> {
                    Text(
                        if (isEs) "Bóveda Ring 3 activa: FLAG_SECURE bloquea capturas de pantalla."
                        else "Ring 3 Vault active: FLAG_SECURE blocks Android screenshots & screen recordings.",
                        style = MaterialTheme.typography.bodyLarge
                    )
                    Button(onClick = {
                        val kp = RustBridge.zkGenerateKeypairJson()
                        statusMsg = if (kp != null) "Device P-256 Keypair Ready" else "FFI not loaded"
                    }) {
                        Text(if (isEs) "Generar Clave P-256" else "Generate Device P-256 Key")
                    }
                }
            }
        }
    }
}
