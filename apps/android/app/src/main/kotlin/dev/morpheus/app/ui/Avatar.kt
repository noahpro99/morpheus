package dev.morpheus.app.ui

import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import dev.morpheus.app.AppState
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.sp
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
    val tap = if (userId != null && openProfile != null) Modifier.combinedClickable(onClickLabel = t("Show profile"), onLongClick = if (memberMenu != null && profileRoom != null) ({ memberMenu(userId, name, profileRoom) }) else null, onLongClickLabel = t("Member menu"), onClick = { openProfile(userId, name, media, profileRoom) }) else Modifier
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
        Image(
            shown, name,
            modifier.size(size).clip(shape).then(tap).semantics { stateDescription = "avatar-loaded" },
            contentScale = ContentScale.Crop,
        )
    } else {
        // A picture that was drawn before (this key at this size) drawn as its letter now is a flash (#659).
        if (cacheKey != null && Images.drawn.contains("$cacheKey@${px * 2}x${px * 2}")) androidx.compose.runtime.SideEffect { AppState.avatarPlaceholders++ }
        Box(
            modifier.size(size).clip(shape).background(colourOf(name)).then(tap),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                name.trimStart('#', '@', ' ').take(1).uppercase(),
                color = onColour(colourOf(name)),
                fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold,
                fontSize = (size.value * 0.42f).sp,
           style = MaterialTheme.typography.bodyLarge,
       )
        }
    }
}

private val hues = listOf(0xFF5865F2, 0xFF3BA55D, 0xFFED4245, 0xFFFAA61A, 0xFFEB459E, 0xFF9B59B6, 0xFF1ABC9C)

fun colourOf(name: String): Color = Color(hues[(name.hashCode() and 0x7fffffff) % hues.size])
