package dev.morpheus.app

import androidx.compose.foundation.shape.CornerSize
import androidx.compose.ui.unit.dp
import dev.morpheus.app.ui.Radius
import dev.morpheus.app.ui.channelPanelShape
import org.junit.Assert.assertEquals
import org.junit.Test

/** #655: Left rail and top-down lists layout setting and geometry. */
class LeftRailLayoutTest {
    @Test
    fun defaultChannelPanelShapeRoundsRightCorners() {
        val shape = channelPanelShape(railOnLeft = false)
        assertEquals(CornerSize(Radius.lg), shape.topEnd)
        assertEquals(CornerSize(Radius.lg), shape.bottomEnd)
        assertEquals(CornerSize(0.dp), shape.topStart)
        assertEquals(CornerSize(0.dp), shape.bottomStart)
    }

    @Test
    fun leftRailChannelPanelShapeRoundsLeftCorners() {
        val shape = channelPanelShape(railOnLeft = true)
        assertEquals(CornerSize(Radius.lg), shape.topStart)
        assertEquals(CornerSize(Radius.lg), shape.bottomStart)
        assertEquals(CornerSize(0.dp), shape.topEnd)
        assertEquals(CornerSize(0.dp), shape.bottomEnd)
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
