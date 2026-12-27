package dev.morpheus.app.ui

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.positionChangeIgnoreConsumed
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitHorizontalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.activity.BackEventCompat
import androidx.lifecycle.lifecycleScope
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
    fun velocity(): Float {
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
 *
 * The system's predictive back gesture moves the screen with the finger too (#681): every progress event puts the page where the
 * gesture is, letting go finishes the slide and then takes the back, and cancelling springs it back. The callback is added after the
 * page's content, so a page with its own `BackHandler` (bridges, new, reorder, security, the switcher) still tracks the gesture
 * rather than jumping as a plain back would.
 *
 * The animation never holds up the next swipe (#680): a second swipe while the first page is still sliding away is counted, and the
 * backs it means are forwarded one after another, so two quick swipes go back two screens instead of the second being dropped.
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
    val lifecycleOwner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    // The backs are forwarded from a scope that outlives the page: the first one removes it, and a
    // rapid second swipe's back still has to reach the page under it.
    val forwardScope = lifecycleOwner.lifecycleScope

    // The page is sliding away for a back already decided: further swipes count towards more backs
    // instead of being dropped (#680).
    var exiting by remember { androidx.compose.runtime.mutableStateOf(false) }
    var pending by remember { androidx.compose.runtime.mutableIntStateOf(0) }
    // A swipe left that brings the page last opened in (not a back): its slide is not a swipe's to take over.
    var advancing by remember { androidx.compose.runtime.mutableStateOf(false) }
    // The slide to the page last opened, so a finger that comes back takes it over instead of being ignored.
    var advanceJob by remember { androidx.compose.runtime.mutableStateOf<kotlinx.coroutines.Job?>(null) }
    // Which slide is the current one: an older, cancelled slide must not open the page it was going to.
    var advanceToken by remember { androidx.compose.runtime.mutableIntStateOf(0) }
    // A finger is down (a touch drag or the system's back gesture): the page is not removed while
    // it is, so a quick second swipe is never cut short.
    var gestureActive by remember { androidx.compose.runtime.mutableStateOf(false) }
    // The native gesture in flight, if any: a right-edge swipe is then back, not the "next page" swipe left.
    var nativeBack by remember { androidx.compose.runtime.mutableStateOf(false) }
    var nativeEdge by remember { androidx.compose.runtime.mutableIntStateOf(BackEventCompat.EDGE_LEFT) }

    val callback = remember(dispatcher) { dispatcher?.let { BackSwipeCallback() } }

    /** The dispatcher's next handler: the page's own `BackHandler`, or the screen before it. */
    fun forwardBack() {
        val back = callback
        if (back == null || !back.isEnabled) {
            dispatcher?.onBackPressed()
            return
        }
        // Stepping out of the way is what makes this a forward: onBackPressed() would otherwise
        // find this same callback on top and come straight back here.
        back.isEnabled = false
        dispatcher?.onBackPressed()
        // Back for a page whose back did not remove it (a tab, a panel). A disposed page's callback
        // is already out of the dispatcher, so this is then only a no-op.
        back.isEnabled = true
    }

    /**
     * Finish the slide from where the finger left the page, then take the back(s) it means. A second
     * finger that is down when the slide ends is given its whole swipe: its back is added to
     * [pending] and forwarded after this one, once the screen under it is in place.
     */
    fun finish(target: Float, native: Boolean) {
        exiting = true
        val duration = if (native) 160 else 90
        scope.launch {
            try {
                offset.animateTo(target, androidx.compose.animation.core.tween(duration, easing = Motion.Emphasized))
            } catch (_: kotlinx.coroutines.CancellationException) {
                // Another swipe took the page over; what it means is still counted below.
            }
        }
        forwardScope.launch {
            kotlinx.coroutines.delay(duration.toLong() + 16L)
            while (pending > 0) {
                // A finger that is down (a second swipe) gets its whole gesture before the page goes,
                // so the back it means is counted too. Waiting is bounded so a touch that never
                // reports its lift cannot hold the back forever.
                var waited = 0L
                while (gestureActive && waited < 1000L) {
                    kotlinx.coroutines.delay(16)
                    waited += 16
                }
                if (pending == 0) break
                pending--
                forwardBack()
                // One back a frame: the next screen is composed and its own swipe is in place.
                kotlinx.coroutines.delay(40)
            }
            // Back at rest for a page whose back did not remove it. A swipe that began just now owns
            // the page instead (it set exiting again), so the page is left where it is.
            nativeBack = false
            exiting = false
            if (pending == 0) offset.snapTo(0f)
        }
    }

    fun commit(side: Float, native: Boolean) {
        pending = 1
        finish(if (side < 0f) -width else width, native)
    }
    // #1029: tell the lists under this page that it is moving (a swipe, a slide away), so they are drawn before the page leaves them.
    run {
        var reported by remember { androidx.compose.runtime.mutableStateOf(false) }
        androidx.compose.runtime.LaunchedEffect(Unit) {
            androidx.compose.runtime.snapshotFlow { offset.value != 0f || exiting }.collect { now ->
                if (now != reported) { CoverGate.moving.intValue += if (now) 1 else -1; reported = now }
            }
        }
        androidx.compose.runtime.DisposableEffect(Unit) { onDispose { if (reported) { CoverGate.moving.intValue -= 1; reported = false } } }
    }
    val scrollWatch = remember { VerticalScrollWatch() }

    Box(
        modifier
            .onSizeChanged { width = it.width.toFloat().coerceAtLeast(1f) }
            .nestedScroll(scrollWatch)
            .pointerInput(next != null, leftGoes) {
                detectSidewaysDrags(scrollWatch,
                    onDragStart = {
                        gestureActive = true
                        // A touch drag is not the system's back gesture: the next page may show again
                        // (a native gesture left this flag set only if it was cancelled mid-way).
                        nativeBack = false
                        // A swipe begun while the page is already leaving counts on its own, from
                        // where the new finger went down, not from the page's half-gone position.
                        // A swipe during the slide to the page last opened takes that slide over.
                        if (advancing) {
                            advanceJob?.cancel()
                            advanceToken++
                        }
                        advancing = false
                        drag.start(if (exiting) 0f else offset.value)
                    },
                    onDragEnd = {
                        val goes = drag.commits(width)
                        val side = drag.total
                        gestureActive = false
                        if (exiting) {
                            if (goes) pending++
                        } else if (!goes) {
                            scope.launch { offset.animateTo(0f, Motion.release()) }
                        } else if (side < 0f && next != null) {
                            advancing = true
                            val token = ++advanceToken
                            advanceJob = scope.launch {
                                try {
                                    offset.animateTo(-width, Motion.release())
                                } catch (_: kotlinx.coroutines.CancellationException) {
                                    // Taken over by a new drag.
                                }
                                // A finger that came back took the slide over: it does not go on.
                                if (advancing && token == advanceToken) {
                                    advancing = false
                                    onNext()
                                }
                            }
                        } else commit(side, native = false)
                    },
                    onDragCancel = {
                        drag.cancel()
                        gestureActive = false
                        if (!exiting) scope.launch { offset.animateTo(0f, Motion.release()) }
                    },
                ) { change, amount ->
                    // The distance is kept here at once (moves that come several to a frame all count); what is drawn follows it, latest wins.
                    drag.move(change, amount, least = if (!leftGoes && next == null) 0f else Float.NEGATIVE_INFINITY)
                    // While leaving, the page stays on its way out; the new swipe is only counted.
                    if (!exiting) scope.launch { offset.snapTo(drag.total) }
                }
            }
            // A finger on the page, even before it has moved far enough to be a drag: the page is not
            // taken away while one is down, so a second swipe that starts as the first slides out is
            // still counted (its lift is what commits it, not the first swipe's animation).
            .pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    gestureActive = true
                    do {
                        val event = awaitPointerEvent()
                    } while (event.changes.any { it.pressed })
                    gestureActive = false
                }
            },
    ) {
        // What is under the screen as it goes (the page before it), drawn from the first pixel it moves; nothing of it is read out.
        if (under != null && offset.value > 0f) Box(Modifier.fillMaxSize().clearAndSetSemantics { }) { under() }
        // A right-edge native back is not the swipe left that brings [next] in: the page goes back.
        val bringing = next != null && offset.value < 0f && !nativeBack
        Box(Modifier.fillMaxSize().offset { androidx.compose.ui.unit.IntOffset(if (bringing) 0 else offset.value.toInt(), 0) }.graphicsLayer { alpha = if (entered) 1f else 0f }) { content() }
        if (bringing) Box(Modifier.fillMaxSize().offset { androidx.compose.ui.unit.IntOffset((width + offset.value).toInt(), 0) }) { next() }
    }

    // After the content: a page's own BackHandler (bridges, new, reorder, security, the switcher) is
    // composed inside it, so this callback must be added last to see the gesture first.
    androidx.compose.runtime.SideEffect {
        callback?.apply {
            onStart = { event ->
                nativeEdge = event.swipeEdge
                nativeBack = true
                gestureActive = true
                // The system's gesture takes over from a slide to the page last opened.
                if (advancing) {
                    advanceJob?.cancel()
                    advanceToken++
                }
                advancing = false
                if (!exiting) {
                    val direction = if (event.swipeEdge == BackEventCompat.EDGE_RIGHT) -1f else 1f
                    scope.launch { offset.snapTo(direction * width * event.progress) }
                }
            }
            onProgress = { event ->
                nativeEdge = event.swipeEdge
                if (!exiting) {
                    val direction = if (event.swipeEdge == BackEventCompat.EDGE_RIGHT) -1f else 1f
                    scope.launch { offset.snapTo(direction * width * event.progress) }
                }
            }
            onCancel = {
                gestureActive = false
                if (!exiting) {
                    // Letting go without the back: the page springs back, and a page that has one
                    // shows again the page last opened as the finger returns.
                    nativeBack = false
                    scope.launch { offset.animateTo(0f, Motion.release()) }
                }
            }
            onPressed = { predictive ->
                gestureActive = false
                if (exiting) {
                    // A second back while the first page is still leaving: queue it, never drop it.
                    pending++
                } else if (predictive) {
                    nativeBack = true
                    Haptics.commit(haptic)
                    commit(if (nativeEdge == BackEventCompat.EDGE_RIGHT) -1f else 1f, native = true)
                } else {
                    // A button (or a back with no gesture): no finger to follow, so finish at once.
                    nativeEdge = BackEventCompat.EDGE_LEFT
                    commit(1f, native = false)
                }
            }
        }
    }
    androidx.compose.runtime.DisposableEffect(dispatcher, lifecycleOwner) {
        if (dispatcher != null && callback != null) dispatcher.addCallback(lifecycleOwner, callback)
        onDispose {
            callback?.remove()
            // Nothing can be touched on a page that is gone: a back still queued for the page under
            // it must not wait for a finger this page will never see lift.
            gestureActive = false
        }
    }
}

/**
 * The system's back for one [SwipeBack] (#681). It keeps the gesture's progress so the page can follow the finger, and it can step
 * aside (`isEnabled = false`) for the dispatcher to reach the page's own `BackHandler` when the back is taken.
 */
private class BackSwipeCallback : androidx.activity.OnBackPressedCallback(true) {
    var onStart: (BackEventCompat) -> Unit = {}
    var onProgress: (BackEventCompat) -> Unit = {}
    var onCancel: () -> Unit = {}
    var onPressed: (Boolean) -> Unit = {}
    private var predictive = false

    override fun handleOnBackStarted(backEvent: BackEventCompat) {
        predictive = true
        onStart(backEvent)
    }

    override fun handleOnBackProgressed(backEvent: BackEventCompat) {
        if (predictive) onProgress(backEvent)
    }

    override fun handleOnBackCancelled() {
        if (predictive) onCancel()
        predictive = false
    }

    override fun handleOnBackPressed() {
        val wasPredictive = predictive
        predictive = false
        onPressed(wasPredictive)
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
    @Volatile private var textFieldTouch: Long = 0L
    /** When a short touch in the message box last lifted: a second tap within the double tap's window is its double tap. */
    @Volatile private var textFieldTapUpAt: Long = 0L
    @Volatile private var textSelectionActive = false
    @Volatile private var textFieldBounds: androidx.compose.ui.geometry.Rect? = null
    @Volatile private var horizontalScrollerBounds: androidx.compose.ui.geometry.Rect? = null
    @Volatile private var paneOrigin = androidx.compose.ui.geometry.Offset.Zero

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

    fun beginTextFieldTouch(id: Long, downAt: Long) {
        textFieldTouch = key(id, downAt)
    }

    fun finishTextFieldTouch(id: Long, downAt: Long) {
        if (textFieldTouch == key(id, downAt)) textFieldTouch = 0L
        // A short touch in the box can be the first tap of a double tap (a hold is #827's long press, not a tap).
        val now = android.os.SystemClock.uptimeMillis()
        if (now - downAt <= 300L) textFieldTapUpAt = now
    }

    fun setTextSelectionActive(active: Boolean) {
        textSelectionActive = active
    }

    fun setTextFieldBounds(bounds: androidx.compose.ui.geometry.Rect?) {
        textFieldBounds = bounds
    }

    /** Where a row of buttons that scrolls sideways is drawn (the composer's chips, #870): a touch on it is the row's to scroll. */
    fun setHorizontalScrollerBounds(bounds: androidx.compose.ui.geometry.Rect?) {
        horizontalScrollerBounds = bounds
    }

    /** Whether a touch at this pane position starts on a sideways-scrolling row (so the pane must not take its drag, #870). */
    fun startsInHorizontalScroller(position: androidx.compose.ui.geometry.Offset): Boolean {
        val bounds = horizontalScrollerBounds ?: return false
        return bounds.contains(paneOrigin + position)
    }

    fun setPaneOrigin(origin: androidx.compose.ui.geometry.Offset) {
        paneOrigin = origin
    }

    fun protectsTextGesture(id: Long, downAt: Long, position: androidx.compose.ui.geometry.Offset, doubleTapTimeout: Long): Boolean {
        if (textFieldTouch == key(id, downAt)) return true
        val bounds = textFieldBounds
        if (textSelectionActive && bounds != null && bounds.contains(paneOrigin + position)) return true
        // The second touch of a double tap that began in the message box: Android's double-tap-drag carries it, and a
        // thumb's second tap can land a little off the text (on the emoji button beside the end of the line, say). The
        // pane must leave that gesture to the field, not take it for a swipe (#834).
        val up = textFieldTapUpAt
        if (up != 0L && downAt - up in 0..doubleTapTimeout) {
            textFieldTapUpAt = 0L
            return true
        }
        return false
    }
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

/** Marks composer touches so the parent pane gesture leaves text selection to the text field. */
fun Modifier.tracksTextSelectionTouches(): Modifier = pointerInput(Unit) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false, pass = androidx.compose.ui.input.pointer.PointerEventPass.Initial)
        val id = down.id.value
        val at = down.uptimeMillis
        SwipeTouch.beginTextFieldTouch(id, at)
        try {
            while (true) {
                val event = awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                if (event.changes.none { it.pressed }) break
            }
        } finally {
            SwipeTouch.finishTextFieldTouch(id, at)
        }
    }
}

/**
 * Notes when something under it last scrolled up and down (a drag and the frames of a fling both pass here as nested scrolls): put on the
 * container with `Modifier.nestedScroll(watch)` and handed to [detectSidewaysDrags] (#815).
 */
class VerticalScrollWatch : androidx.compose.ui.input.nestedscroll.NestedScrollConnection {
    @Volatile private var last = 0L

    fun scrolling(): Boolean = android.os.SystemClock.uptimeMillis() - last < 200L

    override fun onPreScroll(available: androidx.compose.ui.geometry.Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): androidx.compose.ui.geometry.Offset {
        if (available.y != 0f) last = android.os.SystemClock.uptimeMillis()
        return androidx.compose.ui.geometry.Offset.Zero
    }

    override fun onPostScroll(consumed: androidx.compose.ui.geometry.Offset, available: androidx.compose.ui.geometry.Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): androidx.compose.ui.geometry.Offset {
        if (consumed.y != 0f) last = android.os.SystemClock.uptimeMillis()
        return androidx.compose.ui.geometry.Offset.Zero
    }
}

/**
 * [detectHorizontalDragGestures] that also works while something scrolls up and down (#815). A vertical scroll or its fling takes every touch that
 * lands on it (a new finger stops the fling and the scroller keeps the pointer), so a swipe made then never reached the plain handler, which gives
 * up on a pointer something else consumed. When [watch] says the content has scrolled within the last moment, this watches the touch in the
 * initial pass, before the content: the finger going sideways past the touch slop (more sideways than up and down) takes the drag (the scroller is
 * cancelled, its fling stops) and reports it the same way. Otherwise it is the plain handler, so a slider, a horizontal list or a text selection
 * still keeps its own drag — including a row whose buttons consume the touch-down (the composer's chips, #870).
 */
suspend fun androidx.compose.ui.input.pointer.PointerInputScope.detectSidewaysDrags(
    watch: VerticalScrollWatch,
    onTouch: () -> Unit = { },
    onDragStart: (androidx.compose.ui.geometry.Offset) -> Unit = { },
    onDragEnd: () -> Unit = { },
    onDragCancel: () -> Unit = { },
    onHorizontalDrag: (change: PointerInputChange, dragAmount: Float) -> Unit,
) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        // Every touch on the lists (a tap too) says so, so an idle hint can start its wait over (#898); nothing is consumed.
        onTouch()
        if (SwipeTouch.protectsTextGesture(down.id.value, down.uptimeMillis, down.position, viewConfiguration.doubleTapTimeoutMillis)) return@awaitEachGesture
        if (watch.scrolling() || (down.isConsumed && !SwipeTouch.startsInHorizontalScroller(down.position))) {
            // (the scroller has the touch already; the moves that follow are taken before it sees them)
            var total = androidx.compose.ui.geometry.Offset.Zero
            var started = false
            var ended = false
            while (true) {
                val event = awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                if (!change.pressed) {
                    if (!started) {
                        // A swipe that reaches the app as a down and a lift (its moves were held up by a busy frame) is still a swipe.
                        val whole = total + change.positionChangeIgnoreConsumed()
                        if (kotlin.math.abs(whole.x) > viewConfiguration.touchSlop && kotlin.math.abs(whole.x) > kotlin.math.abs(whole.y)) {
                            started = true
                            onDragStart(change.position)
                            onHorizontalDrag(change, whole.x)
                        }
                    }
                    if (started) { change.consume(); ended = true; onDragEnd() }
                    break
                }
                val moved = change.positionChangeIgnoreConsumed()
                if (!started) {
                    total += moved
                    val sideways = kotlin.math.abs(total.x)
                    val updown = kotlin.math.abs(total.y)
                    if (sideways > viewConfiguration.touchSlop && sideways > updown) {
                        started = true
                        onDragStart(change.position)
                        change.consume()
                        onHorizontalDrag(change, total.x)
                    } else if (updown > viewConfiguration.touchSlop && updown > sideways) {
                        break
                    }
                } else {
                    change.consume()
                    onHorizontalDrag(change, moved.x)
                }
            }
            if (started && !ended) onDragCancel()
            return@awaitEachGesture
        }
        var overSlop = 0f
        val drag = awaitHorizontalTouchSlopOrCancellation(down.id) { change, over ->
            change.consume()
            overSlop = over
        }
        if (drag != null) {
            onDragStart(drag.position)
            onHorizontalDrag(drag, overSlop)
            if (horizontalDrag(drag.id) { onHorizontalDrag(it, it.positionChange().x); it.consume() }) onDragEnd() else onDragCancel()
        }
    }
}
