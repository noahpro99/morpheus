package dev.morpheus.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.launch
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.catch
import dev.morpheus.app.AppModel
import dev.morpheus.app.syncStates

/**
 * A slim bar at the top of every screen while the phone cannot reach the server: what is sent waits and goes when it is back, and the bar says
 * so. The rule is the shared one (`view_model::offline`, #605): the sync has to keep failing for a few seconds with the app in front, and
 * coming back to the app starts that wait again (a long poll the system cut while the app was away is not "offline"); coming back also
 * restarts the sync at once. A live region, so TalkBack reads it when it appears.
 */
@Composable
fun OfflineBanner(model: AppModel, modifier: Modifier = Modifier) {
    val sync by remember { model.morpheus.syncStates().catch { emit("") } }.collectAsState(initial = "")
    androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.sync = sync }
    val watch = remember { uniffi.morpheus_ffi.OfflineWatch() }
    var up by remember { mutableStateOf(false) }
    val owner = LocalLifecycleOwner.current
    androidx.compose.runtime.DisposableEffect(owner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                watch.resumed(System.currentTimeMillis().toULong())
                kotlinx.coroutines.MainScope().launch { runCatching { model.morpheus.resumeSync() } }
            }
        }
        owner.lifecycle.addObserver(observer)
        onDispose { owner.lifecycle.removeObserver(observer) }
    }
    // Looked at while the app is in front (this composition only runs then: the loop stops with the lifecycle).
    LaunchedEffect(sync) {
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            // One look at each state and each return to the app; the clock runs (looks every half second) only while the sync is failing.
            dev.morpheus.app.AppState.offlineSamples++
            up = watch.sample(sync, System.currentTimeMillis().toULong())
            while (uniffi.morpheus_ffi.syncStateIsOffline(sync)) {
                delay(500)
                dev.morpheus.app.AppState.offlineSamples++
                up = watch.sample(sync, System.currentTimeMillis().toULong())
            }
        }
    }
    if (!up) return
    SurfaceRow(
        modifier.fadeInOnce().fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("offline-banner"),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        contentModifier = Modifier.statusBarsPadding().padding(horizontal = Space.lg, vertical = Space.xs),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
        fill = false,
    ) {
        Text(remember { uniffi.morpheus_ffi.offlineBarText() }, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
    }
}
