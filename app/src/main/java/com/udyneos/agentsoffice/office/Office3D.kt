package com.udyneos.agentsoffice.office

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import com.google.android.filament.Engine
import com.google.android.filament.MaterialInstance
import com.udyneos.agentsoffice.data.AgentConfig
import com.udyneos.agentsoffice.data.AgentState
import io.github.sceneview.loaders.MaterialLoader
import io.github.sceneview.math.Position
import io.github.sceneview.math.Rotation
import io.github.sceneview.math.Scale
import io.github.sceneview.math.Size
import io.github.sceneview.node.CubeNode
import io.github.sceneview.node.CylinderNode
import io.github.sceneview.node.Node
import io.github.sceneview.node.SphereNode
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

/** Cache material berwarna agar tidak membuat instance baru per node. */
class Palette(private val loader: MaterialLoader) {
    private val cache = HashMap<ULong, MaterialInstance>()
    fun of(c: Color, roughness: Float = 0.7f): MaterialInstance =
        cache.getOrPut(c.value) { loader.createColorInstance(c, 0f, roughness, 0.3f) }
}

/** Tata letak satu ruangan. Grid 3 kolom x 2 baris, tiap ruangan 6x6 dengan lorong 2 unit. */
class RoomLayout(index: Int) {
    val cx: Float = ((index % 3) - 1) * 8f
    val cz: Float = if (index / 3 == 0) -4f else 4f
    /** Arah dinding belakang: -1 untuk baris atas, +1 untuk baris bawah. */
    val back: Float = if (index / 3 == 0) -1f else 1f
    val desk = Position(cx, 0f, cz + back * 1.1f)
    val deskYaw: Float = if (back > 0f) 0f else 180f
    val home = Position(cx + 1.6f, 0f, cz - back * 1.3f)
    val homeYaw: Float = Math.toDegrees(atan2((cx - home.x).toDouble(), (cz - home.z).toDouble())).toFloat()
}

private fun lighten(c: Color, amount: Float) = lerp(c, Color.White, amount)
private fun darken(c: Color, amount: Float) = lerp(c, Color.Black, amount)

private fun Engine.box(mat: MaterialInstance, w: Float, h: Float, d: Float, x: Float, y: Float, z: Float): CubeNode =
    CubeNode(this, size = Size(w, h, d), materialInstance = mat).apply { position = Position(x, y, z) }

/** Seluruh dunia 3D: lantai, ruangan, perabot, dan aktor agen. */
class OfficeWorld(engine: Engine, materialLoader: MaterialLoader, agents: List<AgentConfig>) {
    val nodes = ArrayList<Node>()
    val actors = ArrayList<AgentActor>()
    val layouts = HashMap<String, RoomLayout>()
    val lobby = Position(0f, 0f, 0.5f)

    init {
        val pal = Palette(materialLoader)
        val ground = pal.of(Color(0xFF263238), 0.95f)
        val hall = pal.of(Color(0xFFCFD8DC), 0.9f)
        val wall = pal.of(Color(0xFFECEFF1), 0.8f)
        val wood = pal.of(Color(0xFF8D6E63), 0.6f)
        val dark = pal.of(Color(0xFF37474F), 0.5f)
        val screen = pal.of(Color(0xFF4FC3F7), 0.2f)
        val green = pal.of(Color(0xFF43A047), 0.8f)
        val pot = pal.of(Color(0xFFBF6D4A), 0.8f)

        nodes += engine.box(ground, 120f, 0.1f, 120f, 0f, -0.1f, 0f)
        nodes += engine.box(hall, 26f, 0.06f, 2f, 0f, -0.02f, 0f)
        nodes += engine.box(hall, 2f, 0.06f, 18f, -4f, -0.02f, 0f)
        nodes += engine.box(hall, 2f, 0.06f, 18f, 4f, -0.02f, 0f)

        // Meja lobi tempat agen menaruh draft selesai.
        val accent = pal.of(Color(0xFF7E57C2), 0.5f)
        nodes += CylinderNode(engine, radius = 1.0f, height = 0.08f, materialInstance = accent)
            .apply { position = Position(0f, 0.04f, 0f) }
        nodes += engine.box(accent, 0.8f, 0.35f, 0.5f, 0f, 0.2f, -0.6f)

        agents.take(6).forEachIndexed { i, agent ->
            val l = RoomLayout(i)
            layouts[agent.id] = l
            val c = Color(agent.color)
            val floor = pal.of(lighten(c, 0.8f), 0.9f)
            val rug = pal.of(lighten(c, 0.5f), 0.95f)
            val strip = pal.of(c, 0.4f)
            val sofa = pal.of(darken(c, 0.15f), 0.9f)

            nodes += engine.box(floor, 6f, 0.1f, 6f, l.cx, -0.05f, l.cz)
            nodes += engine.box(rug, 2.4f, 0.02f, 1.6f, l.cx, 0.02f, l.cz + l.back * 0.3f)
            // Dinding belakang + samping (depan terbuka agar kamera melihat ke dalam).
            nodes += engine.box(wall, 6.15f, 1.4f, 0.15f, l.cx, 0.7f, l.cz + l.back * 3f)
            nodes += engine.box(strip, 6.15f, 0.12f, 0.2f, l.cx, 1.46f, l.cz + l.back * 3f)
            nodes += engine.box(wall, 0.15f, 1.0f, 6f, l.cx - 3f, 0.5f, l.cz)
            nodes += engine.box(wall, 0.15f, 1.0f, 6f, l.cx + 3f, 0.5f, l.cz)
            // Meja kerja + monitor.
            nodes += engine.box(wood, 2.0f, 0.1f, 0.9f, l.cx, 0.75f, l.cz + l.back * 1.95f)
            nodes += engine.box(wood, 0.1f, 0.7f, 0.8f, l.cx - 0.9f, 0.35f, l.cz + l.back * 1.95f)
            nodes += engine.box(wood, 0.1f, 0.7f, 0.8f, l.cx + 0.9f, 0.35f, l.cz + l.back * 1.95f)
            nodes += engine.box(dark, 0.9f, 0.55f, 0.06f, l.cx, 1.15f, l.cz + l.back * 2.15f)
            nodes += engine.box(screen, 0.8f, 0.45f, 0.02f, l.cx, 1.15f, l.cz + l.back * 2.11f)
            // Sofa + tanaman.
            nodes += engine.box(sofa, 1.6f, 0.45f, 0.7f, l.cx + 1.6f, 0.22f, l.cz - l.back * 2.4f)
            nodes += engine.box(sofa, 1.6f, 0.5f, 0.15f, l.cx + 1.6f, 0.6f, l.cz - l.back * 2.7f)
            nodes += CylinderNode(engine, radius = 0.25f, height = 0.4f, materialInstance = pot)
                .apply { position = Position(l.cx - 2.3f, 0.2f, l.cz - l.back * 2.4f) }
            nodes += SphereNode(engine, radius = 0.42f, materialInstance = green)
                .apply { position = Position(l.cx - 2.3f, 0.75f, l.cz - l.back * 2.4f) }

            val actor = AgentActor(engine, pal, agent, l, lobby)
            actors += actor
            nodes += actor.root
        }
    }
}

/** Karakter agen: badan silinder, kepala bola, tangan/kaki, buku, dan gelembung berpikir. */
class AgentActor(
    engine: Engine,
    pal: Palette,
    val agent: AgentConfig,
    private val layout: RoomLayout,
    private val lobby: Position,
) {
    val root = Node(engine)
    var x = layout.home.x
        private set
    var z = layout.home.z
        private set
    private var yaw = layout.homeYaw

    private val color = Color(agent.color)
    private val skin = pal.of(Color(0xFFFFCC80), 0.7f)
    private val bodyMat = pal.of(color, 0.6f)
    private val darkMat = pal.of(darken(color, 0.4f), 0.7f)
    private val paper = pal.of(Color(0xFFFFFDE7), 0.9f)
    private val bubbleMat = pal.of(Color.White, 0.3f)

    private val body = CylinderNode(engine, radius = 0.26f, height = 0.62f, materialInstance = bodyMat)
        .apply { position = Position(0f, 0.55f, 0f) }
    private val head = SphereNode(engine, radius = 0.24f, materialInstance = skin)
        .apply { position = Position(0f, 1.12f, 0f) }
    private val nose = CubeNode(engine, size = Size(0.08f, 0.08f, 0.1f), materialInstance = darkMat)
        .apply { position = Position(0f, 1.12f, 0.24f) }
    private val legL = CylinderNode(engine, radius = 0.09f, height = 0.3f, materialInstance = darkMat)
    private val legR = CylinderNode(engine, radius = 0.09f, height = 0.3f, materialInstance = darkMat)
    private val handL = SphereNode(engine, radius = 0.08f, materialInstance = skin)
    private val handR = SphereNode(engine, radius = 0.08f, materialInstance = skin)
    private val book = CubeNode(engine, size = Size(0.34f, 0.04f, 0.26f), materialInstance = paper)
    private val bubbles = List(3) {
        SphereNode(engine, radius = 0.07f + it * 0.03f, materialInstance = bubbleMat)
            .apply { position = Position(0.15f + it * 0.12f, 1.55f + it * 0.14f, 0f) }
    }

    init {
        listOf(body, head, nose, legL, legR, handL, handR, book).forEach { root.addChildNode(it) }
        bubbles.forEach { root.addChildNode(it) }
        book.isVisible = false
        bubbles.forEach { it.isVisible = false }
        root.position = Position(x, 0f, z)
        root.rotation = Rotation(y = yaw)
    }

    val worldX: Float get() = x
    val worldZ: Float get() = z

    fun update(dt: Float, t: Float, state: AgentState) {
        root.isVisible = agent.enabled

        val goal = when (state) {
            AgentState.IDLE -> layout.home
            AgentState.DONE -> lobby
            else -> layout.desk
        }
        val dx = goal.x - x
        val dz = goal.z - z
        val dist = sqrt(dx * dx + dz * dz)
        val moving = dist > 0.06f
        val targetYaw: Float
        if (moving) {
            val step = min(SPEED * dt, dist)
            x += dx / dist * step
            z += dz / dist * step
            targetYaw = Math.toDegrees(atan2(dx.toDouble(), dz.toDouble())).toFloat()
        } else {
            targetYaw = when (state) {
                AgentState.IDLE -> layout.homeYaw
                AgentState.DONE -> 0f
                else -> layout.deskYaw
            }
        }
        val diff = ((targetYaw - yaw + 540f) % 360f) - 180f
        val maxTurn = 600f * dt
        yaw += diff.coerceIn(-maxTurn, maxTurn)

        val swing = if (moving) sin(t * 12f) else 0f
        var bob = if (moving) abs(swing) * 0.08f else 0f
        var shake = 0f
        if (!moving && state == AgentState.DONE) bob = abs(sin(t * 8f)) * 0.35f
        if (!moving && state == AgentState.ERROR) shake = sin(t * 35f) * 8f

        root.position = Position(x, bob, z)
        root.rotation = Rotation(y = yaw + shake)

        legL.position = Position(-0.12f, 0.15f + max(0f, swing) * 0.1f, 0f)
        legR.position = Position(0.12f, 0.15f + max(0f, -swing) * 0.1f, 0f)

        var hl = Position(-0.36f, 0.7f, swing * 0.15f)
        var hr = Position(0.36f, 0.7f, -swing * 0.15f)
        var headX = 0f
        var noseY = 1.12f
        val still = !moving
        book.isVisible = still && state == AgentState.READING
        bubbles.forEach { it.isVisible = still && (state == AgentState.THINKING || state == AgentState.WAITING) }

        if (still) when (state) {
            AgentState.READING -> {
                hl = Position(-0.18f, 0.82f, 0.3f)
                hr = Position(0.18f, 0.82f, 0.3f)
                book.position = Position(0f, 0.86f, 0.36f)
                noseY = 1.05f
            }
            AgentState.THINKING -> {
                hr = Position(0.1f, 0.98f, 0.26f)
                headX = sin(t * 3f) * 0.05f
                bubbles.forEachIndexed { i, b ->
                    val s = 0.7f + 0.4f * (0.5f + 0.5f * sin(t * 5f + i * 1.2f))
                    b.scale = Scale(s, s, s)
                }
            }
            AgentState.WAITING -> {
                hr = Position(0.1f, 0.98f, 0.26f)
                bubbles.forEach { it.scale = Scale(1f, 1f, 1f) }
            }
            AgentState.WRITING -> {
                hl = Position(-0.18f, 0.8f, 0.4f)
                hr = Position(0.2f + sin(t * 14f) * 0.08f, 0.8f, 0.42f + cos(t * 11f) * 0.04f)
                noseY = 1.06f
            }
            AgentState.DONE -> {
                hl = Position(-0.36f, 1.1f + abs(sin(t * 8f)) * 0.1f, 0f)
                hr = Position(0.36f, 1.1f + abs(sin(t * 8f + 1f)) * 0.1f, 0f)
            }
            else -> Unit
        }
        handL.position = hl
        handR.position = hr
        head.position = Position(headX, 1.12f, 0f)
        nose.position = Position(headX, noseY, 0.24f)
    }

    companion object {
        const val SPEED = 5f
    }
}

/** Kamera orbit: geser 1 jari = putar, 2 jari = geser + zoom, atau ikuti satu agen. */
class CameraRig {
    var yaw = 0f
    var pitch = 55f
    var radius = 24f
    var tx = 0f
    var tz = 0f
    var followId: String? = null

    fun orbit(dxPx: Float, dyPx: Float) {
        yaw -= dxPx * 0.3f
        pitch = (pitch + dyPx * 0.3f).coerceIn(15f, 85f)
    }

    fun zoom(factor: Float) {
        if (factor > 0f) radius = (radius / factor).coerceIn(5f, 40f)
    }

    fun pan(dxPx: Float, dyPx: Float) {
        followId = null
        val k = radius * 0.0025f
        val r = Math.toRadians(yaw.toDouble())
        val rightX = cos(r).toFloat(); val rightZ = -sin(r).toFloat()
        val fwdX = -sin(r).toFloat(); val fwdZ = -cos(r).toFloat()
        tx += -rightX * dxPx * k + fwdX * dyPx * k
        tz += -rightZ * dxPx * k + fwdZ * dyPx * k
    }

    fun follow(id: String?) {
        followId = id
        if (id == null) { tx = 0f; tz = 0f; radius = 24f } else radius = min(radius, 11f)
    }

    /** Hitung pose kamera untuk frame ini; hasil ada di [pos] dan [rotX]/[rotY]. */
    fun update(dt: Float, actors: List<AgentActor>) {
        val a = followId?.let { id -> actors.firstOrNull { it.agent.id == id } }
        if (a != null) {
            val k = min(1f, 6f * dt)
            tx += (a.worldX - tx) * k
            tz += (a.worldZ - tz) * k
        }
    }

    fun position(): Position {
        val p = (pitch * PI / 180.0).toFloat()
        val y = (yaw * PI / 180.0).toFloat()
        return Position(tx + radius * cos(p) * sin(y), radius * sin(p), tz + radius * cos(p) * cos(y))
    }

    fun rotation(): Rotation = Rotation(x = -pitch, y = yaw)
}
