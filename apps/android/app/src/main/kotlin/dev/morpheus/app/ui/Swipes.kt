package dev.morpheus.app.ui

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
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
import androidx.activity.compose.PredictiveBackHandler
import androidx.activity.BackEventCompat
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
 * One horizontal drag, kept the same way by every swipe (the pages that swipe back, the lists, a chat leaving): its distance and its side are kept
 * here at once, move by move, not read back from whatever is drawn (that lags: moves that come several to a frame all start from the same stale
 * position and all but the last are lost, #630). What is drawn is set from [total] (latest wins); what the drag does when the finger lifts is
 * decided from it, by the one rule (view-model list_swipes: the touch slop, the side lock, the commit distance and speed).
 */
class SwipeDrag(view: android.view.View? = null) {
    val flick = FlickTracker(view)

    /** How far the finger has taken the pane, signed (the side it went), as the one rule counts it. */
    var total = 0f
        private set
    private var lock = 0f

    /** A drag begins, from where the pane is (`from`: a pane still settling from the last one is taken up where it is). */
    fun start(from: Float = 0f) {
        total = from
        lock = 0f
        flick.reset()
    }

    fun cancel() {
        total = 0f
    }

    /** One move of `amount` px: the distance now, never going over into the opposite swipe (#525), and not below `least` when a side has nothing to show. */
    fun move(change: PointerInputChange, amount: Float, least: Float = Float.NEGATIVE_INFINITY): Float {
        lock = uniffi.morpheus_ffi.swipeDragLock(lock, amount)
        val before = total
        total = uniffi.morpheus_ffi.swipeDragTotal(total, amount, lock).coerceAtLeast(least)
        flick.add(change, total - before)
        return total
    }

    /** Whether the drag goes through, by its length or the speed the finger left at (the distance signed: a flick counts only the way it was dragged). */
    fun commits(width: Float): Boolean = flick.commits(total, width)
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
    val drag = remember { SwipeDrag(haptic) }
    val dispatcher = androidx.activity.compose.LocalOnBackPressedDispatcherOwner.current?.onBackPressedDispatcher
    PredictiveBackHandler(enabled = true) { progress: kotlinx.coroutines.flow.Flow<BackEventCompat> ->
        try {
            var lastEdge = BackEventCompat.EDGE_LEFT
            progress.collect { backEvent ->
                lastEdge = backEvent.swipeEdge
                val direction = if (backEvent.swipeEdge == BackEventCompat.EDGE_RIGHT) -1f else 1f
                offset.snapTo(direction * width * backEvent.progress)
            }
            val direction = if (lastEdge == BackEventCompat.EDGE_RIGHT) -1f else 1f
            offset.animateTo(direction * width, Motion.release())
            if (direction < 0f && next != null) onNext() else dispatcher?.onBackPressed()
            offset.snapTo(0f)
        } catch (_: kotlinx.coroutines.CancellationException) {
            offset.animateTo(0f, Motion.release())
        }
    }
    Box(
        modifier
            .onSizeChanged { width = it.width.toFloat().coerceAtLeast(1f) }
            .pointerInput(next != null, leftGoes) {
                detectHorizontalDragGestures(
                    onDragStart = { drag.start(offset.value) },
                    onDragEnd = {
                        val goes = drag.commits(width)
                        val side = drag.total
                        scope.launch {
                            if (goes) {
                                if (side < 0f && next != null) {
                                    offset.animateTo(-width, Motion.release())
                                    onNext()
                                } else {
                                    dispatcher?.onBackPressed()
                                    offset.animateTo(if (side < 0f) -width else width, Motion.release())
                                }
                                offset.snapTo(0f)
                            } else offset.animateTo(0f, Motion.release())
                        }
                    },
                    onDragCancel = { drag.cancel(); scope.launch { offset.animateTo(0f, Motion.release()) } },
                ) { change, amount ->
                    // The distance is kept here at once (moves that come several to a frame all count); what is drawn follows it, latest wins.
                    drag.move(change, amount, least = if (!leftGoes && next == null) 0f else Float.NEGATIVE_INFINITY)
                    scope.launch { offset.snapTo(drag.total) }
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

/**
 * Which touch a click belongs to, and whether that touch was a swipe (#633): the lists' own drag can be cancelled while a peeked chat comes and
 * goes, and the finger's lift over the row it began on was then taken for a click and opened the chat. A row's click does not see the pointer, so
 * the container records, for the event being dispatched (a click comes between the initial and the final pass of the lift's event), the touch
 * it is of (its id and when it went down), and the touch that last went sideways past the touch slop. A click is a swipe's tail when they are
 * the same touch. Keyed by the touch, not a flag or a time: a later tap is another touch, whatever became of this one.
 */
object SwipeTouch {
    @Volatile private var current: Long = 0L
    @Volatile private var swipe: Long = 0L

    private fun key(id: Long, downAt: Long) = id * 1_000_003L + downAt

    fun dispatching(id: Long, downAt: Long) {
        current = key(id, downAt)
    }

    fun sideways(id: Long, downAt: Long) {
        swipe = key(id, downAt)
    }

    fun done() {
        current = 0L
    }

    /** The click being handled is of a touch that went sideways. */
    fun isSwipeTail(): Boolean = current != 0L && current == swipe
}

/** Tells [SwipeTouch] which touch each event is of and when one has gone sideways. Above the rows whose clicks look at it. */
fun Modifier.tracksSidewaysTouches(): Modifier = pointerInput(Unit) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false, pass = androidx.compose.ui.input.pointer.PointerEventPass.Initial)
        val id = down.id.value
        val at = down.uptimeMillis
        try {
            while (true) {
                val seen = awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                val now = seen.changes.firstOrNull { it.id == down.id } ?: break
                SwipeTouch.dispatching(id, at)
                if (kotlin.math.abs(now.position.x - down.position.x) > viewConfiguration.touchSlop && !SwipeTouch.isSwipeTail()) {
                    SwipeTouch.sideways(id, at)
                }
                val last = awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Final)
                if (last.changes.none { it.pressed }) {
                    break
                }
            }
        } finally {
            SwipeTouch.done()
        }
    }
}
