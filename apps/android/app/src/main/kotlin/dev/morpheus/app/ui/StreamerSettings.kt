package dev.morpheus.app.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import dev.morpheus.app.AppModel
import dev.morpheus.app.Streamer

/** Settings > Streamer mode (#540): hide names, IDs and notification words while the screen is shared, or by hand. */
@Composable
@Suppress("ModifierMissing") // a settings page: the host lays it out
fun StreamerPage(app: AppModel, t: (String) -> String) {
    var choices by remember { mutableStateOf(app.morpheus.streamerChoices()) }
    fun flip(key: String, now: Boolean) {
        app.morpheus.setStreamerChoice(key, !now)
        choices = app.morpheus.streamerChoices()
        Streamer.update(app.morpheus)
    }
    val section = rememberScreen("settings:StreamerMode").part("streamer")
    CoreGroup(section) {
        for (row in section.topDown()) {
            val key = row.id.removePrefix("streamer-")
            val now = when (row.id) { "streamer-now" -> choices.now; "streamer-auto" -> choices.auto; "streamer-names" -> choices.names; "streamer-ids" -> choices.ids; "streamer-notifications" -> choices.notifications; else -> false }
            CoreToggle(row, now) { flip(key, now) }
        }
    }
}
