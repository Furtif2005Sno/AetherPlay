package fr.jolannrt.aetherplay.pad

import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.hypot

/** The controller placed on every kind of screen, for every console. */
class ArrangeTest {
    private val platforms = listOf(
        null, "nes", "snes", "n64", "gb", "gbc", "gba", "nds", "3ds", "switch", "wiiu", "ngc", "wii",
        "genesis-slash-megadrive", "sms", "gamegear", "turbografx16--1", "saturn", "dc", "neogeoaes", "arcade",
        "atari2600", "psx", "ps2", "ps3", "ps4--1", "psvita", "psp", "xbox", "xbox360",
    )

    // dp sizes held sideways: phones, small phone, tablets, Fold open / cover, Surface Duo.
    private val screens = listOf(
        Triple(844f, 390f, null), Triple(915f, 412f, null), Triple(667f, 375f, null),
        Triple(1024f, 768f, null), Triple(1180f, 820f, null), Triple(1280f, 800f, null),
        Triple(904f, 754f, null), Triple(880f, 344f, null), Triple(1114f, 720f, 540f..574f),
    )

    private fun Control.box(w: Float, h: Float): FloatArray {
        val (x, y, r, pill) = when (this) {
            is Control.Button -> listOf(x, y, r, if (pill) 1f else 0f)
            is Control.Dpad -> listOf(x, y, r, 0f)
            is Control.Stick -> listOf(x, y, r, 0f)
        }
        val rr = r * h
        val hw = if (pill == 1f) rr * 2.2f else rr
        val hh = if (pill == 1f) rr * 1.1f else rr
        return floatArrayOf(x * w, y * h, hw, hh)
    }

    @Test
    fun controlsFitTheScreenAndAvoidTheHinge() {
        for ((w, h, hinge) in screens) for (p in platforms) for (screen in listOf(false, true)) {
            val fit = arrange(layoutFor(p, screen), w, h, hinge)
            for (c in fit.layout.controls) {
                val (cx, cy, hw, hh) = c.box(w, h).toList()
                val what = "$p screen=$screen on ${w}x$h: $c"
                assertTrue("dépasse : $what", cx - hw >= 0f && cx + hw <= w && cy - hh >= 0f && cy + hh <= h)
                if (hinge != null) assertTrue("sous la charnière : $what", !overlapsHinge(c, w, h, hinge))
            }
        }
    }

    @Test
    fun mainButtonsStayFingerSized() {
        for ((w, h, hinge) in screens) for (p in platforms) {
            val fit = arrange(layoutFor(p), w, h, hinge)
            for (c in fit.layout.controls) {
                if (c is Control.Button && !c.pill && c.axis < 0) {
                    assertTrue("trop petit ($p, ${w}x$h) : $c", c.r * h * 2f >= 44f)
                }
            }
        }
    }

    @Test
    fun leftAndRightThumbsNeverOverlap() {
        for ((w, h, hinge) in screens) for (p in platforms) {
            val ctl = arrange(layoutFor(p), w, h, hinge).layout.controls
            val boxes = ctl.map { it.box(w, h) }
            for (i in ctl.indices) for (j in ctl.indices) {
                if (i >= j) continue
                val a = boxes[i]
                val b = boxes[j]
                // Left cluster against right cluster only: within a cluster the
                // original layout decides.
                if ((a[0] < w / 2) == (b[0] < w / 2)) continue
                val apart = hypot(a[0] - b[0], a[1] - b[1]) >= minOf(a[2], a[3]) + minOf(b[2], b[3])
                assertTrue("chevauchement ($p, ${w}x$h) : ${ctl[i]} / ${ctl[j]}", apart)
            }
        }
    }
}
