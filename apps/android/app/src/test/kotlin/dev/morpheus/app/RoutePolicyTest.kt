package dev.morpheus.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class RoutePolicyTest {
    @Test
    fun bluetooth_beats_wired_beats_usb() {
        assertEquals("device-1", RoutePolicy.best(mapOf("device-3" to "usb", "device-2" to "headphones", "device-1" to "bluetooth")))
        assertEquals("device-2", RoutePolicy.best(mapOf("device-3" to "usb", "device-2" to "headphones")))
        assertNull(RoutePolicy.best(emptyMap()))
    }

    @Test
    fun earbuds_that_connect_take_the_call() {
        assertEquals(RoutePolicy.Change.To("device-1"), RoutePolicy.follow(emptySet(), mapOf("device-1" to "bluetooth"), "speaker"))
    }

    @Test
    fun a_chosen_headset_that_goes_hands_the_call_back_to_the_phone() {
        assertEquals(RoutePolicy.Change.Phone, RoutePolicy.follow(setOf("device-1"), emptyMap(), "device-1"))
    }

    @Test
    fun a_headset_going_that_was_not_in_use_changes_nothing() {
        assertEquals(RoutePolicy.Change.Same, RoutePolicy.follow(setOf("device-1"), emptyMap(), "speaker"))
        assertEquals(RoutePolicy.Change.Same, RoutePolicy.follow(setOf("device-1"), mapOf("device-1" to "bluetooth"), "speaker"))
    }
}
