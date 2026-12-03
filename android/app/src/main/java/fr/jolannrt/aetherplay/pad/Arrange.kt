package fr.jolannrt.aetherplay.pad

import kotlin.math.abs

/**
 * Responsive placement. The layouts are drawn for a phone held sideways
 * (fractions of an 844 × 390 dp screen); [arrange] moves each control to the
 * same place relative to the thumb it belongs to on the real screen:
 * - left / right controls: around a thumb anchor near each side edge, scaled
 *   from the short side of the screen (never under a 48 dp target, never
 *   giant on a tablet), so nothing stretches on a tablet or a foldable;
 * - shoulders: in the top corners;
 * - menu buttons (Select / Start / Home): bottom centre when the thumbs leave
 *   room, else under the top bar; with a hinge, one on each screen;
 * - the second screen (DS, Wii U): as large as fits between the thumbs.
 * Same rules in the iOS app and the web controller. Control order is kept, so
 * the player's tweaks (by index) still apply on top.
 */
data class Fit(
    val layout: PadLayout,
    /** Room taken by the shoulders, for the top bar (dp from each side). */
    val insetLeft: Float,
    val insetRight: Float,
)

private const val REF_W = 844f
private const val REF_H = 390f
const val PAD_TOP = 58f

private class Frame(val w: Float, val h: Float, hinge: Float) {
    val c: Float
    val side: Float = (w * 0.03f).coerceIn(20f, 40f)
    val cy: Float
    val lx: Float
    val rx: Float

    init {
        val half = if (hinge > 0f) (w - hinge) / 2f else w
        val byWidth = if (hinge > 0f) Float.MAX_VALUE else w * 0.26f
        c = minOf(h * 0.46f, half * 0.48f, byWidth).coerceIn(160f, 236f)
        val lo = PAD_TOP + c / 2f + 8f
        val hi = maxOf(lo, h - c / 2f - 16f)
        cy = (h - maxOf(h * 0.38f, c / 2f + 26f)).coerceIn(lo, hi)
        lx = side + c / 2f
        rx = w - side - c / 2f
    }
}

private enum class Role { LEFT, RIGHT, SHOULDER, CENTER }

private fun Control.pos(): Triple<Float, Float, Float> = when (this) {
    is Control.Button -> Triple(x, y, r)
    is Control.Dpad -> Triple(x, y, r)
    is Control.Stick -> Triple(x, y, r)
}

private fun Control.moved(x: Float, y: Float, r: Float): Control = when (this) {
    is Control.Button -> copy(x = x, y = y, r = r)
    is Control.Dpad -> copy(x = x, y = y, r = r)
    is Control.Stick -> copy(x = x, y = y, r = r)
}

/** Half width / half height of a control drawn with radius [r]. */
private fun Control.half(r: Float): Pair<Float, Float> =
    if (this is Control.Button && pill) r * 2.2f to r * 1.1f else r to r

private fun Control.role(): Role {
    val (x, y, _) = pos()
    return when {
        this is Control.Button && pill && y < 0.16f -> Role.SHOULDER
        this is Control.Button && y > 0.8f && x > 0.3f && x < 0.7f -> Role.CENTER
        x < 0.5f -> Role.LEFT
        else -> Role.RIGHT
    }
}

/**
 * [layout] placed on a [w] × [h] dp screen; [hinge]: the dp columns a
 * folding device's hinge covers (Surface Duo, a half-opened Fold).
 */
fun arrange(layout: PadLayout, w: Float, h: Float, hinge: ClosedFloatingPointRange<Float>? = null): Fit {
    if (w <= 0f || h <= 0f) return Fit(layout, 0f, 0f)
    val hingeW = hinge?.let { it.endInclusive - it.start } ?: 0f
    val ref = Frame(REF_W, REF_H, 0f)
    val f = Frame(w, h, hingeW)
    val k = f.c / ref.c
    val leftEnd = hinge?.start ?: w
    val rightStart = hinge?.endInclusive ?: 0f
    val shoulderScale = ((w * 0.11f).coerceIn(84f, 128f) / (REF_W * 0.11f)).coerceIn(0.9f, 1.3f)

    // Positions in dp first.
    data class P(var x: Float, var y: Float, var r: Float)
    val out = arrayOfNulls<P>(layout.controls.size)
    var innerL = f.lx + f.c / 2f
    var innerR = f.rx - f.c / 2f
    var insetL = f.side
    var insetR = f.side
    var lowest = 0f
    layout.controls.forEachIndexed { i, c ->
        val (fx, fy, fr) = c.pos()
        val px = fx * REF_W
        val py = fy * REF_H
        val pr = fr * REF_H
        when (c.role()) {
            Role.SHOULDER -> {
                val r = pr * shoulderScale
                val (hw, hh) = c.half(r)
                val x = if (fx < 0.5f) px * shoulderScale else w - (REF_W - px) * shoulderScale
                out[i] = P(x, 12f + hh, r)
                if (fx < 0.5f) insetL = maxOf(insetL, x + hw) else insetR = maxOf(insetR, w - x + hw)
            }
            Role.LEFT, Role.RIGHT -> {
                val left = c.role() == Role.LEFT
                // Round buttons: never under a 44 dp target.
                val r = if (c is Control.Button && !c.pill) maxOf(pr * k, 22f) else pr * k
                val (hw, hh) = c.half(r)
                var x = if (left) f.lx + (px - ref.lx) * k else f.rx + (px - ref.rx) * k
                var y = f.cy + (py - ref.cy) * k
                x = if (left) x.coerceIn(hw + 8f, maxOf(hw + 8f, leftEnd - hw - 8f))
                else x.coerceIn(minOf(w - hw - 8f, rightStart + hw + 8f), w - hw - 8f)
                y = y.coerceIn(PAD_TOP + hh * 0.9f, maxOf(PAD_TOP + hh * 0.9f, h - hh - 10f))
                out[i] = P(x, y, r)
                if (left) innerL = maxOf(innerL, x + hw) else innerR = minOf(innerR, x - hw)
                lowest = maxOf(lowest, y + hh)
            }
            // Round Home button: at least a 44 dp target.
            Role.CENTER -> out[i] = P(px, py, if (c is Control.Button && !c.pill) maxOf(pr, 22f) else pr)
        }
    }

    // Menu buttons, kept at their phone size and spacing.
    val centre = layout.controls.indices.filter { layout.controls[it].role() == Role.CENTER }
    var bottomFree = h - 60f
    if (centre.isNotEmpty()) {
        val ext = centre.map { i -> layout.controls[i].half(out[i]!!.r) }
        val minX = centre.indices.minOf { j -> out[centre[j]]!!.x - ext[j].first }
        val maxX = centre.indices.maxOf { j -> out[centre[j]]!!.x + ext[j].first }
        val mid = (minX + maxX) / 2f
        val width = maxX - minX
        val screen = layout.screen != null
        if (hinge != null) {
            val lefts = centre.filter { out[it]!!.x < REF_W / 2f }
            val rights = centre - lefts.toSet()
            lefts.forEachIndexed { n, i ->
                val (hw, hh) = layout.controls[i].half(out[i]!!.r)
                out[i]!!.x = hinge.start - 24f - hw - n * (hw * 2f + 14f)
                out[i]!!.y = h - 18f - hh
                if (screen) bottomFree = minOf(bottomFree, out[i]!!.y - hh - 12f)
            }
            rights.forEachIndexed { n, i ->
                val (hw, hh) = layout.controls[i].half(out[i]!!.r)
                out[i]!!.x = hinge.endInclusive + 24f + hw + n * (hw * 2f + 14f)
                out[i]!!.y = h - 18f - hh
                if (screen) bottomFree = minOf(bottomFree, out[i]!!.y - hh - 12f)
            }
        } else {
            val roomy = innerR - innerL >= width + 48f && !screen
            // Tall screens: room under the thumbs.
            val below = !roomy && !screen && h - 18f - lowest >= ext.maxOf { it.second } * 2f + 16f
            val cx = if (roomy) (innerL + innerR) / 2f else w / 2f
            centre.forEachIndexed { j, i ->
                val hh = ext[j].second
                out[i]!!.x = cx + (out[i]!!.x - mid)
                out[i]!!.y = when {
                    roomy || below -> h - 18f - hh
                    screen -> h - 14f - hh
                    else -> PAD_TOP + 14f + hh
                }
                if (screen) bottomFree = minOf(bottomFree, out[i]!!.y - hh - 12f)
            }
        }
    }

    // Second screen between the thumbs.
    val area = layout.screen?.let {
        val x0 = innerL + 20f
        val x1 = maxOf(x0 + 40f, innerR - 20f)
        val y0 = PAD_TOP + 8f
        val y1 = maxOf(y0 + 40f, bottomFree)
        ScreenArea(x0 / w, y0 / h, x1 / w, y1 / h)
    }

    val controls = layout.controls.mapIndexed { i, c ->
        val p = out[i]!!
        c.moved(p.x / w, p.y / h, p.r / h)
    }
    return Fit(layout.copy(controls = controls, screen = area), insetL + 8f, insetR + 8f)
}

/** True when a pad control sits under the hinge (for tests). */
internal fun overlapsHinge(c: Control, w: Float, h: Float, hinge: ClosedFloatingPointRange<Float>): Boolean {
    val (x, _, r) = c.pos()
    val (hw, _) = c.half(r * h)
    val cx = x * w
    return abs(cx - (hinge.start + hinge.endInclusive) / 2f) < hw + (hinge.endInclusive - hinge.start) / 2f
}
