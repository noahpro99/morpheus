package dev.morpheus.app.ui

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import kotlinx.coroutines.launch

/** The speed of a drag, so a quick flick commits a swipe whatever its length (the rule is view-model list_swipes, #486). */
class FlickTracker(private val view: android.view.View? = null) {
    private val times = ArrayList<Long>()
    private val xs = ArrayList<Float>()
    private var along = 0f

    fun reset() {
        times.clear()
        xs.clear()
        along = 0f
    }

    /** A move of the drag: `amount` px since the last one (the pane under the finger moves, so its own positions would not do). */
    fun add(change: PointerInputChange, amount: Float) {
        along += amount
        times.add(change.uptimeMillis)
        xs.add(along)
    }

    /** Pixels a second over the last 100 ms of the drag (two moves are enough). */
    private fun velocity(): Float {
        if (times.size < 2) return 0f
        var first = times.size - 1
        while (first > 0 && times.last() - times[first - 1] <= 100) first--
        val dt = times.last() - times[first]
        return if (dt <= 0L) 0f else (xs.last() - xs[first]) / dt * 1000f
    }

    /** Whether a drag of `distance` px across a pane `width` px wide goes through, by its length or by how fast the finger left. */
    fun commits(distance: Float, width: Float): Boolean {
        val goes = uniffi.morpheus_ffi.swipeCommitsWithVelocity(distance, velocity(), width)
        // A swipe that goes through gives a light haptic (#485).
        if (goes) view?.let { Haptics.commit(it) }
        return goes
    }
}

/**
 * A pushed screen (settings and its pages, room details, security, bridges, new, reorder, the inbox, the message search, a room's pages): a
 * horizontal swipe either way goes back (#507), by the same rule as the chat swipes: the screen follows the finger, and a short drag
 * or a quick flick (view-model `swipe_commits_with_velocity`, #486) sends it off the way the finger went, a short slow one springs back.
 * Going back is the system back (the activity's dispatcher), so a swipe reaches the same place as the gesture, a button or a `BackHandler`.
 * A slider, a horizontal list or a text selection that takes the drag first keeps it: this only sees a drag nothing inside consumed.
 */
@Composable
fun SwipeBack(
    modifier: Modifier = Modifier,
    enter: Boolean = false,
    /** What is drawn under the screen while it moves away (the page before it), not at rest. */
    under: (@Composable () -> Unit)? = null,
    /** What a swipe left brings in from the right (the page last opened); with it the swipe left does not go back but on, to [onNext]. */
    next: (@Composable () -> Unit)? = null,
    onNext: () -> Unit = {},
    /** Whether a swipe left goes back too (when there is no [next]). */
    leftGoes: Boolean = true,
    content: @Composable () -> Unit,
) {
    val offset = remember { androidx.compose.animation.core.Animatable(0f) }
    var width by remember { androidx.compose.runtime.mutableFloatStateOf(1f) }
    // A page that slides in (#611) comes from the right on the same spec the swipes finish on.
    var entered by remember { androidx.compose.runtime.mutableStateOf(!enter) }
    if (enter) androidx.compose.runtime.LaunchedEffect(Unit) {
        androidx.compose.runtime.withFrameNanos { }
        offset.snapTo(width)
        entered = true
        offset.animateTo(0f, Motion.release())
    }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val haptic = androidx.compose.ui.platform.LocalView.current
    val flick = remember { FlickTracker(haptic) }
    var lock by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    val dispatcher = androidx.activity.compose.LocalOnBackPressedDispatcherOwner.current?.onBackPressedDispatcher
    Box(
        modifier
            .onSizeChanged { width = it.width.toFloat().coerceAtLeast(1f) }
            .pointerInput(next != null, leftGoes) {
                detectHorizontalDragGestures(
                    onDragStart = { flick.reset(); lock = 0f },
                    onDragEnd = {
                        val goes = flick.commits(kotlin.math.abs(offset.value), width)
                        scope.launch {
                            if (goes) {
                                offset.animateTo(if (offset.value < 0f) -width else width, Motion.release())
                                if (offset.value < 0f && next != null) onNext() else dispatcher?.onBackPressed()
                                offset.snapTo(0f)
                            } else offset.animateTo(0f, Motion.release())
                        }
                    },
                    onDragCancel = { scope.launch { offset.animateTo(0f, Motion.release()) } },
                ) { change, amount ->
                    // Reversing only undoes the drag; it never crosses into the other way (#525).
                    lock = uniffi.morpheus_ffi.swipeDragLock(lock, amount)
                    var to = uniffi.morpheus_ffi.swipeDragTotal(offset.value, amount, lock)
                    if (!leftGoes && next == null) to = to.coerceAtLeast(0f)
                    flick.add(change, to - offset.value)
                    scope.launch { offset.snapTo(to) }
                }
            },
    ) {
        // What is under the screen as it goes (the page before it), drawn from the first pixel it moves; nothing of it is read out.
        if (under != null && offset.value > 0f) Box(Modifier.fillMaxSize().clearAndSetSemantics { }) { under() }
        val bringing = next != null && offset.value < 0f
        Box(Modifier.fillMaxSize().offset { androidx.compose.ui.unit.IntOffset(if (bringing) 0 else offset.value.toInt(), 0) }.graphicsLayer { alpha = if (entered) 1f else 0f }) { content() }
        if (bringing && next != null) Box(Modifier.fillMaxSize().offset { androidx.compose.ui.unit.IntOffset((width + offset.value).toInt(), 0) }) { next() }
    }
}
