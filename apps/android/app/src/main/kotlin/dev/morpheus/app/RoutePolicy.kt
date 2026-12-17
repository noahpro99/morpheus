package dev.morpheus.app

/**
 * Which device a call's sound goes to (#816), as pure logic. A device is a key ("speaker", "earpiece", "device-N") with a rank:
 * Bluetooth headsets first (they carry the microphone in communication mode, with the lowest latency), then wired and USB headsets.
 */
object RoutePolicy {
    /** Lower is better; null for the phone's own speaker and earpiece. */
    fun rank(kind: String): Int? = when (kind) {
        "bluetooth" -> 0
        "headphones" -> 1
        "usb" -> 2
        else -> null
    }

    /** The headset a call should start on: the best-ranked of those connected, or null. */
    fun best(headsets: Map<String, String>): String? =
        headsets.entries.mapNotNull { (key, kind) -> rank(kind)?.let { key to it } }.minByOrNull { it.second }?.first

    /**
     * What the route becomes when the connected headsets change: a headset that was not there before takes the call
     * (the best of the new ones), a chosen headset that is gone hands it back to the phone (null), otherwise nothing changes (same).
     */
    fun follow(before: Set<String>, now: Map<String, String>, chosen: String?): Change {
        val arrived = now.filterKeys { it !in before }
        best(arrived)?.let { return Change.To(it) }
        if (chosen != null && chosen.startsWith("device-") && chosen !in now) return Change.Phone
        return Change.Same
    }

    sealed interface Change {
        data class To(val key: String) : Change
        data object Phone : Change
        data object Same : Change
    }
}
