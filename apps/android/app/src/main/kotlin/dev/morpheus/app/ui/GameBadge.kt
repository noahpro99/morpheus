package dev.morpheus.app.ui

import android.graphics.BitmapFactory
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import dev.morpheus.app.People
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.morpheus_ffi.PlayingGame

/**
 * The game someone in voice is playing (#1057): read from their status by the core (only "Playing <game>"), each
 * person asked again every [REFRESH_MS] while a screen shows them, and the game's icon (Steam's public image, kept
 * on the disk by the core) decoded once per game.
 */
object Games {
    private const val REFRESH_MS = 20_000L
    val playing = MutableStateFlow<Map<String, PlayingGame?>>(emptyMap())
    val icons = MutableStateFlow<Map<UInt, ImageBitmap>>(emptyMap())
    private val watching = HashSet<String>()
    private val iconsAsked = HashSet<UInt>()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    /** Keeps `userId`'s game up to date (once per person, for the app's life). */
    fun watch(userId: String) {
        if (!watching.add(userId)) return
        scope.launch {
            while (true) {
                val app = People.morpheus
                if (app != null) {
                    try {
                        playing.value = playing.value + (userId to app.playingGame(userId))
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (_: Exception) {}
                }
                delay(REFRESH_MS)
            }
        }
    }

    /** Fetches and decodes a game's icon, once. */
    fun wantIcon(appId: UInt) {
        if (appId == 0u || !iconsAsked.add(appId)) return
        scope.launch {
            val app = People.morpheus ?: return@launch
            val bytes = try { app.gameIcon(appId) } catch (_: Exception) { null }
            val decoded = bytes?.let { withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() } }
            if (decoded != null) icons.value = icons.value + (appId to decoded) else iconsAsked.remove(appId)
        }
    }
}

/**
 * The icon of the game `userId` is playing, or nothing when their status is not "Playing <game>": the game's own
 * picture (cropped square, rounded), else a controller glyph, fading in. [tag] is its test tag.
 */
@Composable
fun GameBadge(userId: String, size: Dp, tag: String, tint: Color, modifier: Modifier = Modifier) {
    LaunchedEffect(userId) { Games.watch(userId) }
    val all by Games.playing.collectAsState()
    val game = all[userId] ?: return
    LaunchedEffect(game.appId) { Games.wantIcon(game.appId) }
    val picture = Games.icons.collectAsState().value[game.appId]
    val visible = remember { MutableTransitionState(false).apply { targetState = true } }
    AnimatedVisibility(visible, modifier, enter = fadeIn(tween(Motion.Short3, easing = Motion.Standard))) {
        val described = Modifier.size(size).testTag(tag).semantics { contentDescription = game.tooltip }
        if (picture != null) {
            Image(picture, game.tooltip, described.clip(RoundedCornerShape(size / 4)), contentScale = ContentScale.Crop)
        } else {
            GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_sports_esports, described, size = size, tint = tint)
        }
    }
}
