package dev.morpheus.app.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import dev.morpheus.app.AppModel
import dev.morpheus.app.PageRequest
import dev.morpheus.app.sentence
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.ChannelLayout

/**
 * A server's channels and categories in the order everyone sees (#424, #927): the Settings blocks' one section, a list row per
 * channel — a category's with its folder, a channel's indented under it — and the arrows and the folder picker at the row's end.
 * `page.roomId` is the server.
 */
@Composable
fun ChannelOrderPage(app: AppModel, page: PageRequest) {
    var layout by remember { mutableStateOf<ChannelLayout?>(null) }
    var reload by remember { mutableIntStateOf(0) }
    var menuFor by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(reload) { try { layout = app.morpheus.channelLayout(page.roomId) } catch (e: Exception) { error = e.sentence() } }
    /** Do a change, then read the list until it shows it (the homeserver's echo comes with the next sync). */
    fun change(call: suspend () -> Unit) {
        scope.launch {
            try {
                val before = layout?.places?.map { it.id to it.container }
                call()
                for (round in 0 until 20) {
                    delay(500)
                    val now = app.morpheus.channelLayout(page.roomId)
                    if (now.places.map { it.id to it.container } != before) { layout = now; break }
                }
                error = null
            } catch (e: Exception) { error = e.sentence() }
        }
    }
    // No title bar (#896): the page opens on its content, and its name is the first section header inside it.
    ScreenScaffold("page-channel-order", {}) { inner ->
        val shown = layout
        BottomFirst("channel-order-list", Modifier.padding(inner).padding(vertical = Space.lg)) {
            SettingsGroup(t("Reorder channels"), "channel-order") {
                if (shown != null && !shown.canEdit) {
                    SettingsInfoRow(t("Only people who may change this server's channels can reorder them."), "channel-order-note")
                }
                for (place in shown?.places.orEmpty()) {
                    ListRow(
                        place.name, "channel-row-${place.name}",
                        supporting = if (place.isCategory) t("Members") else null,
                        leading = {
                            GlyphIcon(if (place.isCategory) dev.morpheus.app.R.drawable.ic_ms_folder else dev.morpheus.app.R.drawable.ic_ms_chat_bubble)
                        },
                        trailing = if (shown?.canEdit == true) ({
                            Row {
                                IconAction(dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_up, t("Move up"), "channel-up-${place.name}", { change { app.morpheus.moveChannel(page.roomId, place.id, -1) } }, enabled = place.canUp)
                                IconAction(dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_down, t("Move down"), "channel-down-${place.name}", { change { app.morpheus.moveChannel(page.roomId, place.id, 1) } }, enabled = place.canDown)
                                if (!place.isCategory) Box {
                                    IconAction(dev.morpheus.app.R.drawable.ic_ms_folder, t("Move into another category"), "channel-into-${place.name}", { menuFor = place.id })
                                    DropdownMenu(menuFor == place.id, { menuFor = null }) {
                                        for (choice in shown.containers.filter { it.id != place.container }) {
                                            DropdownMenuItem({ Text(choice.name) }, { menuFor = null; change { app.morpheus.moveChannelInto(page.roomId, place.id, choice.id) } }, Modifier.testTag("channel-into-item-${choice.name}"))
                                        }
                                    }
                                }
                            }
                        }) else null,
                    )
                }
            }
        }
    }
    Note(null, error)
}
