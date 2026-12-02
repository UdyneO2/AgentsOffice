package com.udyneos.agentsoffice.office

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.udyneos.agentsoffice.AppViewModel
import com.udyneos.agentsoffice.data.AgentRuntime
import com.udyneos.agentsoffice.data.AgentState
import com.udyneos.agentsoffice.data.Rank
import io.github.sceneview.Scene
import io.github.sceneview.math.Position
import io.github.sceneview.rememberCameraNode
import io.github.sceneview.rememberEngine
import io.github.sceneview.rememberMaterialLoader
import io.github.sceneview.rememberNodes

@Composable
fun OfficeScreen(vm: AppViewModel, onClose: (() -> Unit)? = null) {
    val agents by vm.agents.collectAsState()
    val runtime by vm.engine.runtime.collectAsState()
    val pipeline by vm.engine.pipeline.collectAsState()
    val team by vm.engine.team.collectAsState()
    val runtimeNow by rememberUpdatedState(runtime)

    val engine = rememberEngine()
    val materialLoader = rememberMaterialLoader(engine)
    val cameraNode = rememberCameraNode(engine) { position = Position(0f, 20f, 14f) }
    // Dunia dibangun ulang saat daftar agen berubah (tambah, hapus, ganti rupa).
    val agentKey = agents.joinToString(",") { it.id + ":" + it.look + ":" + it.room + ":" + it.color }
    val world = remember(engine, materialLoader, agentKey) { OfficeWorld(engine, materialLoader, agents) }
    val childNodes = rememberNodes { addAll(world.nodes) }
    LaunchedEffect(world) {
        childNodes.clear()
        childNodes.addAll(world.nodes)
    }
    val rig = remember { CameraRig() }
    val worldNow by rememberUpdatedState(world)
    val density = LocalDensity.current.density
    val lastFrame = remember { longArrayOf(0L) }

    var followId by remember { mutableStateOf<String?>(null) }
    // Lantai yang dipilih lewat chip (hanya dipakai saat tidak mengikuti agen).
    var floorUi by remember { mutableStateOf(0) }
    var input by remember { mutableStateOf("") }
    var homeInput by remember { mutableStateOf("") }
    val active = agents.filter { it.enabled }
    val followed = active.firstOrNull { it.id == followId }
    val followedRt = followed?.let { runtime[it.id] } ?: AgentRuntime()

    Box(Modifier.fillMaxSize()) {
        Scene(
            modifier = Modifier.fillMaxSize(),
            engine = engine,
            materialLoader = materialLoader,
            cameraNode = cameraNode,
            cameraManipulator = null,
            childNodes = childNodes,
            onFrame = { nanos ->
                val dt = if (lastFrame[0] == 0L) 0.016f else ((nanos - lastFrame[0]) / 1e9f).coerceIn(0f, 0.05f)
                lastFrame[0] = nanos
                val t = nanos / 1e9f
                world.showFloors(rig.viewFloor)
                world.actors.forEach { a ->
                    val rt = runtimeNow[a.agent.id]
                    a.update(
                        dt, t, rt?.state ?: AgentState.IDLE,
                        rt?.handoffTo?.let { id -> world.handoffTarget(id) },
                        rig.viewFloor,
                    )
                }
                rig.update(dt, world.actors)
                cameraNode.position = rig.position()
                cameraNode.rotation = rig.rotation()
            },
        )

        // Lapisan gestur: 1 jari putar, 2 jari geser + zoom, ketukan singkat memilih agen untuk diikuti.
        Box(
            Modifier
                .fillMaxSize()
                .pointerInput(Unit) {
                    awaitEachGesture {
                        val first = awaitFirstDown(requireUnconsumed = false)
                        val startTime = first.uptimeMillis
                        var lastTime = startTime
                        var travelled = 0f
                        var multi = false
                        do {
                            val ev = awaitPointerEvent()
                            val down = ev.changes.count { it.pressed }
                            ev.changes.firstOrNull()?.let { lastTime = it.uptimeMillis }
                            if (down >= 2) {
                                multi = true
                                val pan = ev.calculatePan()
                                rig.pan(pan.x, pan.y)
                                rig.zoom(ev.calculateZoom())
                                followId = null
                                floorUi = rig.viewFloor
                            } else if (down == 1) {
                                val pan = ev.calculatePan()
                                travelled += pan.getDistance()
                                rig.orbit(pan.x, pan.y)
                            }
                            ev.changes.forEach { if (it.positionChanged()) it.consume() }
                        } while (ev.changes.any { it.pressed })
                        if (!multi && travelled < 24f && lastTime - startTime < 350L) {
                            val hit = pickAgent(worldNow, rig, first.position, size.width.toFloat(), size.height.toFloat(), 72f * density)
                            if (hit != null) {
                                followId = hit
                                rig.follow(hit)
                            }
                        }
                    }
                },
        )

        // Atas: tombol kembali + pilihan agen untuk diikuti.
        Column(Modifier.statusBarsPadding().padding(horizontal = 12.dp, vertical = 8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (onClose != null) {
                    FilledTonalIconButton(onClick = onClose) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Kembali")
                    }
                }
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    item {
                        FilterChip(
                            selected = followId == null && floorUi == 0,
                            onClick = { followId = null; rig.follow(null); rig.showFloor(0); floorUi = 0 },
                            label = { Text(if (world.floors > 1) "Lt 1" else "Semua") },
                        )
                    }
                    if (world.floors > 1) {
                        items((1 until world.floors).toList(), key = { "lt$it" }) { f ->
                            FilterChip(
                                selected = followId == null && floorUi == f,
                                onClick = { followId = null; rig.follow(null); rig.showFloor(f); floorUi = f },
                                label = { Text("Lt ${f + 1}") },
                            )
                        }
                    }
                    items(active, key = { it.id }) { a ->
                        FilterChip(
                            selected = followId == a.id,
                            onClick = { followId = a.id; rig.follow(a.id) },
                            label = { Text("${a.emoji} ${a.name}") },
                        )
                    }
                }
            }
            // Teks progres singkat tiap agen yang sedang bekerja.
            Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                pipeline?.let { p ->
                    Surface(
                        shape = MaterialTheme.shapes.large,
                        color = MaterialTheme.colorScheme.tertiaryContainer.copy(alpha = 0.95f),
                    ) {
                        Row(Modifier.padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                "Pipeline ${p.step}/${p.total}: ${p.label}",
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f, fill = false),
                            )
                            TextButton(onClick = { vm.engine.cancelPipeline() }) { Text("Batal") }
                        }
                    }
                }
                team?.let { p ->
                    Surface(
                        shape = MaterialTheme.shapes.large,
                        color = MaterialTheme.colorScheme.secondaryContainer.copy(alpha = 0.95f),
                    ) {
                        Row(Modifier.padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                "Tim ${p.step}/${p.total}: ${p.label}",
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f, fill = false),
                            )
                            TextButton(onClick = { vm.engine.cancelTeam() }) { Text("Batal") }
                        }
                    }
                }
                active.filter { runtime[it.id]?.state?.let { s -> s.busy || s == AgentState.WAITING } == true }.forEach { a ->
                    val rt = runtime[a.id] ?: return@forEach
                    Surface(
                        onClick = { followId = a.id; rig.follow(a.id) },
                        shape = MaterialTheme.shapes.large,
                        color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.92f),
                    ) {
                        Text(
                            "${a.emoji} ${a.name}: ${rt.state.emoji} ${rt.message}",
                            style = MaterialTheme.typography.labelMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                        )
                    }
                }
            }
        }

        // Bawah: kartu agen yang diikuti + input tugas.
        if (followed != null) {
            Card(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .navigationBarsPadding()
                    .padding(12.dp)
                    .fillMaxWidth(),
                colors = CardDefaults.cardColors(
                    containerColor = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.95f),
                ),
            ) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("${followed.emoji} ${followed.name} · ${followed.room}", style = MaterialTheme.typography.titleSmall)
                    AnimatedContent(
                        targetState = followedRt.state.emoji + " " + followedRt.state.label +
                            if (followedRt.message.isNotBlank()) " — ${followedRt.message}" else "",
                        transitionSpec = { fadeIn() togetherWith fadeOut() },
                        label = "followMsg",
                    ) { text ->
                        Text(
                            text,
                            style = MaterialTheme.typography.bodyMedium,
                            color = if (followedRt.state == AgentState.ERROR) MaterialTheme.colorScheme.error
                            else MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = if (followedRt.state == AgentState.WAITING) 6 else 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    if (followedRt.state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                    if (followedRt.state == AgentState.WAITING) {
                        TextButton(onClick = { vm.engine.endSession(followed) }) { Text("Akhiri dan ringkas") }
                    }
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = input,
                            onValueChange = { input = it },
                            modifier = Modifier.weight(1f),
                            placeholder = {
                                Text(if (followedRt.state == AgentState.WAITING) "Jawab ${followed.name}…" else "Tugas untuk ${followed.name}…")
                            },
                            maxLines = 3,
                        )
                        FilledIconButton(
                            onClick = { vm.engine.submit(followed, input); input = "" },
                            enabled = input.isNotBlank() && !followedRt.state.busy,
                        ) { Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Kirim") }
                    }
                }
            }
        }

        // Bawah (saat tidak mengikuti agen): perintah ke leader.
        if (followed == null) {
            val leader = active.firstOrNull { it.rank == Rank.LEADER } ?: active.firstOrNull()
            if (leader != null) {
                val leaderRt = runtime[leader.id] ?: AgentRuntime()
                Surface(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .navigationBarsPadding()
                        .padding(12.dp)
                        .fillMaxWidth(),
                    shape = MaterialTheme.shapes.extraLarge,
                    color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.95f),
                ) {
                    Row(
                        Modifier.padding(start = 12.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        OutlinedTextField(
                            value = homeInput,
                            onValueChange = { homeInput = it },
                            modifier = Modifier.weight(1f),
                            placeholder = {
                                Text(
                                    if (leaderRt.state == AgentState.WAITING) "Jawab ${leader.name}…"
                                    else "Tugas untuk ${leader.name} (${leader.rank.label}), atau /perintah…",
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            },
                            maxLines = 3,
                        )
                        FilledIconButton(
                            onClick = { vm.engine.submit(leader, homeInput); homeInput = "" },
                            enabled = homeInput.isNotBlank() && !leaderRt.state.busy,
                        ) { Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Kirim") }
                    }
                }
            }
        }
    }
}

/** Pilih agen terdekat dari titik ketukan (dada agen diproyeksikan ke layar); null bila tidak ada dalam [maxPx]. */
private fun pickAgent(world: OfficeWorld, rig: CameraRig, tap: Offset, w: Float, h: Float, maxPx: Float): String? {
    var best: String? = null
    var bestD = maxPx
    world.actors.forEach { a ->
        if (!a.root.isVisible) return@forEach
        val p = rig.project(a.worldX, a.worldY + 0.8f, a.worldZ, w, h) ?: return@forEach
        val d = (p - tap).getDistance()
        if (d < bestD) { bestD = d; best = a.agent.id }
    }
    return best
}
