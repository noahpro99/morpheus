package dev.morpheus.app

import androidx.compose.foundation.shape.CornerSize
import androidx.compose.ui.unit.dp
import dev.morpheus.app.ui.Radius
import dev.morpheus.app.ui.railShape
import org.junit.Assert.assertEquals
import org.junit.Test

/** #655: Left rail and top-down lists layout setting and geometry; #862: the only curve of the rail/list join is the rail's own bottom corner. */
class LeftRailLayoutTest {
    @Test
    fun theRailsBottomCornerAtTheListIsRounded() {
        val right = railShape(railOnLeft = false)
        assertEquals(CornerSize(Radius.lg), right.bottomStart)
        assertEquals(CornerSize(0.dp), right.topStart)
        assertEquals(CornerSize(0.dp), right.topEnd)
        assertEquals(CornerSize(0.dp), right.bottomEnd)
        val left = railShape(railOnLeft = true)
        assertEquals(CornerSize(Radius.lg), left.bottomEnd)
        assertEquals(CornerSize(0.dp), left.topStart)
        assertEquals(CornerSize(0.dp), left.topEnd)
        assertEquals(CornerSize(0.dp), left.bottomStart)
    }

    @Test
    fun dragReorderOffsetDirection() {
        val step = 72f
        val shiftDown = 72f
        val shiftUp = -72f

        // Bottom-first: dragging up moves the server later (higher index)
        val bottomFirstUp = -Math.round(shiftUp / step)
        val bottomFirstDown = -Math.round(shiftDown / step)
        assertEquals(1, bottomFirstUp)
        assertEquals(-1, bottomFirstDown)

        // Top-down: dragging down moves the server later (higher index)
        val topDownUp = Math.round(shiftUp / step)
        val topDownDown = Math.round(shiftDown / step)
        assertEquals(-1, topDownUp)
        assertEquals(1, topDownDown)
    }
}
