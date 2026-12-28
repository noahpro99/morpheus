package dev.morpheus.app.ui

import androidx.compose.material3.IconButton
import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.lazy.items as listItems
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ListItem
import androidx.compose.material3.Surface
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable

import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.input.nestedscroll.nestedScroll
import kotlinx.coroutines.launch
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.morpheus.app.CallModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.morpheus_ffi.CallCard
import uniffi.morpheus_ffi.CallPerson
import uniffi.morpheus_ffi.CallPhase
import uniffi.morpheus_ffi.CallSnapshot
import uniffi.morpheus_ffi.CardKind
import uniffi.morpheus_ffi.callCardMenu

internal val speakingGreen = Identity.Green

/**
 * The call, full screen, over the screen it covers (which stays composed under it, so it is there the moment the call goes, #572); a
 * dark scrim between them fades out as the call is pulled down.
 */
@Composable
fun CallScreen(calls: CallModel, snapshot: CallSnapshot, onChat: () -> Unit = {}) {
    var progress by remember { mutableFloatStateOf(0f) }
    var dismissed by remember { mutableStateOf(false) }
    val releasing by calls.releasing.collectAsState()
    Box(Modifier.fillMaxSize()) {
        // The scrim swallows touches while the call covers the screen, but the moment a swipe down is let go and the sheet slides
        // away it stops intercepting pointers: buttons on the screen under it work at once, not after the floating window renders (#683, #691).
        Surface(Modifier.fillMaxSize().testTag("call-scrim").then(if (dismissed) Modifier else Modifier.pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } } }).graphicsLayer { alpha = ScrimAlpha * (1f - progress) }, color = Identity.MediaBackdrop) {}
        CallPanel(calls, snapshot, onChat, onDismiss = { dismissed = true }) { progress = it }
    }
}

private const val ScrimAlpha = 0.32f

/** The call: a card for each person (and each shared screen), and the controls. */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun CallPanel(calls: CallModel, snapshot: CallSnapshot, onChat: () -> Unit, onDismiss: () -> Unit = {}, onProgress: (Float) -> Unit) {
    BackHandler { if (snapshot.phase == CallPhase.FAILED) calls.dismiss() else { calls.letGo(); calls.show(false) } }
    androidx.compose.runtime.DisposableEffect(Unit) {
        dev.morpheus.app.AppState.callPanelOpen = true
        onDispose { dev.morpheus.app.AppState.callPanelOpen = false }
    }
    val speaker by calls.speaker.collectAsState()
    var panel by remember { mutableStateOf<String?>(null) }
    // The focused card is kept in the call model (#949): the floating window and the small window show it, and the screen comes back on it.
    var focused by remember { mutableStateOf(calls.focusedKey.value) }
    androidx.compose.runtime.LaunchedEffect(focused) { calls.focus(focused) }
    val hidden by calls.hiddenVideo.collectAsState()
    // The screen stays on while video is being watched (#541): a picture on a card (not hidden), or my own camera.
    val watching = snapshot.camera || snapshot.cards.any { it.feed != null && it.userId !in hidden }
    val view = androidx.compose.ui.platform.LocalView.current
    androidx.compose.runtime.DisposableEffect(watching) {
        view.keepScreenOn = watching
        dev.morpheus.app.AppState.keepScreenOn = watching
        onDispose { view.keepScreenOn = false; dev.morpheus.app.AppState.keepScreenOn = false }
    }
    // A swipe down minimises the call to its strip (#474): the screen follows the finger, a short slow drag springs back. A drag the call's own
    // lists or sliders take (they consume it first) is theirs.
    val drop = remember { androidx.compose.animation.core.Animatable(0f) }
    var height by remember { mutableFloatStateOf(1f) }
    // Proper velocity tracking (#691): the true release velocity from pointer history over a short window, not the single last move before release.
    val flick = remember { FlickTracker() }
    // How far the finger has pulled, kept here at once (the animatable follows through a coroutine, so it lags at the moment the finger lifts).
    val pulled = remember { floatArrayOf(0f) }
    val progress by androidx.compose.runtime.rememberUpdatedState(onProgress)
    androidx.compose.runtime.LaunchedEffect(Unit) {
        androidx.compose.runtime.snapshotFlow { (drop.value / height).coerceIn(0f, 1f) }.collect {
            progress(it)
            dev.morpheus.app.AppState.callPanelTop = drop.value
            dev.morpheus.app.AppState.noteScrim(ScrimAlpha * (1f - it), it == 0f)
        }
    }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    // The cards' grid takes vertical drags first: what it cannot scroll (a pull down at its top) comes back here as leftover and pulls the screen.
    // The slide that takes the screen away runs as a job of its own: tapping the floating window while it goes cancels it and brings the screen back (#632).
    var slide by remember { mutableStateOf<kotlinx.coroutines.Job?>(null) }
    // A committed dismiss is under way; a second let-go (drag end + fling) never rejects anything, it is simply already going (#691b).
    var dismissing by remember { mutableStateOf(false) }
    val reopened by calls.reopened.collectAsState()
    androidx.compose.runtime.LaunchedEffect(reopened) {
        if (slide?.isActive == true) {
            slide?.cancel()
            pulled[0] = 0f
            dismissing = false
            drop.animateTo(0f, Motion.release())
        }
    }
    val release: (Float) -> Unit = release@{ velocity ->
        if (dismissing) return@release
        // Fast flick down (proper tracked velocity > 1000f px/s) or a long pull down (pulled > 0.15f * height) (#691).
        val goes = pulled[0] > 0.15f * height || velocity > 1000f
        if (goes && snapshot.phase != CallPhase.FAILED) {
            // Fast flick / long pull down: dismiss at once (#691): let go, hide, slide away fast; no spring-back, no blocked touches.
            dismissing = true
            onDismiss()
            slide?.cancel()
            val began = android.os.SystemClock.elapsedRealtime()
            dev.morpheus.app.AppState.floatShownMs = -1
            dev.morpheus.app.AppState.releasedAt = began
            slide = scope.launch {
                try {
                    calls.letGo()
                    val reopenedBefore = calls.reopened.value
                    calls.releasing(true)
                    calls.show(false)
                    // Snappy like pressing Back (#683): a short dismiss tween, not the lingering 200-300 ms release; nothing waits on it.
                    drop.animateTo(height, Motion.dismiss())
                    // (A tap on the floating window that came in as the slide ended reopened the call before this job could be cancelled: it stays open.)
                    if (calls.reopened.value != reopenedBefore) {
                        pulled[0] = 0f
                        calls.releasing(false)
                        drop.animateTo(0f, Motion.release())
                        return@launch
                    }
                    dev.morpheus.app.AppState.lastDismissMs = android.os.SystemClock.elapsedRealtime() - began
                } finally {
                    // `releasing` ends the moment the slide is done; nothing keeps touches blocked until the floating window renders (#683, #691).
                    calls.releasing(false)
                    dismissing = false
                }
            }
            return@release
        }
        // A short slow pull springs back; never blocks the screen, never rejected by a running slide (#691b).
        slide = scope.launch { drop.animateTo(0f, Motion.release()) }
    }
    val pull = remember {
        object : androidx.compose.ui.input.nestedscroll.NestedScrollConnection {
            override fun onPreScroll(available: androidx.compose.ui.geometry.Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): androidx.compose.ui.geometry.Offset {
                if (focused != null || dismissing || source != androidx.compose.ui.input.nestedscroll.NestedScrollSource.UserInput) return androidx.compose.ui.geometry.Offset.Zero
                if (pulled[0] > 0f && available.y < 0f) {
                    val back = available.y.coerceAtLeast(-pulled[0])
                    pulled[0] += back
                    val to = pulled[0]
                    scope.launch { drop.snapTo(to) }
                    return androidx.compose.ui.geometry.Offset(0f, back)
                }
                return androidx.compose.ui.geometry.Offset.Zero
            }

            override fun onPostScroll(consumed: androidx.compose.ui.geometry.Offset, available: androidx.compose.ui.geometry.Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): androidx.compose.ui.geometry.Offset {
                if (focused != null || dismissing || source != androidx.compose.ui.input.nestedscroll.NestedScrollSource.UserInput) return androidx.compose.ui.geometry.Offset.Zero
                if (available.y > 0f) {
                    pulled[0] += available.y
                    val to = pulled[0]
                    scope.launch { drop.snapTo(to) }
                    return androidx.compose.ui.geometry.Offset(0f, available.y)
                }
                return androidx.compose.ui.geometry.Offset.Zero
            }

            override suspend fun onPreFling(available: androidx.compose.ui.unit.Velocity): androidx.compose.ui.unit.Velocity {
                if (focused == null && pulled[0] > 0f) {
                    release(available.y)
                    return available
                }
                return androidx.compose.ui.unit.Velocity.Zero
            }

            override suspend fun onPostFling(consumed: androidx.compose.ui.unit.Velocity, available: androidx.compose.ui.unit.Velocity): androidx.compose.ui.unit.Velocity {
                if (focused != null || dismissing) return available
                if (pulled[0] > 0f) release(available.y + consumed.y)
                return available
            }
        }
    }
    var menuCard by remember { mutableStateOf<CallCard?>(null) }
    // #932: the call's controls live in a standard (not modal) Material 3 bottom sheet that is always open: its peek is the row
    // of the main buttons, a swipe up on its handle reveals the rest (the duration and the extra controls), and it never hides
    // (skipHiddenState: a swipe down settles back on the peek).
    val sheet = androidx.compose.material3.rememberStandardBottomSheetState(
        initialValue = androidx.compose.material3.SheetValue.PartiallyExpanded,
        skipHiddenState = true,
    )
    val scaffold = androidx.compose.material3.rememberBottomSheetScaffoldState(bottomSheetState = sheet)
    // #932 (review, 2026-12-15): a standard sheet measures its content in full (the swipe up moves it by that height) and paints
    // it from the sheet's top, so at rest the hidden part is laid out past the window. It used to show in the navigation bar's
    // band, where the window still draws under the scaffold (the timer read "0:00" at the very bottom of the screen, under the
    // gesture bar). Only what the sheet has actually raised is drawn: the handle and the visible part of the sheet's content.
    var scaffoldHeight by remember { mutableFloatStateOf(0f) }
    val sheetRaised = sheet.targetValue == androidx.compose.material3.SheetValue.Expanded || sheet.currentValue == androidx.compose.material3.SheetValue.Expanded
    val sheetClip = Modifier.drawWithContent {
        val peek = CallPeek.toPx()
        val handle = CallSheetHandle.toPx()
        val offset = runCatching { sheet.requireOffset() }.getOrElse { scaffoldHeight - peek }
        val visible = (scaffoldHeight - offset - handle).coerceIn(0f, size.height)
        clipRect(right = size.width, bottom = visible) { this@drawWithContent.drawContent() }
    }
    // A phone's back (Escape) collapses the expanded sheet to its peek first, the call going on.
    BackHandler(enabled = sheet.currentValue == androidx.compose.material3.SheetValue.Expanded) {
        scope.launch { sheet.partialExpand() }
    }
    SurfaceColumn(
        Modifier.fillMaxSize()
            .onSizeChanged { height = it.height.toFloat().coerceAtLeast(1f) }
            .offset { androidx.compose.ui.unit.IntOffset(0, drop.value.toInt()) }
            .then(if (dismissing) Modifier else Modifier.nestedScroll(pull))
            .pointerInput(snapshot.phase, focused) {
                if (focused != null) return@pointerInput
                detectVerticalDragGestures(
                    onDragStart = { flick.reset(); pulled[0] = 0f },
                    onDragEnd = { release(flick.velocity()) },
                    onDragCancel = { flick.reset(); pulled[0] = 0f; scope.launch { drop.animateTo(0f, Motion.release()) } },
                ) { change, amount ->
                    flick.add(change, amount)
                    pulled[0] = (pulled[0] + amount).coerceAtLeast(0f)
                    val to = pulled[0]
                    scope.launch { drop.snapTo(to) }
                }
            }
            .clip(RoundedCornerShape(topStart = Radius.lg, topEnd = Radius.lg))
            .testTag("call-screen"),
        color = MaterialTheme.colorScheme.surface,
        contentModifier = Modifier.statusBarsPadding().navigationBarsPadding(),
    ) {
        // #932 (review, 2026-12-15): this is the swipe-down-to-minimise grip (#474), not a second sheet handle: the whole call
        // screen follows a pull down (to the floating strip), and this pill marks where to take hold of it. Keep it; the sheet's
        // own handle is the one on its surface, at the foot.
        Box(
            Modifier
                .fillMaxWidth()
                .padding(vertical = 8.dp),
            contentAlignment = Alignment.Center,
        ) {
            Surface(
                Modifier
                    .width(32.dp)
                    .height(4.dp)
                    .clip(CircleShape),
                color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.4f),
            ) {}
        }
        snapshot.error?.let { Text(it, Modifier.padding(16.dp).testTag("call-error"), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyLarge) }
        androidx.compose.material3.BottomSheetScaffold(
            modifier = Modifier.weight(1f).fillMaxWidth().onSizeChanged { scaffoldHeight = it.height.toFloat() },
            sheetContent = {
                // Scrollable, as a standard sheet's content is: it is measured in full (so the part below the peek is laid out,
                // ready for the swipe up) and a long content still fits a short screen.
                val scroll = rememberScrollState()
                Column(Modifier.fillMaxWidth().then(sheetClip).stretch(scroll).verticalScroll(scroll)) {
                    CallControls(
                        calls = calls,
                        snapshot = snapshot,
                        speaker = speaker,
                        open = sheetRaised,
                        openOutput = { panel = if (panel == OUTPUT_PANEL) null else OUTPUT_PANEL },
                        outputOpen = panel == OUTPUT_PANEL,
                        closeOutput = { panel = null },
                        openSettings = { panel = SETTINGS_PANEL },
                        openInvite = { panel = INVITE_PANEL },
                        onChat = onChat,
                        // An action in the expanded part puts the sheet back on its peek (as #900's More sheet closed), so the
                        // panel or the picture it opens has the whole call screen and nothing of the sheet covers it.
                        collapse = { scope.launch { sheet.partialExpand() } },
                    )
                }
            },
            scaffoldState = scaffold,
            sheetPeekHeight = CallPeek,
            // #932 (user, 2026-12-15): it must LOOK like a Material 3 bottom sheet barely open, not a bar above the buttons: its own
            // surface a shade off the call's backdrop (surfaceContainerLow), the M3 large sheet's 28 dp rounded top corners, and the
            // M3 drag handle (32x4 dp) centred at its top; no divider line. The theme layer draws no line there, so there is none.
            sheetShape = RoundedCornerShape(topStart = Radius.sheetTop, topEnd = Radius.sheetTop),
            sheetContainerColor = MaterialTheme.colorScheme.surfaceContainerLow,
            // The tag goes on the handle itself: the scaffold merges its drag-handle box into one semantics node (a test reads it
            // in the unmerged tree), and the M3 handle stays its own 32x4 dp pill, centred by the scaffold. A `fillMaxWidth` here
            // would stretch the handle's own Surface across the sheet (a plain bar, what the user saw), so there is none.
            sheetDragHandle = { SheetHandle(tag = "call-controls-sheet-handle") },
            containerColor = MaterialTheme.colorScheme.surface,
        ) {
            // The cards (or a panel drawn in their place) above the sheet; the volume panels are drawn in place of the cards
            // (not as popups, which the e2e bridge cannot see).
            Column(Modifier.fillMaxSize().padding(it)) {
                val screenPanel = panel?.startsWith(SCREEN_PREFIX) == true
                val person = panel?.removePrefix(SCREEN_PREFIX)?.let { id -> snapshot.people.firstOrNull { it.userId == id } }
                if (panel == SETTINGS_PANEL) {
                    CallSettings(calls) { panel = null }
                } else if (panel == INVITE_PANEL) {
                    InvitePanel(calls, snapshot) { panel = null }
                } else if (panel != null && person != null) {
                    CardMenuPanel(calls, snapshot, person, screenPanel) { panel = null }
                } else if (snapshot.cards.firstOrNull { it.key == focused } != null) {
                    FocusedCard(calls, snapshot, snapshot.cards.first { it.key == focused }, leave = { calls.letGo(); calls.show(false) }) { focused = null }
                } else {
                    val cardGrid = androidx.compose.foundation.lazy.grid.rememberLazyGridState()
                    LazyVerticalGrid(
                        GridCells.Fixed(if (snapshot.cards.size <= 1) 1 else 2),
                        Modifier.stretch(cardGrid).weight(1f).padding(8.dp),
                        state = cardGrid,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
                    ) {
                        items(snapshot.cards, key = { it.key }) { card ->
                            Box(Modifier.animateItem()) { Card(
                                calls,
                                snapshot,
                                card,
                                card.userId in hidden,
                                focus = { focused = card.key },
                                openMenu = { menuCard = card },
                                openVolume = { id ->
                                    menuCard = snapshot.cards.firstOrNull { c -> c.userId == id.removePrefix(SCREEN_PREFIX) || c.key == id } ?: card
                                },
                            ) }
                        }
                    }
                }
            }
        }
        menuCard?.let { card ->
            CardMenuSheet(calls, snapshot, card, onFocus = { focused = card.key }, onClose = { menuCard = null })
        }
    }
}

@Composable
private fun Card(calls: CallModel, snapshot: CallSnapshot, card: CallCard, videoHidden: Boolean, focus: () -> Unit, openMenu: () -> Unit, openVolume: (String) -> Unit) {
    // The ring grows in and fades out (#1029) instead of snapping.
    val ringWidth by androidx.compose.animation.core.animateDpAsState(if (card.speaking) 4.dp else 0.dp, androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.Standard), label = "speaking-ring")
    val ringColour by androidx.compose.animation.animateColorAsState(if (card.speaking) speakingGreen else Color.Transparent, androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.Standard), label = "speaking-colour")
    val own = calls.ownProfile?.invoke()
    val person = snapshot.people.firstOrNull { it.userId == card.userId }
    val avatar = card.avatar ?: if (person?.me == true) own?.avatar else null
    val name = if (card.name == card.userId.trimStart('@').substringBefore(':') && person?.me == true) own?.name ?: card.name else card.name
    val cardColour = personCardColour(avatar, name)
    SurfaceBox(
        Modifier
            .fillMaxWidth()
            .aspectRatio(if (card.kind == CardKind.PERSON) 1f else 16f / 9f)
            .clip(RoundedCornerShape(Radius.card))
            .pointerInput(card.kind) {
                if (card.kind != CardKind.UNWATCHED_SCREEN) {
                    detectTapGestures(
                        onTap = { focus() },
                        onLongPress = { openMenu() },
                    )
                }
            }
            .border(ringWidth, ringColour, RoundedCornerShape(Radius.card))
            // The ring says who is speaking; the card says it to a screen reader and a test too (no dot by the name, #476).
            .semantics { if (card.speaking) stateDescription = t("Speaking") }
            .testTag(if (card.kind == CardKind.SCREEN || card.kind == CardKind.UNWATCHED_SCREEN) "card-screen-${card.name}" else "card-${card.name}"),
        color = cardColour,
    ) {
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        val avatarSize = minOf(112.dp, maxOf(64.dp, maxWidth * 0.4f))
        when (card.kind) {
            CardKind.PERSON -> Avatar(avatar, name, avatarSize)
            CardKind.CAMERA -> if (videoHidden) Avatar(avatar, name, avatarSize) else VideoPicture(calls, card)
            CardKind.SCREEN -> VideoPicture(calls, card)
            CardKind.UNWATCHED_SCREEN -> Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(t("%{name}'s screen", "name" to card.name), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                Button({ calls.watch(card.key, true) }, Modifier.testTag("watch-${card.name}")) { Text(t("Watch")) }
            }
        }
        // My own share says how many watch it (#547): nothing is sent while it is nobody.
        if (card.kind == CardKind.SCREEN && person?.me == true) {
            Surface(
                modifier = Modifier.align(Alignment.TopStart).padding(8.dp).testTag("watchers-note"),
                color = Identity.Scrim,
                shape = RoundedCornerShape(Radius.chip),
            ) {
                Text(
                    if (snapshot.watchers == 0u) t("Nobody is watching") else t("%{n} watching", "n" to snapshot.watchers.toString()),
                    Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                    color = onColour(Identity.MediaBackdrop), style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        if (card.kind == CardKind.SCREEN) {
            IconAction(dev.morpheus.app.R.drawable.ic_ms_close, t("Stop watching"), "stop-watching-${card.name}", { calls.watch(card.key, false) }, Modifier.align(Alignment.TopEnd), tint = onColour(cardColour))
            // The screen's own menu: its sound's volume and mute for me (#436).
            IconAction(dev.morpheus.app.R.drawable.ic_ms_volume_up, t("Stream volume"), "stream-menu-${card.name}", { openMenu() }, Modifier.align(Alignment.TopStart), tint = onColour(cardColour))
        }
        if ((card.kind == CardKind.PERSON || card.kind == CardKind.CAMERA) && person != null && !person.me) {
            IconAction(dev.morpheus.app.R.drawable.ic_ms_volume_up, t("Volume"), "person-volume-${card.name}", { openMenu() }, Modifier.align(Alignment.TopEnd), tint = onColour(cardColour))
        }
        // The game they play: the icon in the bottom right corner (#1057).
        if (card.kind == CardKind.PERSON || card.kind == CardKind.CAMERA) {
            GameBadge(card.userId, 24.dp, "card-game-${card.name}", onColour(Identity.MediaBackdrop), Modifier.align(Alignment.BottomEnd).padding(8.dp))
        }
        Surface(
            Modifier.align(Alignment.BottomStart).padding(8.dp).clip(RoundedCornerShape(Radius.chip)),
            color = Identity.Scrim,
        ) {
        Row(
            Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                if (card.kind == CardKind.SCREEN || card.kind == CardKind.UNWATCHED_SCREEN) t("%{name}'s screen", "name" to dev.morpheus.app.Streamer.name(card.name)) else dev.morpheus.app.Streamer.name(name),
                color = onColour(Identity.MediaBackdrop), style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            if (card.kind == CardKind.SCREEN) StreamMutedMark(card, "stream-muted-${card.name}")
            if (card.kind != CardKind.SCREEN && card.kind != CardKind.UNWATCHED_SCREEN) {
                // A small copy of the game icon right after the name.
                GameBadge(card.userId, 16.dp, "card-game-name-${card.name}", onColour(Identity.MediaBackdrop))
                if (person?.deafened == true || person?.muted == true || card.alert) {
                    GlyphIcon(
                        if (person?.deafened == true) dev.morpheus.app.R.drawable.ic_lucide_headphone_off else dev.morpheus.app.R.drawable.ic_ms_mic_off,
                        Modifier.testTag("${if (person?.deafened == true) "deafened" else "muted"}-${card.name}"),
                        size = 16.dp,
                        // (The card is the call's dark media backdrop in every theme: the grey of a mute of their own is the light one that reads on it, #763.)
                        tint = if (card.alert) MaterialTheme.colorScheme.error else onColour(Identity.MediaBackdrop).copy(alpha = 0.72f),
                    )
                }
            }
        }
        }
    }
    }
}

/**
 * The red muted speaker on a shared screen whose sound I muted for myself (#1061): the alert red of every mute by me (#763), so it reads as mine,
 * not the sharer's. It fades in and out (#1029). The core says when (`CallCard.streamMuted`: a share with sound, not my own).
 */
@Composable
private fun StreamMutedMark(card: CallCard, tag: String) {
    androidx.compose.animation.AnimatedVisibility(
        visible = card.streamMuted,
        enter = androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.Standard)),
        exit = androidx.compose.animation.fadeOut(androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.Standard)),
    ) {
        GlyphIcon(
            dev.morpheus.app.R.drawable.ic_ms_volume_off,
            Modifier.testTag(tag),
            size = 16.dp,
            tint = MaterialTheme.colorScheme.error,
        )
    }
}

/** A camera or a shared screen: the pictures of its feed as they arrive. */
@Composable
internal fun VideoPicture(calls: CallModel, card: CallCard, modifier: Modifier = Modifier) {
    val feed = card.feed ?: return
    var picture by remember(feed) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(feed) {
        var seen = -1L
        while (true) {
            try {
                val frame = withContext(Dispatchers.Default) { calls.frame(feed) }
                if (frame != null && frame.seq.toLong() != seen) {
                    seen = frame.seq.toLong()
                    val decoded = withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(frame.jpeg, 0, frame.jpeg.size)?.asImageBitmap() }
                    if (decoded != null) picture = decoded
                }
            } catch (_: Throwable) {}
            delay(100)
        }
    }
    val shown = picture
    if (shown != null) {
        Image(shown, card.name, Modifier.fillMaxSize().then(modifier).testTag(if (card.kind == CardKind.SCREEN) "video-screen-${card.name}" else "video-${card.name}"), contentScale = ContentScale.Fit)
    } else {
        Text("…", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
    }
}

@Composable
private fun CallControls(
    calls: CallModel,
    snapshot: CallSnapshot,
    speaker: Boolean,
    // Whether the sheet has left its peek (it is swiped up or on its way): what belongs to its expanded part is drawn then.
    open: Boolean,
    openOutput: () -> Unit,
    outputOpen: Boolean,
    closeOutput: () -> Unit,
    openSettings: () -> Unit,
    openInvite: () -> Unit,
    onChat: () -> Unit,
    collapse: () -> Unit,
) {
    // The voice-call duration timer (#690): `uniffi.morpheus_ffi.callTimer` against the call's start, `now` ticking every
    // second so it updates live while connected. In the sheet's expanded part (#932): hidden until it is swiped up for more.
    var nowMs by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(snapshot.startedMs) {
        while (true) {
            nowMs = System.currentTimeMillis()
            delay(1000)
        }
    }
    val timerText = uniffi.morpheus_ffi.callTimer(nowMs.toULong(), snapshot.startedMs)
    // The controls' structure is the core's (#963): their order, ids, words and the icons that do not change with the state; the app keeps what a control holds.
    val def = rememberScreen(
        "call",
        *listOfNotNull(
            "can-video".takeIf { snapshot.canSendVideo }, "can-share".takeIf { snapshot.canShareScreen },
            "camera-on".takeIf { snapshot.camera }, "can-flip-camera".takeIf { calls.canFlipCamera },
        ).toTypedArray(),
    )
    fun c(id: String) = def.sections.flatMap { it.items }.first { it.id == id }
    // The connection quality (#440) sits in the sheet's expanded part (#932): bars, and a tap shows the round-trip delay.
    var showPing by remember { mutableStateOf(false) }
    var signal by remember { mutableStateOf(uniffi.morpheus_ffi.callConnectionSignal()) }
    LaunchedEffect(snapshot.phase) { while (snapshot.phase == CallPhase.CONNECTED) { signal = uniffi.morpheus_ffi.callConnectionSignal(); delay(1000) } }
    // One control bar (#899): the Material 3 expressive connected group (like the action buttons above the notifications) and,
    // at its end, the hang-up as a pill of the same height and ends, so the two read as one balanced row. A segment keeps its
    // 48 dp target: where the row would squeeze them below that, Share screen (then Camera) waits in the expanded part.
    val sharing = snapshot.people.any { it.me && it.screen }
    val width = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp.dp
    val reserved = 8.dp * 2 + 8.dp + HangUpWidth + 8.dp // the row's padding, the gap, the pill, the group's own padding
    // Every control is drawn from the call screen's first frame, in the place it keeps (#945): the ones that cannot work yet (the call is still
    // connecting) are greyed out, never missing, so nothing appears or shifts when the call connects.
    val usable = snapshot.phase == CallPhase.CONNECTED
    var dockShare = snapshot.canShareScreen
    var dockCamera = snapshot.canSendVideo
    fun segments() = 3 + (if (dockShare) 1 else 0) + (if (dockCamera) 1 else 0) // mute, deafen, speaker
    if ((width - reserved) / segments() < Size.target) dockShare = false
    if ((width - reserved) / segments() < Size.target) dockCamera = false

    // (A call that failed keeps its controls, the hang-up included: the reason is shown above, and the red end-call
    // control ends it where it always is, whether the join never got a handle or the call failed after (#843).)

    Column(Modifier.fillMaxWidth().testTag("call-dock")) {
        // The sheet's peek (#932): the top row, always on screen at the foot of the call.
        Row(
            Modifier.fillMaxWidth().testTag("call-controls-peek").padding(horizontal = 8.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ConnectedGroup(Modifier.weight(1f)) {
                ControlSegment(if (snapshot.muted) dev.morpheus.app.R.drawable.ic_ms_mic_off_fill else dev.morpheus.app.R.drawable.ic_ms_mic, c("call-mute").label, c("call-mute").id, snapshot.muted, Modifier.weight(1f)) { calls.toggleMute() }
                ControlSegment(if (snapshot.deafened) dev.morpheus.app.R.drawable.ic_lucide_headphone_off else dev.morpheus.app.R.drawable.ic_lucide_headphones, c("call-deafen").label, c("call-deafen").id, snapshot.deafened, Modifier.weight(1f)) { calls.toggleDeafen() }
                if (dockCamera) ControlSegment(if (snapshot.camera) dev.morpheus.app.R.drawable.ic_ms_videocam_fill else dev.morpheus.app.R.drawable.ic_ms_videocam, c("call-camera").label, c("call-camera").id, snapshot.camera, Modifier.weight(1f), enabled = usable) { calls.toggleCamera() }
                if (dockShare) ControlSegment(if (sharing) dev.morpheus.app.R.drawable.ic_ms_stop_screen_share_fill else dev.morpheus.app.R.drawable.ic_ms_screen_share, c("call-share").label, c("call-share").id, sharing, Modifier.weight(1f), enabled = usable) { calls.toggleScreenShare() }
                ControlSegment(if (speaker) dev.morpheus.app.R.drawable.ic_ms_volume_up_fill else dev.morpheus.app.R.drawable.ic_ms_call, c("call-speaker").label, c("call-speaker").id, speaker, Modifier.weight(1f), onClick = openOutput)
            }
            HangUpPill(c("call-hangup").label, c("call-hangup").id, requireNotNull(iconRes(c("call-hangup").icon)), Modifier.width(HangUpWidth)) { calls.hangUp() }
        }
        // #932: what a swipe up on the sheet's handle reveals: the call's duration and the rest of the controls (they were
        // behind #900's More button, which is gone).
        // #932 (review, 2026-12-15): the timer is the expanded part's first line, so at rest it is not drawn at all (it used to
        // show at the very bottom of the screen, in the gesture bar's band). It is composed once the sheet is on its way up, into
        // a line reserved at the same height either way, so nothing under it moves when it appears.
        val timerLine = with(androidx.compose.ui.platform.LocalDensity.current) { MaterialTheme.typography.labelMedium.lineHeight.toDp() }
        Column(Modifier.fillMaxWidth().padding(bottom = 16.dp)) {
            Box(Modifier.fillMaxWidth().height(timerLine + 8.dp), contentAlignment = Alignment.Center) {
                if (open) {
                    Text(
                        timerText.orEmpty(),
                        Modifier.fillMaxWidth().testTag(c("call-vc-timer").id),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.labelMedium,
                        textAlign = TextAlign.Center,
                    )
                }
            }
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                // Call settings, Invite, Open chat from the left: the one most often wanted mid-call, the chat, is under the right thumb (#945).
                LargeAction(requireNotNull(iconRes(c("call-settings").icon)), c("call-settings").label, c("call-settings").id, { collapse(); openSettings() }, Modifier.weight(1f))
                LargeAction(requireNotNull(iconRes(c("call-invite-button").icon)), c("call-invite-button").label, c("call-invite-button").id, { collapse(); openInvite() }, Modifier.weight(1f), enabled = usable)
                LargeAction(requireNotNull(iconRes(c("call-chat").icon)), c("call-chat").label, c("call-chat").id, { collapse(); onChat() }, Modifier.weight(1f))
            }
            if (snapshot.canSendVideo || snapshot.canShareScreen) {
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    // A narrow window moves them here from the bar (#899); on a wide one they are in the peek already.
                    if (snapshot.canSendVideo && !dockCamera) LargeAction(if (snapshot.camera) dev.morpheus.app.R.drawable.ic_ms_videocam_fill else dev.morpheus.app.R.drawable.ic_ms_videocam, c("call-camera").label, c("call-camera").id, { collapse(); calls.toggleCamera() }, Modifier.weight(1f), enabled = usable)
                    if (snapshot.canShareScreen && !dockShare) LargeAction(if (sharing) dev.morpheus.app.R.drawable.ic_ms_stop_screen_share_fill else dev.morpheus.app.R.drawable.ic_ms_screen_share, c("call-share").label, c("call-share").id, { collapse(); calls.toggleScreenShare() }, Modifier.weight(1f), enabled = usable)
                }
            }
            if (snapshot.camera && calls.canFlipCamera) {
                LargeAction(requireNotNull(iconRes(c("call-camera-flip").icon)), c("call-camera-flip").label, c("call-camera-flip").id, { collapse(); calls.flipCamera() }, Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp))
            }
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).heightIn(min = Size.target),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                SignalBars(signal, c("call-signal").label, c("call-signal").id, { showPing = !showPing })
                Text(c("call-signal").label, Modifier.padding(start = 8.dp).weight(1f), style = MaterialTheme.typography.bodyLarge)
                if (showPing && signal.quality != "unknown") {
                    Text(signal.tooltip, Modifier.testTag("call-signal-detail"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }

    // #932: where the call's sound goes is its own modal bottom sheet, the outputs as radio rows.
    if (outputOpen) OutputSheet(calls, closeOutput)
}

/** The corner a segment's press morphs to and back from (#899): Material 3 expressive springs the shape rather than tweening it. */
private val SegmentMorph = androidx.compose.animation.core.spring<androidx.compose.ui.unit.Dp>(dampingRatio = 0.6f, stiffness = 700f)

/**
 * A Material 3 expressive connected button group (#899), like the action buttons above the notifications: one tonal pill
 * holding the segments of related actions, connected by the shared container.
 */
@Composable
private fun ConnectedGroup(modifier: Modifier = Modifier, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    Surface(
        modifier,
        shape = RoundedCornerShape(Radius.pill),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        Row(Modifier.padding(4.dp), verticalAlignment = Alignment.CenterVertically) { content() }
    }
}

/**
 * One segment of the connected group (#899): a 48 dp icon toggle, filled in the accent when on, whose corners morph
 * (a pill at rest, tightening under the finger and springing back) like the notification-shade action buttons.
 */
@Composable
private fun ControlSegment(@androidx.annotation.DrawableRes icon: Int, description: String, tag: String, on: Boolean, modifier: Modifier = Modifier, enabled: Boolean = true, onClick: () -> Unit) {
    val press = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val pressed by press.collectIsPressedAsState()
    val corner by androidx.compose.animation.core.animateDpAsState(if (pressed) Radius.md else if (on) Radius.lg else Radius.pill, SegmentMorph, label = "segment")
    androidx.compose.material3.FilledIconToggleButton(
        on, { onClick() },
        modifier.height(48.dp).semantics { contentDescription = description }.testTag(tag),
        enabled = enabled,
        interactionSource = press,
        shape = RoundedCornerShape(corner),
        colors = androidx.compose.material3.IconButtonDefaults.filledIconToggleButtonColors(
            containerColor = Color.Transparent, contentColor = MaterialTheme.colorScheme.onSurface,
            disabledContainerColor = Color.Transparent,
            checkedContainerColor = MaterialTheme.colorScheme.primary, checkedContentColor = MaterialTheme.colorScheme.onPrimary,
        ),
    ) { GlyphIcon(icon) }
}

/** The hang-up's width: a short pill at the end of the control bar, the same 56 dp height as the group (#899). */
private val HangUpWidth = 72.dp

/** #932: the peek of the call's control sheet: its drag handle (32 dp, #948) and the row of the main controls (56 dp + its 8 dp paddings). */
private val CallPeek = 104.dp

/** The sheet's drag handle's area (#932, #948): the shared one, the 4 dp pill 12 dp from the sheet's top. */
private val CallSheetHandle = SheetHandleArea

/** The end of the call (#899): a danger-coloured pill at the end of the control bar (not full width: that was easy to press by accident), its on-colour from the scheme's error pair. */
@Composable
private fun HangUpPill(label: String, tag: String, icon: Int, modifier: Modifier = Modifier, onClick: () -> Unit) {
    androidx.compose.material3.FilledIconButton(
        { onClick() },
        modifier.height(56.dp).semantics { contentDescription = label }.testTag(tag),
        shape = RoundedCornerShape(Radius.pill),
        colors = androidx.compose.material3.IconButtonDefaults.filledIconButtonColors(containerColor = MaterialTheme.colorScheme.error, contentColor = MaterialTheme.colorScheme.onError),
    ) { GlyphIcon(icon, size = 28.dp) }
}


/** A large action in the More sheet (#900): a Material 3 filled tonal pill with its icon over its label. */
@Composable
private fun LargeAction(@androidx.annotation.DrawableRes icon: Int, label: String, tag: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    androidx.compose.material3.FilledTonalButton(
        onClick,
        modifier.height(80.dp).semantics { contentDescription = label }.testTag(tag),
        enabled = enabled,
        shape = RoundedCornerShape(Radius.pill),
        contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 8.dp, vertical = 12.dp),
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
            GlyphIcon(icon, size = 24.dp)
            Text(label, Modifier.padding(top = 4.dp), style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

private const val SETTINGS_PANEL = "settings"

private const val OUTPUT_PANEL = "output"
private const val INVITE_PANEL = "invite"
private const val SCREEN_PREFIX = "screen:"

/** A volume from 0 to 2 as a percentage, in steps of a tenth. */
internal fun steps(v: Float) = (Math.round(v.coerceIn(0f, 2f) * 10) / 10f)

/** A volume: less, the percentage, more, and a slider; each tagged `<tag>-less`, `-label`, `-more`, `-slider`. */
@Composable
internal fun VolumeRow(label: String, tag: String, start: Float, onChange: (Float) -> Unit) {
    var value by remember { mutableFloatStateOf(steps(start)) }
    ListItem(
        modifier = Modifier.fillMaxWidth().settingsRow().padding(vertical = 8.dp),
        colors = rowColours(false, false),
        headlineContent = { Text(label, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium) },
        supportingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconAction(dev.morpheus.app.R.drawable.ic_ms_remove, t("Less"), "$tag-less", { value = steps(value - 0.1f); onChange(value) })
                Text("${Math.round(value * 100)}%", Modifier.testTag("$tag-label"), style = MaterialTheme.typography.bodyLarge)
                IconAction(dev.morpheus.app.R.drawable.ic_ms_add, t("More"), "$tag-more", { value = steps(value + 0.1f); onChange(value) })
                Slider(value, { value = steps(it); onChange(value) }, Modifier.weight(1f).testTag("$tag-slider"), valueRange = 0f..2f)
            }
        },
    )
}

/**
 * The menu of one call card (#436): the rows the desktop's right-click offers (`call_card_menu`, from
 * `view_model::calls::call_card_items`): the person's volume and mute for me, a camera's Hide video, a
 * shared screen's Stop watching and its sound's volume and mute. Drawn in place of the cards.
 */
@Composable
private fun ColumnScope.CardMenuPanel(calls: CallModel, snapshot: CallSnapshot, person: CallPerson, screen: Boolean, close: () -> Unit) {
    val kept = remember(person.userId) { calls.personVolume(person.userId) }
    var volume by remember(person.userId, screen) { mutableFloatStateOf(if (screen) kept.stream else kept.volume) }
    var muted by remember(person.userId, screen) { mutableStateOf(if (screen) kept.streamMuted else kept.muted) }
    val hidden by calls.hiddenVideo.collectAsState()
    val watching = snapshot.cards.any { it.userId == person.userId && it.kind == CardKind.SCREEN }
    val kind = if (screen) CardKind.SCREEN else if (person.camera || person.userId in hidden || snapshot.cards.any { it.userId == person.userId && it.kind == CardKind.CAMERA }) CardKind.CAMERA else CardKind.PERSON
    val rows = callCardMenu(person.userId, kind, false, volume, muted, person.userId in hidden, watching)
    Column(Modifier.weight(1f).fillMaxWidth().padding(16.dp).testTag("person-volume-panel")) {
        Text(person.name, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.bodyLarge)
        for (row in rows) {
            when (row.action) {
                "volume" -> VolumeRow(row.label, "person-volume", kept.volume) { volume = it; calls.setPersonVolume(person.userId, volume, muted) }
                "stream-volume" -> VolumeRow(row.label, "stream-volume", kept.stream) { volume = it; calls.setStreamVolume(person.userId, volume, muted) }
                "mute" -> Button({ muted = !muted; calls.setPersonVolume(person.userId, volume, muted) }, Modifier.testTag("person-volume-mute")) { Text(row.label) }
                "mute-stream" -> Button({ muted = !muted; calls.setStreamVolume(person.userId, volume, muted) }, Modifier.testTag("stream-volume-mute")) { Text(row.label) }
                "hide-video" -> TextButton({ calls.toggleHideVideo(person.userId) }, Modifier.testTag("card-hide-video").semantics { if (row.checked) stateDescription = "On" }) {
                    Text(row.label)
                    if (row.checked) GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(start = 8.dp))
                }
                "stop-watching" -> TextButton({ calls.watch(person.userId, false); close() }, Modifier.testTag("card-stop-watching")) { Text(row.label) }
            }
        }
        TextButton(close, Modifier.testTag("person-volume-close")) { Text(t("Close")) }
    }
}

/** The call's own settings: the microphone volume. The sound's volume is the system's (the volume keys, #496). */
@Composable
private fun ColumnScope.CallSettings(calls: CallModel, close: () -> Unit) {
    val kept = remember { calls.volumes() }
    Column(Modifier.weight(1f).fillMaxWidth().padding(16.dp).testTag("call-settings-panel")) {
        VolumeRow(t("Microphone volume"), "input-volume", kept.input) { calls.setInputVolume(it) }
        TextButton(close, Modifier.testTag("call-settings-close")) { Text(t("Close")) }
    }
}

/**
 * Where the call's sound goes (#496, #561, #932): its own modal Material 3 bottom sheet, the outputs as radio list items (an
 * icon on each, the current one chosen); a headset coming or going updates the list. A pick moves the sound and closes it.
 */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun OutputSheet(calls: CallModel, close: () -> Unit) {
    var tick by remember { mutableIntStateOf(0) }
    val context = androidx.compose.ui.platform.LocalContext.current
    androidx.compose.runtime.DisposableEffect(Unit) {
        val audio = context.getSystemService(android.content.Context.AUDIO_SERVICE) as android.media.AudioManager
        val watch = object : android.media.AudioDeviceCallback() {
            override fun onAudioDevicesAdded(added: Array<out android.media.AudioDeviceInfo>?) { tick++ }
            override fun onAudioDevicesRemoved(removed: Array<out android.media.AudioDeviceInfo>?) { tick++ }
        }
        audio.registerAudioDeviceCallback(watch, null)
        onDispose { audio.unregisterAudioDeviceCallback(watch) }
    }
    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().padding(bottom = 16.dp).testTag("output-panel")) {
            Text(
                t("Sound output"),
                Modifier.padding(start = 24.dp, end = 24.dp, bottom = 8.dp),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Medium,
            )
            tick
            for (route in calls.routes()) {
                ListItem(
                    headlineContent = { Text(route.label, style = MaterialTheme.typography.bodyLarge) },
                    leadingContent = { GlyphIcon(routeIcon(route.kind), Modifier.testTag("route-icon-${route.key}"), size = 24.dp) },
                    trailingContent = { androidx.compose.material3.RadioButton(selected = route.on, onClick = null) },
                    // #932 (review, 2026-12-15): the rows span the sheet, so they sit on its own surface: Material 3's ListItem
                    // paints `surface`, a second full-width band lighter than the sheet (surfaceContainerLow) in light and dark.
                    colors = rowColours(danger = false, selected = false),
                    modifier = Modifier
                        .fillMaxWidth()
                        .selectable(route.on, role = Role.RadioButton) { calls.chooseRoute(route.key); tick++; close() }
                        .testTag("route-${route.key}"),
                )
            }
        }
    }
}

@androidx.annotation.DrawableRes
private fun routeIcon(kind: String): Int = when (kind) {
    "speaker" -> dev.morpheus.app.R.drawable.ic_ms_volume_up
    "earpiece" -> dev.morpheus.app.R.drawable.ic_ms_call
    "bluetooth" -> dev.morpheus.app.R.drawable.ic_ms_bluetooth
    "headphones" -> dev.morpheus.app.R.drawable.ic_ms_headphones
    else -> dev.morpheus.app.R.drawable.ic_ms_headset_mic
}

/** Ask a friend into the call (#438): your friends, each with a button that invites them (a DM's call: the room's invite; a voice channel: a message with its link). */
@Composable
private fun ColumnScope.InvitePanel(calls: CallModel, snapshot: CallSnapshot, close: () -> Unit) {
    var friends by remember { mutableStateOf<List<uniffi.morpheus_ffi.FriendItem>?>(null) }
    var states by remember { mutableStateOf(mapOf<String, String>()) }
    val direct = calls.isDm(snapshot.roomId)
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    LaunchedEffect(Unit) { friends = try { calls.peopleSuggestions() } catch (_: Exception) { emptyList() } }
    Column(Modifier.weight(1f).fillMaxWidth().padding(16.dp).testTag("call-invite-panel")) {
        Text(if (direct) t("Invite to call") else t("Invite to voice channel"), fontWeight = FontWeight.Bold, style = MaterialTheme.typography.bodyLarge)
        Text(
            if (direct) t("They are invited to this conversation and can join the call.") else t("They get a message with a link that opens the channel."),
            color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium,
        )
        val list = friends
        if (list == null) Text("…", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        else if (list.isEmpty()) Text(t("No friends yet"), Modifier.testTag("call-invite-none"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        val inviteList = androidx.compose.foundation.lazy.rememberLazyListState()
        androidx.compose.foundation.lazy.LazyColumn(Modifier.stretch(inviteList).weight(1f), state = inviteList) {
            listItems(list.orEmpty(), key = { it.userId }) { friend ->
                val state = states[friend.userId]
                Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Avatar(friend.avatar, friend.name, 40.dp)
                    Text(friend.name, Modifier.weight(1f).padding(start = 12.dp), maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
                    Button(
                        {
                            states = states + (friend.userId to "working")
                            scope.launch {
                                states = states + (friend.userId to try { calls.invite(snapshot.roomId, friend.userId); "done" } catch (e: Exception) { "failed" })
                            }
                        },
                        Modifier.testTag("call-invite-${friend.name}"),
                        enabled = state != "working" && state != "done",
                    ) {
                        Text(
                            when (state) {
                                "done" -> if (direct) t("Invited") else t("Sent")
                                "failed" -> t("Try again")
                                else -> if (direct) t("Invite") else t("Send invite")
                            },
                        )
                    }
                }
            }
        }
        TextButton(close, Modifier.testTag("call-invite-close")) { Text(t("Close")) }
    }
}

/** The most a shared screen zooms in. */
private const val MAX_ZOOM = 5f

/**
 * One card filling the call's room (#435): a person's avatar, a camera, or a shared screen, which pinches to zoom (and pans while zoomed);
 * a double tap zooms to 2x and back. `focus-zoom` says the zoom ("1.0", "2.0"...). The close button returns to the cards; Back and a swipe down leave the call screen, keeping the focus (#949).
 * When focused without camera, renders as an extra large card with rounded corners and margins; single tap or swipe down returns to grid.
 */
@Composable
private fun ColumnScope.FocusedCard(calls: CallModel, snapshot: CallSnapshot, card: CallCard, leave: () -> Unit, close: () -> Unit) {
    // (Back is not handled here: with a stream focused it leaves the call screen like anywhere else, and the floating window shows that stream, #949.)
    val own = calls.ownProfile?.invoke()
    val isMe = snapshot.people.firstOrNull { it.userId == card.userId }?.me == true
    val avatar = card.avatar ?: if (isMe) own?.avatar else null
    val name = if (card.name == card.userId.trimStart('@').substringBefore(':') && isMe) own?.name ?: card.name else card.name
    val cardColour = personCardColour(avatar, name)
    var zoom by remember { mutableFloatStateOf(1f) }
    var pan by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
    val zoomable = card.kind == CardKind.SCREEN
    val hasVideo = card.kind == CardKind.CAMERA || card.kind == CardKind.SCREEN
    SurfaceBox(
        Modifier
            .weight(1f)
            .fillMaxWidth()
            .then(
                if (!hasVideo) Modifier.padding(16.dp).clip(RoundedCornerShape(Radius.lg))
                else Modifier.clip(RectangleShape),
            )
            .testTag("focus-view")
            .then(
                if (hasVideo && zoomable) {
                    Modifier
                        .pointerInput(Unit) {
                            detectTransformGestures { _, drag, scale, _ ->
                                zoom = (zoom * scale).coerceIn(1f, MAX_ZOOM)
                                pan = if (zoom == 1f) androidx.compose.ui.geometry.Offset.Zero else pan + drag
                            }
                        }
                        .pointerInput(Unit) {
                            detectTapGestures(onDoubleTap = {
                                zoom = if (zoom > 1f) 1f else 2f
                                pan = androidx.compose.ui.geometry.Offset.Zero
                            })
                        }
                } else if (!hasVideo) {
                    Modifier
                        .pointerInput(Unit) {
                            detectTapGestures(onTap = { close() })
                        }
                        .pointerInput(Unit) {
                            var totalDragY = 0f
                            detectVerticalDragGestures(
                                onDragStart = { totalDragY = 0f },
                                onDragEnd = {
                                    if (totalDragY > 80f) leave()
                                    totalDragY = 0f
                                },
                                onDragCancel = { totalDragY = 0f },
                            ) { change, amount ->
                                if (amount > 0f || totalDragY > 0f) {
                                    change.consume()
                                    totalDragY += amount
                                    if (totalDragY > 160f) leave()
                                }
                            }
                        }
                } else {
                    // Camera cards: allow tap and swipe down to unfocus, just like person cards
                    Modifier
                        .pointerInput(Unit) {
                            detectTapGestures(onTap = { close() })
                        }
                        .pointerInput(Unit) {
                            var totalDragY = 0f
                            detectVerticalDragGestures(
                                onDragStart = { totalDragY = 0f },
                                onDragEnd = {
                                    if (totalDragY > 80f) leave()
                                    totalDragY = 0f
                                },
                                onDragCancel = { totalDragY = 0f },
                            ) { change, amount ->
                                if (amount > 0f || totalDragY > 0f) {
                                    change.consume()
                                    totalDragY += amount
                                    if (totalDragY > 160f) leave()
                                }
                            }
                        }
                },
            ),
        color = cardColour,
        contentAlignment = Alignment.Center,
    ) {
        when (card.kind) {
            CardKind.SCREEN, CardKind.CAMERA -> VideoPicture(calls, card, Modifier.graphicsLayer { scaleX = zoom; scaleY = zoom; translationX = pan.x; translationY = pan.y })
            else -> Avatar(avatar, name, 160.dp)
        }
        IconAction(dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_down, t("Back to the call"), "focus-close", close, Modifier.align(Alignment.TopStart), tint = Identity.MediaLight)
        Row(Modifier.align(Alignment.BottomStart).padding(12.dp), horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                if (card.kind == CardKind.SCREEN) t("%{name}'s screen", "name" to dev.morpheus.app.Streamer.name(card.name)) else dev.morpheus.app.Streamer.name(name),
                Modifier.testTag("focus-name"), color = Identity.MediaLight, style = MaterialTheme.typography.bodyMedium,
            )
            if (card.kind == CardKind.SCREEN) StreamMutedMark(card, "focus-stream-muted")
        }
        if (zoomable) Box(Modifier.size(1.dp).semantics { stateDescription = "%.1f".format(java.util.Locale.ROOT, zoom) }.testTag("focus-zoom"))
    }
}

/** Bottom sheet for card options on long press or volume click (#671). */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun CardMenuSheet(
    calls: CallModel,
    snapshot: CallSnapshot,
    card: CallCard,
    onFocus: () -> Unit,
    onClose: () -> Unit,
) {
    val screen = card.kind == CardKind.SCREEN || card.kind == CardKind.UNWATCHED_SCREEN
    val person = snapshot.people.firstOrNull { it.userId == card.userId }
    val isMe = person?.me == true
    val kept = remember(card.userId) { calls.personVolume(card.userId) }
    var volume by remember(card.userId, screen) { mutableFloatStateOf(if (screen) kept.stream else kept.volume) }
    var muted by remember(card.userId, screen) { mutableStateOf(if (screen) kept.streamMuted else kept.muted) }
    val hidden by calls.hiddenVideo.collectAsState()
    val watching = snapshot.cards.any { it.userId == card.userId && it.kind == CardKind.SCREEN }
    val kind = if (screen) CardKind.SCREEN else if (person?.camera == true || card.userId in hidden || snapshot.cards.any { it.userId == card.userId && it.kind == CardKind.CAMERA }) CardKind.CAMERA else CardKind.PERSON
    val rows = callCardMenu(card.userId, kind, isMe, volume, muted, card.userId in hidden, watching)

    ModalBottomSheet(
        onDismissRequest = onClose,
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 8.dp)
                .testTag("person-volume-panel"),
        ) {
            Text(
                if (screen) t("%{name}'s screen", "name" to card.name) else card.name,
                fontWeight = FontWeight.Bold,
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.padding(bottom = 8.dp),
            )

            TextButton(
                onClick = { onFocus(); onClose() },
                modifier = Modifier.fillMaxWidth().testTag("card-focus"),
            ) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_open_in_full, size = 20.dp, tint = MaterialTheme.colorScheme.primary)
                    Text(t("Focus"), Modifier.padding(start = 12.dp), style = MaterialTheme.typography.bodyLarge)
                }
            }

            for (row in rows) {
                when (row.action) {
                    "volume" -> VolumeRow(row.label, "person-volume", kept.volume) {
                        volume = it
                        calls.setPersonVolume(card.userId, volume, muted)
                    }
                    "stream-volume" -> VolumeRow(row.label, "stream-volume", kept.stream) {
                        volume = it
                        calls.setStreamVolume(card.userId, volume, muted)
                    }
                    "mute" -> Button(
                        {
                            muted = !muted
                            calls.setPersonVolume(card.userId, volume, muted)
                        },
                        Modifier.fillMaxWidth().testTag("person-volume-mute"),
                    ) { Text(row.label) }
                    "mute-stream" -> Button(
                        {
                            muted = !muted
                            calls.setStreamVolume(card.userId, volume, muted)
                        },
                        Modifier.fillMaxWidth().testTag("stream-volume-mute"),
                    ) { Text(row.label) }
                    "hide-video" -> TextButton(
                        { calls.toggleHideVideo(card.userId) },
                        Modifier.fillMaxWidth().testTag("card-hide-video").semantics { if (row.checked) stateDescription = "On" },
                    ) {
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Text(row.label, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
                            if (row.checked) GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check, tint = MaterialTheme.colorScheme.primary)
                        }
                    }
                    "stop-watching" -> TextButton(
                        {
                            calls.watch(card.key, false)
                            onClose()
                        },
                        Modifier.fillMaxWidth().testTag("card-stop-watching"),
                    ) {
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Text(row.label, style = MaterialTheme.typography.bodyLarge)
                        }
                    }
                }
            }

            TextButton(onClose, Modifier.align(Alignment.End).testTag("person-volume-close")) {
                Text(t("Close"), style = MaterialTheme.typography.labelLarge)
            }
        }
    }
}

/** The call in the small picture-in-picture window (#433): its main picture alone (a shared screen, else a camera, else the first person), no controls. */
@Composable
fun PipCall(calls: CallModel, snapshot: CallSnapshot, modifier: Modifier = Modifier) {
    val hidden by calls.hiddenVideo.collectAsState()
    val focusedKey by calls.focusedKey.collectAsState()
    val video = watchedVideo(snapshot, hidden, focusedKey)
    val card = video ?: speakerCard(snapshot)
    SurfaceBox(modifier.fillMaxSize().testTag("pip-view"), color = Identity.MediaBackdrop, contentAlignment = Alignment.Center) {
        if (card != null) when (card.kind) {
            CardKind.SCREEN, CardKind.CAMERA -> if (video != null) VideoPicture(calls, card) else Avatar(card.avatar, card.name, 64.dp)
            else -> Avatar(card.avatar, card.name, 64.dp)
        }
    }
}

/**
 * The colour of a person's card (#475, #663): the desktop's rule, through the core (`call_card_colour`: the picture's dominant colour, made into a
 * card white text reads on), so a card looks the same on both. Fallback when there is no picture or while loading: the darkened colour of their name.
 */
@Composable
internal fun personCardColour(avatar: uniffi.morpheus_ffi.MediaHandle?, name: String): Color {
    var colour by remember(avatar?.key()) { mutableStateOf<Color?>(null) }
    LaunchedEffect(avatar?.key()) {
        colour = avatar?.let { media ->
            withContext(Dispatchers.Default) {
                val picture = Images.load(media, 72, 72) ?: return@withContext null
                val pixels = IntArray(picture.width * picture.height)
                picture.readPixels(pixels)
                val rgba = ByteArray(pixels.size * 4)
                pixels.forEachIndexed { i, argb ->
                    rgba[i * 4] = (argb shr 16).toByte()
                    rgba[i * 4 + 1] = (argb shr 8).toByte()
                    rgba[i * 4 + 2] = argb.toByte()
                    rgba[i * 4 + 3] = (argb ushr 24).toByte()
                }
                uniffi.morpheus_ffi.callCardColour(rgba)?.let { opaqueColour(it) }
            }
        }
    }
    val scheme = MaterialTheme.colorScheme
    val raised = scheme.surfaceContainerHigh
    val fallback = remember(name, scheme) {
        val c = colourOf(name, scheme)
        val r = (c.red * 255f).toInt().toByte()
        val g = (c.green * 255f).toInt().toByte()
        val b = (c.blue * 255f).toInt().toByte()
        val darkened = uniffi.morpheus_ffi.callCardColour(byteArrayOf(r, g, b, 255.toByte()))
        if (darkened != null) opaqueColour(darkened) else raised
    }
    return colour ?: fallback
}




/** Three bars lit by how good the call's connection is (green good, yellow fair, red poor; #440); a tap shows the round-trip delay. */
@Composable
private fun SignalBars(signal: uniffi.morpheus_ffi.ConnectionSignal, label: String, tag: String, onClick: () -> Unit) {
    val lit = when (signal.quality) {
        "good" -> Identity.Green
        "fair" -> Identity.Warn
        "poor" -> MaterialTheme.colorScheme.error
        else -> MaterialTheme.colorScheme.onSurfaceVariant
    }
    IconButton(
        onClick = onClick,
        modifier = Modifier.size(Size.target).semantics { contentDescription = label; stateDescription = signal.quality }.testTag(tag),
    ) {
        Row(Modifier.height(16.dp), horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.Bottom) {
            for (i in 0 until 3) {
                Surface(Modifier.width(4.dp).height((8 + 4 * i).dp).clip(RoundedCornerShape(Radius.hairline)), color = if (i < signal.bars.toInt()) lit else MaterialTheme.colorScheme.outlineVariant) {}
            }
        }
    }
}
