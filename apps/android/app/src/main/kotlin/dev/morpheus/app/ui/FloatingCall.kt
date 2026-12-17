package dev.morpheus.app.ui

import androidx.compose.material3.Surface
import androidx.compose.material3.MaterialTheme
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.draw.clip
import kotlinx.coroutines.launch
import dev.morpheus.app.CallModel
import uniffi.morpheus_ffi.CallCard
import uniffi.morpheus_ffi.CallPhase
import uniffi.morpheus_ffi.CallSnapshot
import uniffi.morpheus_ffi.CardKind
import uniffi.morpheus_ffi.floatThrowTarget

/**
 * The video of the call that is being looked at (#529): a shared screen that is watched, else someone else's camera that is not hidden.
 * Null for a voice call, a screen that is shared but not watched, and a camera hidden from the card's menu. The call screen, the floating
 * window (#528) and the picture-in-picture window all show this one, and the app goes into picture-in-picture outside itself only when it exists.
 */
fun watchedVideo(snapshot: CallSnapshot, hidden: Set<String>, focusedKey: String? = null): CallCard? {
    if (snapshot.phase != CallPhase.CONNECTED) return null
    val me = snapshot.people.firstOrNull { it.me }?.userId
    // A stream focused on the call screen is the one that is looked at (#949), whichever it is.
    snapshot.cards.firstOrNull { it.key == focusedKey && (it.kind == CardKind.SCREEN || it.kind == CardKind.CAMERA) && it.userId != me && (it.kind == CardKind.SCREEN || it.userId !in hidden) }?.let { return it }
    return snapshot.cards.firstOrNull { it.kind == CardKind.SCREEN && it.userId != me }
        ?: snapshot.cards.firstOrNull { it.kind == CardKind.CAMERA && it.userId != me && it.userId !in hidden }
}

/** What the call square shows when there is no video: whoever speaks, else the first other person, else me. */
fun speakerCard(snapshot: CallSnapshot): CallCard? {
    val me = snapshot.people.firstOrNull { it.me }?.userId
    val people = snapshot.cards.filter { it.kind == CardKind.PERSON || it.kind == CardKind.CAMERA }
    return people.firstOrNull { it.speaking && it.userId != me } ?: people.firstOrNull { it.userId != me } ?: people.firstOrNull()
}

/** Where the floating call window rests (#532): on the left or right side, at the height it was dropped (a fraction of the area, so it carries across screens). Pure, so it can be tested without a screen. */
data class FloatSpot(val right: Boolean, val yFraction: Float)

/** The spot of a window dropped with its top left at `(x, y)`: the side its centre is on, the height as it is. */
fun spotOf(x: Float, y: Float, width: Float, height: Float, size: Float) = FloatSpot(x + size / 2f > width / 2f, if (height > 0f) y / height else 0f)

/** Where the square's top left goes: against its side (`margin` in), at its height kept inside `[top, bottom]` (clear of the bars). */
fun spotPosition(spot: FloatSpot, width: Float, height: Float, top: Float, bottom: Float, size: Float, margin: Float): Pair<Float, Float> {
    val x = if (spot.right) width - size - margin else margin
    val lowest = maxOf(top, bottom - size - margin)
    return x to (spot.yFraction * height).coerceIn(top, lowest)
}

/**
 * What the floating window has to stay clear of: the tops (window y, pixels) of the search bar, the composer, anything at the foot of a screen
 * that the square would hide. A screen reports its own, with [KeepClear], and it is forgotten when the screen goes.
 */
object FloatingAvoid {
    internal val tops: SnapshotStateMap<String, Float> = mutableStateMapOf()
}

/** A zero-height marker: what is below it in this column is kept clear of the floating call window. */
@Composable
fun KeepClear(key: String, modifier: Modifier = Modifier) {
    DisposableEffect(key) { onDispose { FloatingAvoid.tops.remove(key) } }
    Box(modifier.fillMaxWidth().height(0.dp).onGloballyPositioned { FloatingAvoid.tops[key] = it.positionInWindow().y })
}

private val SquareSize = 120.dp
private val EdgeMargin = 12.dp
private val TopBarClearance = 64.dp

/**
 * The call in the app (#528), when its screen is not open: a small draggable square over everything but the call screen, showing the video being
 * watched or whoever speaks, and whether I am muted. A tap opens the call; a drag lets go against the nearer side, at the height it was dropped, kept across screens.
 * It stays above the search bar and the composer (see [KeepClear]).
 */
@Composable
fun BoxScope.FloatingCall(calls: CallModel, snapshot: CallSnapshot, modifier: Modifier = Modifier, onTop: Boolean = false) {
    // #632: made and thrown away are counted, and the time until the window can be SEEN after the call was let go is measured per frame (it is not seen
    // under the call screen that is still sliding away: its top edge has to be below the window, or the window has to be drawn above it).
    androidx.compose.runtime.DisposableEffect(Unit) {
        dev.morpheus.app.AppState.floatCreated++
        dev.morpheus.app.AppState.floatDrawnBottom = 0f
        onDispose { dev.morpheus.app.AppState.floatDisposed++ }
    }
    androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.floatOnTop = onTop }
    val letGo by calls.gesture.collectAsState()
    LaunchedEffect(letGo) {
        val app = dev.morpheus.app.AppState
        val deadline = android.os.SystemClock.elapsedRealtime() + 3000
        while (letGo > 0 && app.floatVisibleMs < 0 && android.os.SystemClock.elapsedRealtime() < deadline) {
            androidx.compose.runtime.withFrameNanos { }
            // Seen: drawn where it belongs (over half of it on its resting place, not still on its way in from a corner) and not under the call screen.
            if (app.floatDrawnBottom > 0f && (minOf(app.floatDrawnBottom, app.floatBottom) - maxOf(app.floatDrawnTop, app.floatRestTop)) >= (app.floatBottom - app.floatRestTop) * 0.5f && (!app.callPanelOpen || app.floatOnTop || app.callPanelTop >= app.floatDrawnBottom)) {
                app.floatVisibleMs = android.os.SystemClock.elapsedRealtime() - letGo
                app.floatNote = "panelOpen=${app.callPanelOpen} onTop=${app.floatOnTop} panelTop=${app.callPanelTop} drawn=${app.floatDrawnTop}..${app.floatDrawnBottom} rest=${app.floatRestTop}"
            }
        }
    }
    androidx.compose.runtime.SideEffect {
        val app = dev.morpheus.app.AppState
        if (app.releasedAt > 0 && app.floatShownMs < 0) app.floatShownMs = android.os.SystemClock.elapsedRealtime() - app.releasedAt
        if (app.hangupAt > 0) app.floatAfterHangup = true
    }
    val density = LocalDensity.current
    val hidden by calls.hiddenVideo.collectAsState()
    val spot by calls.floatSpot.collectAsState()
    val scope = rememberCoroutineScope()
    var area by remember { mutableStateOf(androidx.compose.ui.unit.IntSize.Zero) }
    var origin by remember { mutableStateOf(Offset.Zero) }
    val size = with(density) { SquareSize.toPx() }
    val margin = with(density) { EdgeMargin.toPx() }
    val statusTop = WindowInsets.statusBars.getTop(density).toFloat()
    val navBottom = WindowInsets.navigationBars.getBottom(density).toFloat()
    val avoid = FloatingAvoid.tops.values.minOrNull()
    val width = area.width.toFloat()
    val top = maxOf(0f, statusTop - origin.y) + with(density) { TopBarClearance.toPx() }
    val bottom = if (avoid != null) avoid - origin.y else area.height - navBottom
    val target = spotPosition(spot, width, area.height.toFloat(), top, bottom, size, margin).let { Offset(it.first, it.second) }
    // Where the window comes to rest (not where it is while it springs there), for the measure of when it can be seen (#632).
    androidx.compose.runtime.SideEffect {
        if (area.width > 0) {
            dev.morpheus.app.AppState.floatBottom = origin.y + target.y + size
            dev.morpheus.app.AppState.floatRestTop = origin.y + target.y
        }
    }
    val position = remember { Animatable(target, Offset.VectorConverter) }
    var dragging by remember { mutableStateOf(false) }
    // The speed it was let go with (#817): the spring that settles it starts from it, once.
    var thrown by remember { mutableStateOf(Offset.Zero) }
    // A window just made is put where it rests at once; it springs only when it moves from there (it used to spring in from the corner, so it was not
    // under the finger that tapped where it rests, #632).
    var placed by remember { mutableStateOf(false) }
    // (The size as composed with this target: the effect runs a moment later, when the state may already say more, and a target worked out from an area
    // of 0 was snapped to as if it were the real one, then the real target was sprung to: the glide.)
    val measured = area
    LaunchedEffect(target, dragging, measured) {
        if (dragging || measured.width == 0 || measured.height == 0) return@LaunchedEffect
        if (!placed) {
            position.snapTo(target)
            placed = true
        } else {
            val speed = thrown
            thrown = Offset.Zero
            position.animateTo(target, spring(stiffness = 600f), initialVelocity = speed)
        }
    }
    Box(modifier.fillMaxSize().onGloballyPositioned { area = it.size; origin = it.positionInWindow() }) {
        // Not drawn until the area is measured, its height too: placed with a height of 0 the window sat at the top and glided down (#632).
        if (area.width == 0 || area.height == 0) return@Box
        val focusedKey by calls.focusedKey.collectAsState()
        val video = watchedVideo(snapshot, hidden, focusedKey)
        val card = video ?: speakerCard(snapshot)
        val me = snapshot.people.firstOrNull { it.me }
        val own = calls.ownProfile?.invoke()
        val isMe = card?.userId == own?.userId || me?.userId == card?.userId
        val avatar = card?.avatar ?: if (isMe) own?.avatar else null
        val name = if (isMe && card?.name == card?.userId?.trimStart('@')?.substringBefore(':')) own?.name ?: card?.name.orEmpty() else card?.name.orEmpty()
        val cardColour = if (card != null) personCardColour(avatar, name) else androidx.compose.material3.MaterialTheme.colorScheme.surface
        SurfaceBox(
            Modifier
                .offset { (if (placed) position.value else target).let { IntOffset(it.x.toInt(), it.y.toInt()) } }
                .onGloballyPositioned { val p = it.positionInWindow(); dev.morpheus.app.AppState.floatDrawnTop = p.y; dev.morpheus.app.AppState.floatDrawnBottom = p.y + it.size.height }
                .size(SquareSize)
                .border(if (card?.speaking == true) 4.dp else 0.dp, if (card?.speaking == true) speakingGreen else Color.Transparent, RoundedCornerShape(Radius.lg))
                .clip(RoundedCornerShape(Radius.lg))
                .pointerInput(Unit) { detectTapGestures(onTap = { dev.morpheus.app.AppState.floatTaps++; calls.reopen() }) }
                .pointerInput(area, origin, avoid) {
                    // The drag's speed over its last ~100 ms (#817): positions are summed from the deltas, since the window moves under the finger.
                    val tracker = VelocityTracker()
                    var travelled = Offset.Zero
                    detectDragGestures(
                        onDragStart = { dragging = true; tracker.resetTracking(); travelled = Offset.Zero },
                        onDrag = { change, delta ->
                            change.consume()
                            travelled += delta
                            tracker.addPosition(change.uptimeMillis, travelled)
                            scope.launch { position.snapTo(position.value + delta) }
                        },
                        onDragEnd = {
                            val v = tracker.calculateVelocity()
                            val end = floatThrowTarget(position.value.x, position.value.y, size, v.x, v.y, width, area.height.toFloat(), top, bottom, margin)
                            thrown = Offset(v.x, v.y)
                            calls.setFloatSpot(FloatSpot(end.right, if (area.height > 0) end.top / area.height else 0f))
                            dragging = false
                        },
                        onDragCancel = { dragging = false },
                    )
                }
                .semantics { role = Role.Button; contentDescription = t("Call: %{name}", "name" to snapshot.roomName); onClick { calls.reopen(); true } }
                .testTag("call-float"),
            color = cardColour,
            contentAlignment = Alignment.Center,
        ) {
            if (card != null) when (card.kind) {
                CardKind.SCREEN, CardKind.CAMERA -> if (video != null) VideoPicture(calls, card) else Avatar(avatar, name, 56.dp)
                else -> Avatar(avatar, name, 56.dp)
            }
            if (me?.muted == true) Surface(Modifier.align(Alignment.BottomEnd).padding(8.dp).clip(RoundedCornerShape(Radius.chip)), color = Identity.Scrim) {
                Box(Modifier.padding(4.dp).testTag("float-muted")) { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_mic_off, size = 16.dp, tint = Identity.MediaLight) }
            }
        }
    }
}
