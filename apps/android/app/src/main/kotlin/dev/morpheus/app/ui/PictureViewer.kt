package dev.morpheus.app.ui

import androidx.compose.material3.Surface
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import dev.morpheus.app.downloadMedia
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.positionChangeIgnoreConsumed
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import uniffi.morpheus_ffi.MediaHandle

/** The biggest a picture is zoomed to. */
private const val MAX_ZOOM = 6f

/** How far a double tap zooms. */
private const val TAP_ZOOM = 2.5f

/**
 * The room's pictures full screen (#411): a swipe goes to the next or the one before, a pinch zooms, a drag moves a zoomed
 * picture, a double tap zooms in and out, a tap closes, and a committed swipe down or past either end closes (#820).
 * `state` of the viewer says which one it is ("2/3"), of the picture how far it is zoomed.
 */
@Composable
fun PictureViewer(pictures: List<MediaHandle>, start: Int, onClose: () -> Unit) {
    // A window of its own: the chat's swipe back to its list never sees the finger that pages through the pictures.
    // The dialog's window reports no system-bar insets of its own (#919), so the room they take is read here, in the
    // app's own composition, and handed to the viewer's chrome.
    val density = LocalDensity.current
    val top = with(density) { WindowInsets.statusBars.getTop(this).toDp() }
    val bottom = with(density) { WindowInsets.navigationBars.getBottom(this).toDp() }
    androidx.compose.ui.window.Dialog(onClose, androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) { PictureViewerContent(pictures, start, onClose, top, bottom) }
}

@Composable
private fun PictureViewerContent(pictures: List<MediaHandle>, start: Int, onClose: () -> Unit, topInset: androidx.compose.ui.unit.Dp, bottomInset: androidx.compose.ui.unit.Dp) {
    val pager = rememberPagerState(initialPage = start.coerceIn(0, (pictures.size - 1).coerceAtLeast(0))) { pictures.size }
    var zoomed by remember { mutableStateOf(false) }
    val position = "${pager.currentPage + 1}/${pictures.size}"
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val haptic = LocalView.current
    // #919: a dialog's window is laid out in the display's safe area (below the status bar and its cutout) but sized like
    // the whole display, so its foot — and anything resting there, the Download pill especially — is drawn past the bottom
    // edge of the screen. Put the window on the display's own frame (as the activity's window is): the picture fills the
    // screen, edge to edge, and its chrome is laid out against the screen's real bottom, above the navigation bar.
    DisposableEffect(haptic) {
        val window = haptic.findDialogWindow()
        window?.let {
            val attrs = it.attributes
            if (android.os.Build.VERSION.SDK_INT >= 30) {
                attrs.layoutInDisplayCutoutMode = android.view.WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            } else if (android.os.Build.VERSION.SDK_INT >= 28) {
                attrs.layoutInDisplayCutoutMode = android.view.WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
            it.attributes = attrs
            it.addFlags(android.view.WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN)
            // White bar icons over the black the picture is drawn on.
            androidx.core.view.WindowCompat.getInsetsController(it, haptic).apply {
                isAppearanceLightStatusBars = false
                isAppearanceLightNavigationBars = false
            }
        }
        onDispose { window?.clearFlags(android.view.WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN) }
    }
    val drag = remember { SwipeDrag(haptic) }
    val offsetX = remember { Animatable(0f) }
    val offsetY = remember { Animatable(0f) }
    var width by remember { mutableFloatStateOf(1f) }
    var height by remember { mutableFloatStateOf(1f) }
    var closing by remember { mutableStateOf(false) }
    val isZoomed by rememberUpdatedState(zoomed)
    val pageCount by rememberUpdatedState(pictures.size)
    val closeViewer by rememberUpdatedState(onClose)
    SurfaceBox(
        Modifier
            .fillMaxSize()
            .semantics { stateDescription = position }
            .testTag("image-viewer"),
        color = Identity.MediaBackdrop,
    ) {
        Box(
            Modifier
                .fillMaxSize()
                .onSizeChanged {
                    width = it.width.toFloat().coerceAtLeast(1f)
                    height = it.height.toFloat().coerceAtLeast(1f)
                }
                .pointerInput(Unit) {
                    fun leastFor(mode: Int): Float =
                        if (mode == 1 || (pager.currentPage == 0 && pageCount > 1)) 0f else Float.NEGATIVE_INFINITY

                    fun finish(mode: Int, commit: Boolean) {
                        val anim = if (mode == 1) offsetY else offsetX
                        if (commit) {
                            closing = true
                            val target = if (mode == 1) height else if (drag.total < 0f) -width else width
                            scope.launch {
                                anim.animateTo(target, Motion.dismiss())
                                closeViewer()
                            }
                        } else {
                            scope.launch { anim.animateTo(0f, Motion.release()) }
                        }
                    }

                    fun tryStart(delta: Offset, change: androidx.compose.ui.input.pointer.PointerInputChange): Int {
                        val absX = abs(delta.x)
                        val absY = abs(delta.y)
                        if (absY > viewConfiguration.touchSlop && absY > absX) {
                            if (delta.y <= 0f) return -1
                            drag.start(offsetY.value)
                            drag.move(change, delta.y, least = 0f)
                            return 1
                        }
                        if (absX > viewConfiguration.touchSlop && absX >= absY) {
                            val pastFirst = pager.currentPage == 0 && delta.x > 0f
                            val pastLast = pager.currentPage == pageCount - 1 && delta.x < 0f
                            if ((pastFirst || pastLast) && abs(pager.currentPageOffsetFraction) < 0.05f) {
                                drag.start(offsetX.value)
                                drag.move(change, delta.x, least = leastFor(2))
                                return 2
                            }
                            return -1
                        }
                        return 0
                    }

                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                        if (isZoomed || closing) return@awaitEachGesture
                        var total = Offset.Zero
                        // mode: 0 = undecided, 1 = swipe down, 2 = swipe past a gallery edge, -1 = leave to the pager/picture
                        var mode = 0
                        var settled = false
                        while (true) {
                            val event = awaitPointerEvent(PointerEventPass.Initial)
                            if (event.changes.count { it.pressed } > 1) {
                                if (mode == 1 || mode == 2) {
                                    drag.cancel()
                                    finish(mode, commit = false)
                                }
                                settled = true
                                break
                            }
                            val change = event.changes.firstOrNull { it.id == down.id } ?: break
                            val moved = change.positionChangeIgnoreConsumed()
                            if (!change.pressed) {
                                settled = true
                                if (mode == 0 && !isZoomed) {
                                    val started = tryStart(total + moved, change)
                                    if (started > 0) mode = started
                                }
                                if (mode == 1 || mode == 2) {
                                    change.consume()
                                    val span = if (mode == 1) height else width
                                    finish(mode, commit = drag.commits(span))
                                }
                                break
                            }
                            if (mode == -1) continue
                            if (mode == 0) {
                                if (isZoomed) {
                                    mode = -1
                                    continue
                                }
                                total += moved
                                mode = tryStart(total, change)
                                if (mode > 0) {
                                    change.consume()
                                    val anim = if (mode == 1) offsetY else offsetX
                                    scope.launch { anim.snapTo(drag.total) }
                                }
                            } else {
                                change.consume()
                                val delta = if (mode == 1) moved.y else moved.x
                                drag.move(change, delta, least = leastFor(mode))
                                val anim = if (mode == 1) offsetY else offsetX
                                scope.launch { anim.snapTo(drag.total) }
                            }
                        }
                        if (!settled && !closing && (mode == 1 || mode == 2)) {
                            drag.cancel()
                            finish(mode, commit = false)
                        }
                    }
                },
        ) {
            HorizontalPager(
                pager,
                Modifier.fillMaxSize().graphicsLayer {
                    translationX = offsetX.value
                    translationY = offsetY.value
                },
                userScrollEnabled = !zoomed,
            ) { page ->
                ZoomablePicture(pictures[page], current = page == pager.currentPage, onZoomed = { zoomed = it }, onClose = onClose)
            }
        }
        if (pictures.size > 1) {
            Surface(modifier = Modifier.align(Alignment.TopCenter).padding(top = topInset + Space.xl).testTag("viewer-count"), color = Identity.MediaBackdrop.copy(alpha = 0.5f), shape = CircleShape) {
                Text(
                    "${pager.currentPage + 1} / ${pictures.size}",
                    Modifier.padding(horizontal = Space.md, vertical = Space.xs),
                    color = onColour(Identity.MediaBackdrop),
                    style = MaterialTheme.typography.labelLarge,
                )
            }
        }
        // #919: saving the picture is what the viewer is for, so it is said in words and sits in reach of the thumb: an
        // opaque Material 3 tonal pill (its fill and its word are the theme's own secondary-container pair, which the
        // theme keeps in contrast, so the label reads on it in every theme over any picture), with the download icon and
        // the word, centred at the foot of the picture just above the navigation bar.
        FilledTonalButton(
            onClick = {
                val media = pictures.getOrNull(pager.currentPage)
                if (media != null) {
                    scope.launch {
                        val msg = context.downloadMedia(media, "image.png")
                        if (msg != null) Toasts.say(msg, "viewer-download-toast")
                    }
                }
            },
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .padding(bottom = bottomInset + Space.md)
                .heightIn(min = Size.target)
                .testTag("viewer-download"),
            shape = RoundedCornerShape(Radius.pill),
        ) {
            GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_download, size = 20.dp)
            Text(t("Download"), Modifier.padding(start = Space.sm), style = MaterialTheme.typography.labelLarge)
        }
    }
}

@Composable
private fun ZoomablePicture(media: MediaHandle, current: Boolean, onZoomed: (Boolean) -> Unit, onClose: () -> Unit) {
    val bitmap by produceState<ImageBitmap?>(null, media.key()) { value = Images.load(media, 2048, 2048) }
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    val zoomText = String.format(java.util.Locale.ROOT, "zoom %.1f", scale)
    fun within(o: Offset, s: Float, width: Float, height: Float): Offset {
        val x = (s - 1f) * width / 2f
        val y = (s - 1f) * height / 2f
        return Offset(o.x.coerceIn(-x, x), o.y.coerceIn(-y, y))
    }
    Box(
        Modifier
            .fillMaxSize()
            .clipToBounds()
            .pointerInput(Unit) {
                // One finger: a tap closes, two taps zoom in and out (a drag is the pager's, or moves a zoomed picture); a pinch always zooms.
                // (Done here, not with detectTapGestures: inside the pager the down is taken before that sees it.)
                awaitEachGesture {
                    val first = awaitFirstDown(requireUnconsumed = false)
                    var moved = false
                    do {
                        val event = awaitPointerEvent()
                        val pinching = event.changes.count { it.pressed } > 1
                        if (pinching) moved = true
                        if ((event.changes.first().position - first.position).getDistance() > viewConfiguration.touchSlop) moved = true
                        if (pinching || scale > 1f) {
                            val zoom = event.calculateZoom()
                            val pan = event.calculatePan()
                            scale = (scale * zoom).coerceIn(1f, MAX_ZOOM)
                            offset = if (scale <= 1f) Offset.Zero else within(offset + pan, scale, size.width.toFloat(), size.height.toFloat())
                            onZoomed(scale > 1f)
                            event.changes.forEach { if (it.positionChanged()) it.consume() }
                        }
                    } while (event.changes.any { it.pressed })
                    if (moved) return@awaitEachGesture
                    val second = withTimeoutOrNull(viewConfiguration.doubleTapTimeoutMillis) { awaitFirstDown(requireUnconsumed = false) }
                    if (second == null) {
                        onClose()
                    } else {
                        if (scale > 1f) { scale = 1f; offset = Offset.Zero } else scale = TAP_ZOOM
                        onZoomed(scale > 1f)
                        do { val event = awaitPointerEvent() } while (event.changes.any { it.pressed })
                    }
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        bitmap?.let {
            Image(
                it, null,
                Modifier
                    .fillMaxSize()
                    .graphicsLayer { scaleX = scale; scaleY = scale; translationX = offset.x; translationY = offset.y }
                    .then(if (current) Modifier.semantics { stateDescription = zoomText }.testTag("viewer-picture") else Modifier),
                contentScale = ContentScale.Fit,
            )
        }
    }
}
