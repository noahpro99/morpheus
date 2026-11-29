package dev.morpheus.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import kotlinx.coroutines.flow.catch
import dev.morpheus.app.AppModel
import dev.morpheus.app.syncStates

/**
 * A slim bar at the top of every screen while the phone cannot reach the server: what is sent waits and goes when it is back,
 * and the bar says so. A live region, so TalkBack reads it when it appears.
 */
@Composable
fun OfflineBanner(model: AppModel) {
    val sync by remember { model.morpheus.syncStates().catch { emit("") } }.collectAsState(initial = "")
    androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.sync = sync }
    if (!uniffi.morpheus_ffi.syncIsOffline(sync)) return
    Row(
        Modifier.fillMaxWidth().background(Palette.Raised).padding(horizontal = Space.lg, vertical = Space.xs).semantics { liveRegion = LiveRegionMode.Polite }.testTag("offline-banner"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        Text(remember { uniffi.morpheus_ffi.offlineBarText() }, color = Palette.Muted, style = MaterialTheme.typography.bodySmall)
    }
}
