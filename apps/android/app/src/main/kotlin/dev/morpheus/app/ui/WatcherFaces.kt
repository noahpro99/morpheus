package dev.morpheus.app.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import uniffi.morpheus_ffi.CallCard
import uniffi.morpheus_ffi.CallWatcher

/**
 * Who is watching a shared screen (#1069): the read receipts' small overlapping faces (the same size and ring), a few and then "+N", on the share's
 * top-right corner, on your own preview too. A face fades in when someone starts watching and fades out when they stop. A long press names everyone
 * ("Watched by ..."), as hovering does on the desktop. Who watches, the faces and the "+N" come from the core's card.
 */
@Composable
fun WatcherFaces(card: CallCard, modifier: Modifier = Modifier) {
    val ids = card.watchers.map { it.userId }
    // The faces drawn: those watching, and those who just stopped until they have faded out.
    val kept = remember { mutableStateListOf<CallWatcher>() }
    LaunchedEffect(ids, card.watchers) {
        for (w in card.watchers) {
            val at = kept.indexOfFirst { it.userId == w.userId }
            if (at < 0) kept.add(w) else kept[at] = w
        }
    }
    val face = uniffi.morpheus_ffi.stateRowHeight().dp
    val faceScale = face.value / Size.avatarSm.value
    val countStyle = MaterialTheme.typography.labelSmall
    val line = card.watchedBy
    Box(modifier.pointerInput(line) { detectTapGestures(onLongPress = { if (line.isNotEmpty()) Toasts.say(line, "watchers-names-${card.name}") }) }) {
        Row(
            Modifier.padding(vertical = 2.dp).semantics { contentDescription = line }.testTag("watchers-${card.name}"),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(-(Space.xs * faceScale)),
        ) {
            kept.forEach { w ->
                val present = w.userId in ids
                val alpha = remember { Animatable(0f) }
                LaunchedEffect(present) {
                    if (present) {
                        alpha.animateTo(1f, tween(Motion.Short4, easing = Motion.StandardDecelerate))
                    } else {
                        alpha.animateTo(0f, tween(Motion.Short3, easing = Motion.StandardAccelerate))
                        kept.removeAll { it.userId == w.userId }
                    }
                }
                Avatar(
                    w.avatar, w.name, face,
                    Modifier.graphicsLayer { this.alpha = alpha.value }
                        .border(1.dp * faceScale, Identity.MediaBackdrop, CircleShape)
                        .testTag("watcher-face-${card.name}-${w.userId}"),
                    key = null,
                )
            }
            card.watchersMore?.let {
                Text(it, Modifier.padding(start = Space.xs * faceScale).testTag("watchers-more-${card.name}"), color = onColour(Identity.MediaBackdrop), style = countStyle.copy(fontSize = countStyle.fontSize * faceScale))
            }
        }
    }
}
