package com.udyneos.agentsoffice.office

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import com.google.android.filament.Engine
import com.google.android.filament.MaterialInstance
import com.udyneos.agentsoffice.data.AgentConfig
import com.udyneos.agentsoffice.data.AgentState
import com.udyneos.agentsoffice.data.OfficeRules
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
import kotlin.math.tan

/** Cache material berwarna agar tidak membuat instance baru per node. */
class Palette(private val loader: MaterialLoader) {
    private val cache = HashMap<ULong, MaterialInstance>()
    fun of(c: Color, roughness: Float = 0.7f): MaterialInstance =
        cache.getOrPut(c.value) { loader.createColorInstance(c, 0f, roughness, 0.3f) }
}

/**
 * Tata letak satu ruangan 10x6 berisi 2 kamar (kiri dan kanan, disekat) dengan 3 meja per kamar.
 * Empat ruangan per lantai (grid 2x2, lorong 2 unit); lantai berikutnya setinggi [FLOOR_H].
 */
class RoomLayout(val index: Int) {
    val floor: Int = index / OfficeRules.ROOMS_PER_FLOOR
    private val local: Int = index % OfficeRules.ROOMS_PER_FLOOR
    val y: Float = floor * FLOOR_H
    val cx: Float = if (local % 2 == 0) -6f else 6f
    val cz: Float = if (local / 2 == 0) -4f else 4f
    /** Arah dinding belakang: -1 untuk baris atas, +1 untuk baris bawah. */
    val back: Float = if (local / 2 == 0) -1f else 1f
    val deskYaw: Float = if (back > 0f) 0f else 180f
    /** Titik di dalam sisi depan ruangan (pintu menuju lorong). */
    val doorZ: Float = cz - back * 2.7f

    fun slotX(slot: Int): Float = cx + SLOT_DX[slot.coerceIn(0, SLOT_DX.lastIndex)]
    fun desk(slot: Int) = Position(slotX(slot), y, cz + back * 1.1f)
    fun home(slot: Int) = Position(slotX(slot), y, cz - back * 1.8f)
    /** Tempat berdiri agen yang mengantar hasil ke meja [slot]. */
    fun visit(slot: Int) = Position(slotX(slot), y, cz + back * 0.2f)
    fun homeYaw(slot: Int): Float {
        val h = home(slot)
        return Math.toDegrees(atan2((cx - h.x).toDouble(), (cz - h.z).toDouble())).toFloat()
    }

    companion object {
        const val FLOOR_H = 5f
        val SLOT_DX = floatArrayOf(-4.0f, -2.5f, -1.0f, 1.0f, 2.5f, 4.0f)
    }
}

/** Tujuan serah-terima: meja agen penerima. */
class Handoff(val roomIndex: Int, val layout: RoomLayout, val slot: Int)

private fun lighten(c: Color, amount: Float) = lerp(c, Color.White, amount)
private fun darken(c: Color, amount: Float) = lerp(c, Color.Black, amount)

private fun Engine.box(mat: MaterialInstance, w: Float, h: Float, d: Float, x: Float, y: Float, z: Float): CubeNode =
    CubeNode(this, size = Size(w, h, d), materialInstance = mat).apply { position = Position(x, y, z) }

/** Seluruh dunia 3D: lantai, ruangan, perabot, dan aktor agen. */
class OfficeWorld(engine: Engine, materialLoader: MaterialLoader, agents: List<AgentConfig>) {
    val nodes = ArrayList<Node>()
    val actors = ArrayList<AgentActor>()
    val plan: OfficeRules.Plan = OfficeRules.plan(agents)
    val floors: Int = plan.floors
    private val layouts = HashMap<String, RoomLayout>()
    private val slots = HashMap<String, Int>()
    private val floorNodes = List(OfficeRules.MAX_FLOORS) { ArrayList<Node>() }
    private var shownFloor = -1
    val lobby = Position(0f, 0f, 0.5f)

    fun layoutOf(id: String): RoomLayout? = layouts[id]
    fun floorOf(id: String): Int = layouts[id]?.floor ?: 0

    /** Serah-terima ke meja agen [id]; null bila agen itu tidak ada di 3D. */
    fun handoffTarget(id: String): Handoff? {
        val l = layouts[id] ?: return null
        return Handoff(l.index, l, slots[id] ?: 0)
    }

    /** Tampilkan lantai 0..[viewFloor]; lantai di atasnya disembunyikan agar kamera dari atas tetap bisa melihat ke dalam. */
    fun showFloors(viewFloor: Int) {
        val v = viewFloor.coerceIn(0, floors - 1)
        if (v == shownFloor) return
        shownFloor = v
        floorNodes.forEachIndexed { f, list -> list.forEach { it.isVisible = f <= v } }
    }

    private fun add(floor: Int, n: Node) {
        nodes += n
        floorNodes[floor.coerceIn(0, floorNodes.lastIndex)].add(n)
    }

    init {
        val pal = Palette(materialLoader)
        val ground = pal.of(Color(0xFF263238), 0.95f)
        val hall = pal.of(Color(0xFFCFD8DC), 0.9f)
        val slab = pal.of(Color(0xFF90A4AE), 0.9f)
        val wall = pal.of(Color(0xFFECEFF1), 0.8f)
        val wood = pal.of(Color(0xFF8D6E63), 0.6f)
        val dark = pal.of(Color(0xFF37474F), 0.5f)
        val screen = pal.of(Color(0xFF4FC3F7), 0.2f)
        val green = pal.of(Color(0xFF43A047), 0.8f)
        val pot = pal.of(Color(0xFFBF6D4A), 0.8f)
        val accent = pal.of(Color(0xFF7E57C2), 0.5f)
        val glass = pal.of(Color(0xFF80DEEA), 0.2f)
        val h = RoomLayout.FLOOR_H

        add(0, engine.box(ground, 120f, 0.1f, 120f, 0f, -0.1f, 0f))
        // Lantai 1: lorong berbentuk salib (horizontal z=0, vertikal x=0).
        add(0, engine.box(hall, 26f, 0.06f, 2f, 0f, -0.02f, 0f))
        add(0, engine.box(hall, 2f, 0.06f, 16f, 0f, -0.02f, 0f))

        // Meja lobi tempat agen menaruh hasil selesai (juga alas lift).
        add(0, CylinderNode(engine, radius = 1.0f, height = 0.08f, materialInstance = accent)
            .apply { position = Position(0f, 0.04f, 0f) })
        add(0, engine.box(accent, 0.8f, 0.35f, 0.5f, 0f, 0.2f, -0.6f))

        if (floors > 1) {
            // Lantai 2: lorong tanpa persegi tengah (lubang lift) + pelat di bawahnya.
            for (sx in listOf(-7f, 7f)) {
                add(1, engine.box(hall, 12f, 0.06f, 2f, sx, h - 0.02f, 0f))
                add(1, engine.box(slab, 12f, 0.3f, 2f, sx, h - 0.25f, 0f))
            }
            for (sz in listOf(-4.5f, 4.5f)) {
                add(1, engine.box(hall, 2f, 0.06f, 7f, 0f, h - 0.02f, sz))
                add(1, engine.box(slab, 2f, 0.3f, 7f, 0f, h - 0.25f, sz))
            }
            add(1, engine.box(accent, 2f, 0.06f, 2f, 0f, h - 0.02f, 0f)) // alas lift lantai 2
            // Tiang lift (kaca) setinggi dua lantai.
            for (px in listOf(-0.95f, 0.95f)) for (pz in listOf(-0.95f, 0.95f)) {
                add(0, CylinderNode(engine, radius = 0.05f, height = h + 1.2f, materialInstance = glass)
                    .apply { position = Position(px, (h + 1.2f) / 2f, pz) })
            }
        }

        for (r in 0 until plan.rooms) {
            val l = RoomLayout(r)
            val g = l.floor
            val members = plan.members(r).mapNotNull { id -> agents.firstOrNull { it.id == id } }
            val c = Color(members.firstOrNull()?.color ?: 0xFF6750A4)
            val floorMat = pal.of(lighten(c, 0.8f), 0.9f)
            val rug = pal.of(lighten(c, 0.5f), 0.95f)
            val strip = pal.of(c, 0.4f)

            add(g, engine.box(floorMat, 10f, 0.1f, 6f, l.cx, l.y - 0.05f, l.cz))
            if (g > 0) add(g, engine.box(slab, 10f, 0.3f, 6f, l.cx, l.y - 0.25f, l.cz))
            for (kx in listOf(-2.5f, 2.5f)) {
                add(g, engine.box(rug, 3.6f, 0.02f, 1.8f, l.cx + kx, l.y + 0.02f, l.cz + l.back * 0.6f))
            }
            // Dinding belakang + samping (depan terbuka agar kamera melihat ke dalam).
            add(g, engine.box(wall, 10.15f, 1.4f, 0.15f, l.cx, l.y + 0.7f, l.cz + l.back * 3f))
            add(g, engine.box(strip, 10.15f, 0.12f, 0.2f, l.cx, l.y + 1.46f, l.cz + l.back * 3f))
            add(g, engine.box(wall, 0.15f, 1.0f, 6f, l.cx - 5f, l.y + 0.5f, l.cz))
            add(g, engine.box(wall, 0.15f, 1.0f, 6f, l.cx + 5f, l.y + 0.5f, l.cz))
            // Sekat antar kamar: dari dinding belakang, menyisakan celah di depan.
            add(g, engine.box(wall, 0.15f, 1.0f, 3.2f, l.cx, l.y + 0.5f, l.cz + l.back * 1.4f))
            // Tanaman di dua sudut depan.
            for (px in listOf(-4.6f, 4.6f)) {
                add(g, CylinderNode(engine, radius = 0.25f, height = 0.4f, materialInstance = pot)
                    .apply { position = Position(l.cx + px, l.y + 0.2f, l.cz - l.back * 2.6f) })
                add(g, SphereNode(engine, radius = 0.42f, materialInstance = green)
                    .apply { position = Position(l.cx + px, l.y + 0.75f, l.cz - l.back * 2.6f) })
            }
            // Meja kerja + monitor hanya untuk slot yang terisi.
            members.forEach { m ->
                val sx = l.slotX(plan.slotOf[m.id] ?: 0)
                val dz = l.cz + l.back * 1.95f
                add(g, engine.box(wood, 1.3f, 0.1f, 0.8f, sx, l.y + 0.75f, dz))
                add(g, engine.box(wood, 0.08f, 0.7f, 0.7f, sx - 0.55f, l.y + 0.35f, dz))
                add(g, engine.box(wood, 0.08f, 0.7f, 0.7f, sx + 0.55f, l.y + 0.35f, dz))
                add(g, engine.box(dark, 0.7f, 0.45f, 0.06f, sx, l.y + 1.12f, l.cz + l.back * 2.15f))
                add(g, engine.box(screen, 0.6f, 0.36f, 0.02f, sx, l.y + 1.12f, l.cz + l.back * 2.11f))
            }
        }

        agents.forEach { agent ->
            val room = plan.roomOf[agent.id] ?: return@forEach
            val slot = plan.slotOf[agent.id] ?: 0
            val l = RoomLayout(room)
            layouts[agent.id] = l
            slots[agent.id] = slot
            val actor = AgentActor(engine, pal, agent, room, slot, l, lobby)
            actors += actor
            nodes += actor.root
        }
        showFloors(0)
    }
}

/** Karakter voxel chibi mengikuti sprite referensi: kepala besar, rambut berlapis, mata, pipi, kemeja + dasi. */
class AgentActor(
    private val engine: Engine,
    pal: Palette,
    val agent: AgentConfig,
    private val roomIndex: Int,
    private val slot: Int,
    private val layout: RoomLayout,
    private val lobby: Position,
) {
    /** Titik jalan: koordinat, dan ruangan tempat agen berada setelah tiba (null = lorong/lobi). */
    private class WP(val x: Float, val z: Float, val y: Float, val roomAfter: Int?)

    private val path = ArrayDeque<WP>()
    private var goalKey = ""
    private var curRoom: Int? = roomIndex

    val root = Node(engine)
    var x = layout.home(slot).x
        private set
    var y = layout.y
        private set
    var z = layout.home(slot).z
        private set
    private var yaw = layout.homeYaw(slot)

    private val look = Looks.of(agent.look)
    private val skin = pal.of(Color(0xFFF2C79B), 0.8f)
    private val blush = pal.of(Color(0xFFE8A0A0), 0.9f)
    private val navy = pal.of(Color(0xFF1B1F33), 0.6f)
    private val white = pal.of(Color.White, 0.8f)
    private val hairMat = pal.of(Color(look.hairColor), 0.9f)
    private val shirtMat = pal.of(Color(look.shirt), 0.8f)
    private val tieMat = pal.of(Color(look.tie), 0.7f)
    private val paper = pal.of(Color(0xFFFFFDE7), 0.9f)
    private val bubbleMat = pal.of(Color.White, 0.3f)

    private val headRoot = Node(engine).apply { position = Position(0f, 0.98f, 0f) }
    private val legL = engine.box(navy, 0.16f, 0.3f, 0.18f, -0.12f, 0.15f, 0f)
    private val legR = engine.box(navy, 0.16f, 0.3f, 0.18f, 0.12f, 0.15f, 0f)
    private val handL = engine.box(skin, 0.15f, 0.15f, 0.15f, -0.36f, 0.55f, 0f)
    private val handR = engine.box(skin, 0.15f, 0.15f, 0.15f, 0.36f, 0.55f, 0f)
    private val eyeL = engine.box(navy, 0.07f, 0.13f, 0.02f, -0.14f, 0.22f, 0.27f)
    private val eyeR = engine.box(navy, 0.07f, 0.13f, 0.02f, 0.14f, 0.22f, 0.27f)
    private val book = engine.box(paper, 0.34f, 0.04f, 0.26f, 0f, 0.7f, 0.36f)
    private val bubbles = List(3) {
        SphereNode(engine, radius = 0.07f + it * 0.03f, materialInstance = bubbleMat)
            .apply { position = Position(0.15f + it * 0.12f, 1.85f + it * 0.14f, 0f) }
    }

    init {
        // Badan.
        root.addChildNode(engine.box(shirtMat, 0.5f, 0.4f, 0.3f, 0f, 0.5f, 0f))
        root.addChildNode(engine.box(shirtMat, 0.1f, 0.14f, 0.2f, -0.3f, 0.6f, 0f))
        root.addChildNode(engine.box(shirtMat, 0.1f, 0.14f, 0.2f, 0.3f, 0.6f, 0f))
        root.addChildNode(engine.box(white, 0.16f, 0.07f, 0.02f, 0f, 0.67f, 0.16f))
        root.addChildNode(engine.box(tieMat, 0.07f, 0.24f, 0.02f, 0f, 0.5f, 0.16f))
        listOf(legL, legR, handL, handR, book).forEach { root.addChildNode(it) }
        bubbles.forEach { root.addChildNode(it) }

        // Kepala: wajah + pipi + mata + rambut sesuai gaya.
        headRoot.addChildNode(engine.box(skin, 0.62f, 0.5f, 0.52f, 0f, 0.25f, 0f))
        headRoot.addChildNode(engine.box(blush, 0.1f, 0.06f, 0.02f, -0.22f, 0.12f, 0.27f))
        headRoot.addChildNode(engine.box(blush, 0.1f, 0.06f, 0.02f, 0.22f, 0.12f, 0.27f))
        headRoot.addChildNode(eyeL)
        headRoot.addChildNode(eyeR)
        buildHair()
        root.addChildNode(headRoot)

        book.isVisible = false
        bubbles.forEach { it.isVisible = false }
        root.position = Position(x, y, z)
        root.rotation = Rotation(y = yaw)
    }

    private fun hair(w: Float, h: Float, d: Float, px: Float, py: Float, pz: Float) =
        headRoot.addChildNode(engine.box(hairMat, w, h, d, px, py, pz))

    private fun buildHair() {
        hair(0.68f, 0.16f, 0.58f, 0f, 0.5f, -0.01f)       // tutup kepala
        hair(0.64f, 0.12f, 0.06f, 0f, 0.41f, 0.28f)        // poni
        when (look.hair) {
            Hair.SHORT -> {
                hair(0.07f, 0.22f, 0.5f, -0.34f, 0.36f, 0f)
                hair(0.07f, 0.22f, 0.5f, 0.34f, 0.36f, 0f)
                hair(0.66f, 0.34f, 0.1f, 0f, 0.32f, -0.3f)
            }
            Hair.SWEPT -> {
                hair(0.07f, 0.22f, 0.5f, -0.34f, 0.36f, 0f)
                hair(0.07f, 0.22f, 0.5f, 0.34f, 0.36f, 0f)
                hair(0.66f, 0.34f, 0.1f, 0f, 0.32f, -0.3f)
                hair(0.16f, 0.12f, 0.3f, 0.38f, 0.5f, 0.05f) // jambul di kanan
            }
            Hair.BOB -> {
                hair(0.08f, 0.42f, 0.5f, -0.35f, 0.22f, 0f)
                hair(0.08f, 0.42f, 0.5f, 0.35f, 0.22f, 0f)
                hair(0.7f, 0.46f, 0.12f, 0f, 0.22f, -0.31f)
            }
            Hair.BUN -> {
                hair(0.07f, 0.22f, 0.5f, -0.34f, 0.36f, 0f)
                hair(0.07f, 0.22f, 0.5f, 0.34f, 0.36f, 0f)
                hair(0.66f, 0.34f, 0.1f, 0f, 0.32f, -0.3f)
                hair(0.24f, 0.24f, 0.24f, -0.3f, 0.68f, -0.02f) // cepol
            }
            Hair.LONG -> {
                hair(0.08f, 0.7f, 0.5f, -0.35f, 0.12f, 0f)
                hair(0.08f, 0.7f, 0.5f, 0.35f, 0.12f, 0f)
                hair(0.72f, 0.8f, 0.12f, 0f, 0.05f, -0.31f)
            }
            Hair.PONYTAIL -> {
                hair(0.07f, 0.22f, 0.5f, -0.34f, 0.36f, 0f)
                hair(0.07f, 0.22f, 0.5f, 0.34f, 0.36f, 0f)
                hair(0.66f, 0.34f, 0.1f, 0f, 0.32f, -0.3f)
                hair(0.14f, 0.6f, 0.14f, -0.36f, 0.16f, -0.3f)  // kuncir
            }
        }
    }

    val worldX: Float get() = x
    val worldY: Float get() = y
    val worldZ: Float get() = z

    /** Rute lewat lorong dan lift supaya agen tidak menembus dinding, sekat, atau lantai. */
    private fun planPath(goalRoom: Int?, goal: Position) {
        path.clear()
        val startY = y
        val sameFloor = abs(startY - goal.y) < 0.5f
        val gl = goalRoom?.let { RoomLayout(it) }
        val cl = curRoom?.let { RoomLayout(it) }
        if (cl != null && gl != null && curRoom == goalRoom) {
            // Satu ruangan: beda kamar harus lewat celah sekat di depan.
            if ((x < gl.cx) != (goal.x < gl.cx)) {
                val gapZ = gl.cz - gl.back * 0.7f
                path.addLast(WP(x, gapZ, startY, curRoom))
                path.addLast(WP(goal.x, gapZ, startY, curRoom))
            }
            path.addLast(WP(goal.x, goal.z, goal.y, goalRoom))
            return
        }
        // Keluar dari ruangan saat ini ke lorong.
        if (cl != null) {
            path.addLast(WP(x, cl.doorZ, startY, curRoom))
            path.addLast(WP(x, 0f, startY, null))
        } else if (abs(z) > 0.05f) {
            path.addLast(WP(x, 0f, startY, null))
        }
        // Beda lantai: ke tengah (lift), naik atau turun.
        if (!sameFloor) {
            path.addLast(WP(0f, 0f, startY, null))
            path.addLast(WP(0f, 0f, goal.y, null))
        }
        // Masuk ke ruangan tujuan.
        if (gl != null) {
            path.addLast(WP(goal.x, 0f, goal.y, null))
            path.addLast(WP(goal.x, gl.doorZ, goal.y, goalRoom))
        }
        path.addLast(WP(goal.x, goal.z, goal.y, goalRoom))
    }

    /** [handoff]: pada state DONE dalam kerja tim/pipeline, meja agen penerima (serah-terima langsung di mejanya). */
    fun update(dt: Float, t: Float, state: AgentState, handoff: Handoff? = null, viewFloor: Int = 0) {
        root.isVisible = agent.enabled && y <= viewFloor * RoomLayout.FLOOR_H + 0.6f

        val goalRoom: Int?
        val goal: Position
        val faceYaw: Float
        when {
            state == AgentState.IDLE -> { goalRoom = roomIndex; goal = layout.home(slot); faceYaw = layout.homeYaw(slot) }
            state == AgentState.DONE && handoff != null -> {
                goalRoom = handoff.roomIndex
                goal = handoff.layout.visit(handoff.slot)
                faceYaw = handoff.layout.deskYaw
            }
            state == AgentState.DONE -> { goalRoom = null; goal = lobby; faceYaw = 0f }
            else -> { goalRoom = roomIndex; goal = layout.desk(slot); faceYaw = layout.deskYaw }
        }
        val key = "$goalRoom:${goal.x}:${goal.y}:${goal.z}"
        if (key != goalKey) {
            goalKey = key
            planPath(goalRoom, goal)
        }

        var moving = false
        var targetYaw = faceYaw
        val wp = path.firstOrNull()
        if (wp != null) {
            val dx = wp.x - x
            val dz = wp.z - z
            val dy = wp.y - y
            val dist = sqrt(dx * dx + dz * dz)
            if (dist <= 0.08f && abs(dy) <= 0.05f) {
                x = wp.x
                y = wp.y
                z = wp.z
                curRoom = wp.roomAfter
                path.removeFirst()
                moving = path.isNotEmpty()
                targetYaw = yaw
            } else {
                if (dist > 0.08f) {
                    val step = min(SPEED * dt, dist)
                    x += dx / dist * step
                    z += dz / dist * step
                    moving = true
                    targetYaw = Math.toDegrees(atan2(dx.toDouble(), dz.toDouble())).toFloat()
                } else {
                    targetYaw = yaw
                }
                // Naik/turun lift: hanya berubah tinggi, tubuh berdiri diam.
                if (abs(dy) > 0.05f) y += min(LIFT_SPEED * dt, abs(dy)) * (if (dy > 0f) 1f else -1f)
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

        root.position = Position(x, y + bob, z)
        root.rotation = Rotation(y = yaw + shake)

        legL.position = Position(-0.12f, 0.15f + max(0f, swing) * 0.1f, 0f)
        legR.position = Position(0.12f, 0.15f + max(0f, -swing) * 0.1f, 0f)

        // Mata berkedip tiap ~3 detik.
        val blink = if ((t + abs(hashCode() % 7)) % 3.2f < 0.12f) 0.15f else 1f
        eyeL.scale = Scale(1f, blink, 1f)
        eyeR.scale = Scale(1f, blink, 1f)

        var hl = Position(-0.36f, 0.55f, swing * 0.15f)
        var hr = Position(0.36f, 0.55f, -swing * 0.15f)
        var headTiltX = 0f
        var headTiltZ = 0f
        val still = !moving
        book.isVisible = still && state == AgentState.READING
        bubbles.forEach { it.isVisible = still && (state == AgentState.THINKING || state == AgentState.WAITING) }

        if (still) when (state) {
            AgentState.READING -> {
                hl = Position(-0.18f, 0.66f, 0.3f)
                hr = Position(0.18f, 0.66f, 0.3f)
                headTiltX = 22f
            }
            AgentState.THINKING -> {
                hr = Position(0.2f, 0.9f, 0.3f)
                headTiltZ = sin(t * 3f) * 7f
                bubbles.forEachIndexed { i, b ->
                    val s = 0.7f + 0.4f * (0.5f + 0.5f * sin(t * 5f + i * 1.2f))
                    b.scale = Scale(s, s, s)
                }
            }
            AgentState.WAITING -> {
                hr = Position(0.2f, 0.9f, 0.3f)
                headTiltZ = 6f
                bubbles.forEach { it.scale = Scale(1f, 1f, 1f) }
            }
            AgentState.WRITING -> {
                hl = Position(-0.18f, 0.62f, 0.4f)
                hr = Position(0.2f + sin(t * 14f) * 0.08f, 0.62f, 0.42f + cos(t * 11f) * 0.04f)
                headTiltX = 14f
            }
            AgentState.DONE -> {
                hl = Position(-0.36f, 1.0f + abs(sin(t * 8f)) * 0.1f, 0f)
                hr = Position(0.36f, 1.0f + abs(sin(t * 8f + 1f)) * 0.1f, 0f)
            }
            else -> Unit
        }
        handL.position = hl
        handR.position = hr
        headRoot.rotation = Rotation(x = headTiltX, z = headTiltZ)
    }

    companion object {
        const val SPEED = 5f
        const val LIFT_SPEED = 3f
    }
}

/** Kamera orbit: geser 1 jari = putar, 2 jari = geser + zoom, ketuk agen = ikuti agen itu (lintas lantai). */
class CameraRig {
    var yaw = 0f
    var pitch = 55f
    var radius = 32f
    var tx = 0f
    var ty = 0f
    var tz = 0f
    var followId: String? = null
    /** Lantai yang sedang dilihat (0 = lantai 1). Lantai di atasnya disembunyikan. */
    var viewFloor = 0
        private set

    fun orbit(dxPx: Float, dyPx: Float) {
        yaw -= dxPx * 0.3f
        pitch = (pitch + dyPx * 0.3f).coerceIn(15f, 85f)
    }

    fun zoom(factor: Float) {
        if (factor > 0f) radius = (radius / factor).coerceIn(5f, 48f)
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
        if (id == null) { tx = 0f; tz = 0f; radius = 32f } else radius = min(radius, 11f)
    }

    /** Pilih lantai secara manual (berhenti mengikuti agen). */
    fun showFloor(floor: Int) {
        followId = null
        viewFloor = floor.coerceAtLeast(0)
    }

    /** Hitung pose kamera untuk frame ini; hasil ada di [position] dan [rotation]. */
    fun update(dt: Float, actors: List<AgentActor>) {
        val a = followId?.let { id -> actors.firstOrNull { it.agent.id == id } }
        val k = min(1f, 6f * dt)
        if (a != null) {
            tx += (a.worldX - tx) * k
            tz += (a.worldZ - tz) * k
            ty += (a.worldY - ty) * k
            // Lantai ikut agen yang diikuti (berganti di tengah perjalanan lift).
            viewFloor = if (a.worldY > RoomLayout.FLOOR_H * 0.5f) 1 else 0
        } else {
            ty += (viewFloor * RoomLayout.FLOOR_H - ty) * k
        }
    }

    fun position(): Position {
        val p = (pitch * PI / 180.0).toFloat()
        val y = (yaw * PI / 180.0).toFloat()
        return Position(tx + radius * cos(p) * sin(y), ty + radius * sin(p), tz + radius * cos(p) * cos(y))
    }

    fun rotation(): Rotation = Rotation(x = -pitch, y = yaw)

    /**
     * Proyeksi titik dunia ke koordinat layar (px) dengan model kamera look-at ke (tx, ty, tz).
     * Dipakai untuk memilih agen dengan ketukan. [FOV_V_DEG] adalah perkiraan FOV vertikal kamera SceneView
     * (lensa 28 mm); bila hasil ketukan meleset, kalibrasi konstanta ini.
     */
    fun project(wx: Float, wy: Float, wz: Float, width: Float, height: Float): Offset? {
        val c = position()
        var fx = tx - c.x; var fy = ty - c.y; var fz = tz - c.z
        val fl = sqrt(fx * fx + fy * fy + fz * fz)
        if (fl < 1e-4f) return null
        fx /= fl; fy /= fl; fz /= fl
        // right = normalize(f x up) dengan up = (0,1,0)
        var rx = -fz; var rz = fx
        val rl = sqrt(rx * rx + rz * rz)
        if (rl < 1e-4f) return null
        rx /= rl; rz /= rl
        // camUp = r x f
        val ux = -rz * fy
        val uy = rz * fx - rx * fz
        val uz = rx * fy
        val vx = wx - c.x; val vy = wy - c.y; val vz = wz - c.z
        val zc = vx * fx + vy * fy + vz * fz
        if (zc < 0.1f) return null
        val tanH = tan(Math.toRadians(FOV_V_DEG / 2.0)).toFloat()
        val ndcX = (vx * rx + vz * rz) / (zc * tanH * (width / height))
        val ndcY = (vx * ux + vy * uy + vz * uz) / (zc * tanH)
        return Offset((ndcX + 1f) / 2f * width, (1f - ndcY) / 2f * height)
    }

    companion object {
        const val FOV_V_DEG = 46.4
    }
}
