package com.elmendezz.gnirehtet

import android.Manifest
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SuggestionChip
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.delay
import java.text.DateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/** Visible Material 3 (Material You) GUI. The VPN itself lives in :core. */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 7)
        }
        setContent { GnirehtetTheme { GnirehtetScreen() } }
    }
}

@Composable
private fun GnirehtetTheme(content: @Composable () -> Unit) {
    val context = LocalContext.current
    val dark = isSystemInDarkTheme()
    val scheme = if (Build.VERSION.SDK_INT >= 31) {
        if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
    } else if (dark) darkColorScheme() else lightColorScheme()
    MaterialTheme(colorScheme = scheme, content = content)
}


/**
 * Blob orgánico en el centro lateral (borde derecho, sangrando fuera de la pantalla):
 * gira continuamente cambiando de forma, muy redondeado, sin contorno,
 * relleno con el color secundario del tema Material 3.
 */
@Composable
private fun AndroidBlob(modifier: Modifier = Modifier) {
    val transition = rememberInfiniteTransition(label = "androidBlob")
    val rotation by transition.animateFloat(
        initialValue = 0f, targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(14000, easing = LinearEasing)), label = "rotation"
    )
    val morph by transition.animateFloat(
        initialValue = 0f, targetValue = (2 * PI).toFloat(),
        animationSpec = infiniteRepeatable(tween(6000, easing = LinearEasing), RepeatMode.Restart),
        label = "morph"
    )
    val fillColor = MaterialTheme.colorScheme.secondary
    Canvas(modifier.size(200.dp)) {
        val cx = size.width / 2f
        val cy = size.height / 2f
        val base = minOf(cx, cy) * 0.94f
        val n = 14
        val rotRad = (rotation * PI / 180.0).toFloat()
        val points = (0 until n).map { i ->
            val a0 = (2.0 * PI * i / n).toFloat()
            val a = a0 + rotRad
            val r = base * (1f + 0.07f * sin(3f * a0 + morph) + 0.03f * cos(5f * a0 - morph * 1.7f))
            Offset(cx + r * cos(a), cy + r * sin(a))
        }
        val path = Path()
        val mid0 = Offset((points.last().x + points.first().x) / 2f, (points.last().y + points.first().y) / 2f)
        path.moveTo(mid0.x, mid0.y)
        for (i in 0 until n) {
            val p = points[i]
            val q = points[(i + 1) % n]
            val mid = Offset((p.x + q.x) / 2f, (p.y + q.y) / 2f)
            path.quadraticBezierTo(p.x, p.y, mid.x, mid.y)
        }
        path.close()
        drawPath(path, color = fillColor, alpha = 0.95f)
    }
}

private fun fmtBytes(n: Long): String = when {
    n < 1024 -> "$n B"
    n < 1024 * 1024 -> "%.1f KiB".format(Locale.US, n / 1024.0)
    n < 1024 * 1024 * 1024 -> "%.1f MiB".format(Locale.US, n / (1024.0 * 1024.0))
    else -> "%.2f GiB".format(Locale.US, n / (1024.0 * 1024.0 * 1024.0))
}

private fun fmtDuration(ms: Long): String {
    val s = (ms / 1000).toInt()
    return "%d:%02d:%02d".format(s / 3600, (s % 3600) / 60, s % 60)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun GnirehtetScreen() {
    val context = LocalContext.current
    var state by remember { mutableStateOf(GnirehtetService.getCurrentState()) }
    var relay by remember { mutableStateOf(GnirehtetService.isRelayConnected()) }
    var since by remember { mutableLongStateOf(GnirehtetService.getConnectedSince()) }
    var up by remember { mutableLongStateOf(0L) }
    var down by remember { mutableLongStateOf(0L) }
    var dns by remember { mutableStateOf(Prefs.getDnsServers(context)) }
    var routes by remember { mutableStateOf(Prefs.getRoutes(context)) }
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }

    val receiver = remember {
        object : BroadcastReceiver() {
            override fun onReceive(c: Context, intent: Intent) {
                state = intent.getStringExtra(GnirehtetService.EXTRA_STATE) ?: state
                relay = intent.getBooleanExtra(GnirehtetService.EXTRA_RELAY_CONNECTED, relay)
                since = intent.getLongExtra(GnirehtetService.EXTRA_CONNECTED_SINCE, since)
                up = intent.getLongExtra(GnirehtetService.EXTRA_BYTES_UP, up)
                down = intent.getLongExtra(GnirehtetService.EXTRA_BYTES_DOWN, down)
            }
        }
    }
    DisposableEffect(Unit) {
        val filter = IntentFilter(GnirehtetService.ACTION_STATE_CHANGED)
        if (Build.VERSION.SDK_INT >= 33) {
            context.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            @Suppress("DEPRECATION") context.registerReceiver(receiver, filter)
        }
        onDispose { context.unregisterReceiver(receiver) }
    }
    LaunchedEffect(state) {
        while (state != GnirehtetService.STATE_STOPPED) {
            now = System.currentTimeMillis()
            delay(1000)
        }
    }

    var pendingStart by remember { mutableStateOf(false) }
    val vpnLauncher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { res ->
        if (pendingStart && res.resultCode == android.app.Activity.RESULT_OK) {
            GnirehtetService.start(context, buildConfig(context, dns, routes))
        }
        pendingStart = false
    }

    fun connect() {
        Prefs.setDnsServers(context, dns.trim())
        Prefs.setRoutes(context, routes.trim())
        val prepare = VpnService.prepare(context)
        if (prepare == null) {
            GnirehtetService.start(context, buildConfig(context, dns, routes))
        } else {
            pendingStart = true
            vpnLauncher.launch(prepare)
        }
    }

    val running = state != GnirehtetService.STATE_STOPPED
    val (dot, statusText) = when (state) {
        GnirehtetService.STATE_CONNECTED -> Color(0xFF2E7D32) to "Conectado al relay del PC"
        GnirehtetService.STATE_DISCONNECTED -> Color(0xFFEF6C00) to "VPN activa · relay desconectado (reintentando…)"
        GnirehtetService.STATE_CONNECTING -> Color(0xFFEF6C00) to "Conectando…"
        else -> Color(0xFF9E9E9E) to "Desconectado"
    }

    Scaffold(
        topBar = { TopAppBar(title = { Text("Gnirehtet · elmendezz", fontWeight = FontWeight.Bold) }) }
    ) { padding ->
      Box(Modifier.padding(padding).fillMaxSize()) {
        AndroidBlob(
            Modifier.align(Alignment.CenterEnd)
                .offset(x = 52.dp)
                .alpha(0.88f)
        )
        Column(
            Modifier.padding(20.dp).fillMaxSize(),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            Card(Modifier.fillMaxWidth(), colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant)) {
                Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Box(Modifier.size(16.dp).clip(CircleShape).background(dot))
                        Text(statusText, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    }
                    if (running && since > 0) {
                        Text("Tiempo conectado: ${fmtDuration(now - since)}", style = MaterialTheme.typography.bodyMedium)
                        Text(
                            "Desde: ${DateFormat.getTimeInstance(DateFormat.MEDIUM).format(Date(since))}",
                            style = MaterialTheme.typography.bodySmall
                        )
                    }
                    Text("↑ Subida al PC: ${fmtBytes(up)}", style = MaterialTheme.typography.bodyMedium)
                    Text("↓ Bajada del PC: ${fmtBytes(down)}", style = MaterialTheme.typography.bodyMedium)
                    Text(
                        "El tráfico del teléfono sale por el cable USB hacia tu PC. " +
                            "Si se corta el cable o se cierra el relay, se reconecta solo.",
                        style = MaterialTheme.typography.bodySmall
                    )
                }
            }

            if (running) {
                Button(onClick = { GnirehtetService.stop(context) }, Modifier.fillMaxWidth().height(54.dp), shape = RoundedCornerShape(16.dp)) {
                    Text("Desconectar", style = MaterialTheme.typography.titleMedium)
                }
            } else {
                Button(onClick = { connect() }, Modifier.fillMaxWidth().height(54.dp), shape = RoundedCornerShape(16.dp)) {
                    Text("Conectar por USB", style = MaterialTheme.typography.titleMedium)
                }
            }

            Text("Servidor DNS", style = MaterialTheme.typography.titleSmall)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                SuggestionChip(onClick = { dns = "8.8.8.8" }, label = { Text("Google · 8.8.8.8") })
                SuggestionChip(onClick = { dns = "1.1.1.1" }, label = { Text("Cloudflare · 1.1.1.1") })
            }
            OutlinedTextField(
                value = dns, onValueChange = { dns = it },
                label = { Text("DNS (vacío = 8.8.8.8)") }, singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
            OutlinedTextField(
                value = routes, onValueChange = { routes = it },
                label = { Text("Rutas (vacío = todo el tráfico, ej. 192.168.1.0/24)") },
                singleLine = true, modifier = Modifier.fillMaxWidth()
            )
            FilledTonalButton(onClick = {
                Prefs.setDnsServers(context, dns.trim()); Prefs.setRoutes(context, routes.trim())
            }, Modifier.fillMaxWidth()) { Text("Guardar ajustes") }
            OutlinedButton(onClick = { GnirehtetService.stop(context) }, Modifier.fillMaxWidth()) {
                Text("Detener también desde el PC: usa «Detener» en la app de escritorio")
            }
            Spacer(Modifier.weight(1f))
            Text(
                "Abre la app Gnirehtet en el PC (Rust), enchufa el cable y pulsa Conectar.",
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }
      }
    }
}

private fun buildConfig(context: Context, dns: String, routes: String): VpnConfiguration {
    val dnsArr = if (dns.isBlank()) emptyArray<String>() else dns.split(",").map { it.trim() }.toTypedArray()
    val routesArr = if (routes.isBlank()) emptyArray<String>() else routes.split(",").map { it.trim() }.toTypedArray()
    return VpnConfiguration(Net.toInetAddresses(*dnsArr), Net.toCIDRs(*routesArr))
}
