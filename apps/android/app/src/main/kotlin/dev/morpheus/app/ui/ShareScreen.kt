package dev.morpheus.app.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import dev.morpheus.app.AppModel
import dev.morpheus.app.Share

/**
 * Where to send what another app shared (#340, #786): the quick switcher, listing only channels and DMs. Picking one opens that chat
 * with the shared text in its box and the files as tiles (the chat takes it, see `ShareInbox.consume`); nothing is sent until the
 * person sends it. Back gives the share up.
 */
@Composable
fun ShareScreen(model: AppModel, @Suppress("UNUSED_PARAMETER") share: Share) {
    Box(Modifier.fillMaxSize().testTag("share-screen")) { QuickFind(model, share = true) }
}
