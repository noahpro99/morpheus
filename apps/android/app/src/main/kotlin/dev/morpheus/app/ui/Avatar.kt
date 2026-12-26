package dev.morpheus.app.ui

import androidx.compose.foundation.layout.fillMaxSize
import android.graphics.BitmapFactory
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.CompositionLocalProvider
import dev.morpheus.app.AppState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.morpheus_ffi.MediaHandle

/**
 * Decoded pictures by the core's media key and size, so scrolling does not fetch twice, and kept on disk (what was fetched
 * once is drawn at once after a relaunch, from the key alone, before there is a session to fetch with).
 */
object Images {
    private val cache = LruCache<String, ImageBitmap>(160)

    /** Pictures (key and size) that have been drawn: one of them drawn as its letter later is a flash (#659; the debug bridge counts them). */
    val drawn: MutableSet<String> = java.util.Collections.newSetFromMap(java.util.concurrent.ConcurrentHashMap<String, Boolean>())

    /** The folder of the pictures kept (the app's cache), set at start. */
    @Volatile
    var dir: java.io.File? = null

    private fun file(id: String): java.io.File? = dir?.let { java.io.File(it, java.security.MessageDigest.getInstance("SHA-1").digest(id.toByteArray()).joinToString("") { b -> "%02x".format(b) }) }

    private fun decode(bytes: ByteArray): ImageBitmap? = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()

    /** A picture seen before, in memory; null if not in cache yet. */
    fun memory(key: String, width: Int, height: Int): ImageBitmap? = cache.get("$key@${width}x$height")

    /** A picture seen before, by its key: from memory or the disk; nothing is fetched. */
    suspend fun kept(key: String, width: Int, height: Int): ImageBitmap? {
        val id = "$key@${width}x$height"
        cache.get(id)?.let { return it }
        return withContext(Dispatchers.IO) {
            val bytes = file(id)?.takeIf { it.exists() }?.readBytes() ?: return@withContext null
            decode(bytes)?.also { cache.put(id, it) }
        }
    }

    suspend fun load(media: MediaHandle, width: Int, height: Int): ImageBitmap? {
        kept(media.key(), width, height)?.let { return it }
        val id = "${media.key()}@${width}x$height"
        return withContext(Dispatchers.Default) {
            AppState.imageFetches++
            val bytes = media.thumbnail(width.toUInt(), height.toUInt()) ?: return@withContext null
            runCatching { file(id)?.writeBytes(bytes) }
            decode(bytes)?.also { cache.put(id, it) }
        }
    }
}

/** Opens a person's profile sheet: (user id, name, picture, room it was seen in); the signed-in screen provides it. */
@Suppress("CompositionLocalAllowlist")
val LocalOpenProfile = staticCompositionLocalOf<((String, String, MediaHandle?, String?) -> Unit)?> { null }

/** Opens a person's member menu (the desktop's right click on their picture or name): (user id, name, room they were seen in); a long press. */
@Suppress("CompositionLocalAllowlist")
val LocalOpenMemberMenu = staticCompositionLocalOf<((String, String, String) -> Unit)?> { null }

/** The room whose people the avatars below show (their role there is on the card). */
@Suppress("CompositionLocalAllowlist")
val LocalProfileRoom = staticCompositionLocalOf<String?> { null }

/** A server's icon: always a squircle (a rounded square, the rail's and the desktop's shape), wherever it is drawn (#510). */
@Composable
fun ServerIcon(media: MediaHandle?, name: String, size: Dp, modifier: Modifier = Modifier, key: String? = null, corner: Dp? = null) = Avatar(media, name, size, modifier, square = true, key = key, corner = corner)

/** A round picture, or the first letter of the name on a colour made from it while there is none. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Avatar(media: MediaHandle?, name: String, size: Dp, modifier: Modifier = Modifier, square: Boolean = false, key: String? = null, userId: String? = null, corner: Dp? = null) {
    // Every person's picture opens their profile sheet when it knows whose it is (#488): the one click path.
    val openProfile = LocalOpenProfile.current
    val profileRoom = LocalProfileRoom.current
    val memberMenu = LocalOpenMemberMenu.current
    val tap: (() -> Unit)? = if (userId != null && openProfile != null) ({ openProfile(userId, name, media, profileRoom) }) else null
    val longTap: (() -> Unit)? = if (userId != null && memberMenu != null && profileRoom != null) ({ memberMenu(userId, name, profileRoom) }) else null
    // A picture that can be pressed buzzes its own tap haptic (#930): the screen's global one silences a message row's
    // taps (for the double tap that replies, #603), and that silence used to swallow the picture's too.
    val view = LocalView.current
    val tapHere: (() -> Unit)? = tap?.let { open ->
        {
            Haptics.ownTap = true
            Haptics.tap(view)
            open()
        }
    }
    val shape = if (square) RoundedCornerShape(corner ?: (size * 0.3f)) else CircleShape
    val px = with(LocalDensity.current) { size.roundToPx() }
    val cacheKey = media?.key() ?: key
    // The picture of this key if it was seen before (the list of the last run has keys, no pictures), else fetched.
    var bitmap by remember(cacheKey, px) {
        mutableStateOf(cacheKey?.let { Images.memory(it, px * 2, px * 2) })
    }
    LaunchedEffect(cacheKey, px) {
        val loaded = media?.let { Images.load(it, px * 2, px * 2) } ?: key?.let { Images.kept(it, px * 2, px * 2) }
        if (loaded != null) bitmap = loaded
    }
    val shown = bitmap
    if (shown != null) {
        androidx.compose.runtime.LaunchedEffect(shown) { AppState.avatarsDrawn++ }
        if (cacheKey != null) androidx.compose.runtime.SideEffect { Images.drawn.add("$cacheKey@${px * 2}x${px * 2}") }
        val loaded = Modifier.semantics { stateDescription = "avatar-loaded" }
        if (tap != null) {
            // The picture is its own size (40 dp), not a 48 dp Material touch target around it: its slot stays on the row's columns.
            CompositionLocalProvider(androidx.compose.material3.LocalMinimumInteractiveComponentSize provides 0.dp) {
                Surface(onClick = tapHere!!, modifier = modifier.size(size).clip(shape).then(if (longTap != null) Modifier.longPress(longTap!!) else Modifier).then(loaded), shape = shape, color = Color.Transparent) {
                    Image(shown, name, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                }
            }
        } else {
            Surface(modifier = modifier.size(size).clip(shape).then(loaded), shape = shape, color = Color.Transparent) {
                Image(shown, name, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            }
        }
    } else {
        // A picture that was drawn before (this key at this size) drawn as its letter now is a flash (#659).
        if (cacheKey != null && Images.drawn.contains("$cacheKey@${px * 2}x${px * 2}")) androidx.compose.runtime.SideEffect { AppState.avatarPlaceholders++ }
        val scheme = MaterialTheme.colorScheme
        val (fill, ink) = avatarColours(name, scheme)
        val glyph = name.trimStart('#', '@', ' ').take(1).uppercase()
        val density = LocalDensity.current
        val sizePx = with(density) { size.toPx() }
        val paint = remember(ink, sizePx) {
            Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = ink.toArgb()
                textSize = sizePx * 0.42f
                typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
            }
        }
        val bounds = remember(glyph, sizePx) {
            Rect().also { if (glyph.isNotEmpty()) paint.getTextBounds(glyph, 0, glyph.length, it) }
        }
        val x = sizePx / 2f - bounds.exactCenterX()
        val y = sizePx / 2f - bounds.exactCenterY()
        if (glyph.isNotEmpty()) {
            androidx.compose.runtime.SideEffect {
                val d = density.density
                AppState.avatarLetters.add(
                    AppState.AvatarLetter(
                        text = glyph,
                        size = size.value,
                        fill = fill.toArgb(),
                        ink = ink.toArgb(),
                        left = (x + bounds.left) / d,
                        top = (y + bounds.top) / d,
                        right = (x + bounds.right) / d,
                        bottom = (y + bounds.bottom) / d,
                    ),
                )
            }
        }
        if (tap != null) {
            CompositionLocalProvider(androidx.compose.material3.LocalMinimumInteractiveComponentSize provides 0.dp) {
                Surface(onClick = tapHere!!, modifier = modifier.size(size).clip(shape).then(if (longTap != null) Modifier.longPress(longTap!!) else Modifier), shape = shape, color = fill) {
                    AvatarLetter(glyph, size, bounds, paint)
                }
            }
        } else {
            Surface(modifier = modifier.size(size).clip(shape), shape = shape, color = fill) {
                AvatarLetter(glyph, size, bounds, paint)
            }
        }
    }
}

/** The letter of a name with no picture, drawn at the picture's size. */
@Composable
private fun AvatarLetter(glyph: String, size: androidx.compose.ui.unit.Dp, bounds: Rect, paint: Paint) {
    Box(Modifier.size(size), contentAlignment = Alignment.Center) {
        if (glyph.isNotEmpty()) {
            Canvas(Modifier.size(size)) {
                drawContext.canvas.nativeCanvas.drawText(glyph, this.size.width / 2f - bounds.exactCenterX(), this.size.height / 2f - bounds.exactCenterY(), paint)
            }
        }
    }
}

/** The themed (fill, ink) pair for a name: one function of the person across every place and theme (#847). */
fun avatarColours(name: String, scheme: ColorScheme): Pair<Color, Color> {
    val pairs = arrayOf(
        scheme.primary to scheme.onPrimary,
        scheme.primaryContainer to scheme.onPrimaryContainer,
        scheme.secondary to scheme.onSecondary,
        scheme.secondaryContainer to scheme.onSecondaryContainer,
        scheme.tertiary to scheme.onTertiary,
        scheme.tertiaryContainer to scheme.onTertiaryContainer,
    )
    return pairs[(name.trim().hashCode() and 0x7fffffff) % pairs.size]
}

fun colourOf(name: String, scheme: ColorScheme): Color = avatarColours(name, scheme).first

/** #1029: a picture that arrives after the row was drawn fades in over 200 ms (alpha only, so nothing moves); `immediate`: it was already there (kept in memory), so it is drawn at once. */
@androidx.compose.runtime.Composable
fun androidx.compose.ui.Modifier.fadeInOnArrival(immediate: Boolean): androidx.compose.ui.Modifier {
    val at = androidx.compose.runtime.remember { androidx.compose.animation.core.Animatable(if (immediate) 1f else 0f) }
    androidx.compose.runtime.LaunchedEffect(Unit) { if (at.value < 1f) at.animateTo(1f, androidx.compose.animation.core.tween(200)) }
    return this.then(androidx.compose.ui.Modifier.graphicsLayer { alpha = at.value })
}
