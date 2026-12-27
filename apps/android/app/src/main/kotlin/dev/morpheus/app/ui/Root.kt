package dev.morpheus.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Surface
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.LocalContentColor
import androidx.compose.ui.layout.layout
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.platform.testTag
import dev.morpheus.app.AppModel
import dev.morpheus.app.Screen
import dev.morpheus.app.ShareInbox

/** The screen the app is on. */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
fun Root(model: AppModel) {
    // The app's zoom (#542): every size and the text scale with it, as the desktop's Ctrl +/-.
    val zoom by model.uiZoom.collectAsState()
    val base = androidx.compose.ui.platform.LocalDensity.current
    CompositionLocalProvider(androidx.compose.ui.platform.LocalDensity provides androidx.compose.ui.unit.Density(base.density * zoom.factor, base.fontScale)) { RootContent(model) }
}

@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class, androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun RootContent(model: AppModel) {
    dev.morpheus.app.AppState.mark("root: composing")
    val screen by model.screen.collectAsState()
    androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.mark("root composed: ${screen.name()}") }
    // A chat that is being swiped away takes the keyboard's room with it, at once: the app is laid out as if the keyboard were
    // already gone, so the list coming in has its full height before it shows and the chat (which keeps that room, below)
    // never re-lays-out mid-swipe (#835). Otherwise the keyboard's inset is the window's as always.
    // The system bars' room is not taken here (#863): every screen draws its own background up to the edges and keeps its content
    // below the status bar and above the navigation bar itself, so the bars are transparent and show that background, never a band
    // of another colour. The keyboard still lifts the whole app (unless a chat is being swiped away, #835).
    val sides = WindowInsetsSides.Horizontal
    val insets = if (model.slide.leaving) {
        WindowInsets.systemBars.union(WindowInsets.displayCutout).only(sides)
    } else {
        WindowInsets.safeDrawing.only(sides).union(WindowInsets.ime)
    }
    val adding by model.addingAccount.collectAsState()
    // What is under the bars where no screen paints (and behind the screens' own backgrounds): the sign-in and loading screens'
    // own colour, or the signed-in screens' surface.
    val under = if (screen is Screen.SignedOut || screen is Screen.Loading || adding) MaterialTheme.colorScheme.background else MaterialTheme.colorScheme.surface
    Surface(
        Modifier
            .fillMaxSize()
            .windowInsetsPadding(insets)
            // Test tags are resource ids to uiautomator as well.
            .semantics { testTagsAsResourceId = true },
        color = under,
    ) {
        // The screen's Scaffold: it hosts the toasts (Snackbar) above everything.
        androidx.compose.material3.Scaffold(
            containerColor = androidx.compose.ui.graphics.Color.Transparent,
            contentWindowInsets = androidx.compose.foundation.layout.WindowInsets(0),
            snackbarHost = { ToastHost(Modifier.navigationBarsPadding()) },
        ) { _ -> Box(Modifier.fillMaxSize().tapHaptics()) {
        CompositionLocalProvider(LocalContentColor provides MaterialTheme.colorScheme.onBackground, LocalOpenProfile provides { id, name, media, room -> model.openProfile(id, name, media, room) }, LocalOpenMemberMenu provides { id, name, room -> model.openSheet(name, onOutcome = { o -> if (o is uniffi.morpheus_ffi.MenuOutcome.OpenRoom) model.openRoomWhenKnown(o.roomId) }) { model.morpheus.memberMenuRows(room, id) } }) {
        val rings by model.ringModel.rings.collectAsState()
            val sharing by ShareInbox.pending.collectAsState()
            val shareTarget by ShareInbox.target.collectAsState()
            if (sharing != null && shareTarget == null && screen is Screen.SignedIn) ShareScreen(model, sharing!!)
            // A share waits for the session (restoring) and for signing in; it is not lost.
            else if (sharing != null && shareTarget == null && screen !is Screen.SignedOut) CircularProgressIndicator(Modifier.align(Alignment.Center).testTag("share-waiting"))
            else when (val current = screen) {
                Screen.Loading -> {
                    androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.loadingSeen = true }
                    CircularProgressIndicator(Modifier.align(Alignment.Center).testTag("loading"))
                }
                Screen.SignedOut -> SignInScreen(model)
                // One branch for both: the last state is drawn from the cache while the session is restored behind it,
                // and the screens (a room's composer with what is typed in it) stay as they are when the session is back.
                is Screen.Restoring, is Screen.SignedIn -> {
                    val restoring = current is Screen.Restoring
                    val account = (current as? Screen.Restoring)?.account ?: (current as Screen.SignedIn).account
                    val signedIn = Screen.SignedIn(account)
                    val room by model.openRoom.collectAsState()
                    val open = room
                    val warm by model.warmRoom.collectAsState()
                    // A press that was not a tap lets the warm chat go after a moment.
                    androidx.compose.runtime.LaunchedEffect(warm) { if (warm != null) { kotlinx.coroutines.delay(1500); if (model.openRoom.value == null) model.cool() } }
                    val securityOpen by model.securityOpen.collectAsState()
                    val security by model.security.collectAsState()
                    val shown = security
                    val newOpen by model.newOpen.collectAsState()
                    val inboxOpen by model.inboxOpen.collectAsState()
                    val switcherOpen by model.switcherOpen.collectAsState()
                    val settingsOpen by model.settingsOpen.collectAsState()
                    val bridgesOpen by model.bridgesOpen.collectAsState()
                    val reorderOpen by model.reorderOpen.collectAsState()
                    val call by model.calls.snapshot.collectAsState()
                    val callOpen by model.calls.open.collectAsState()
                    val releasing by model.calls.releasing.collectAsState()
                    val going = call
                    var bannerH by androidx.compose.runtime.remember { androidx.compose.runtime.mutableIntStateOf(0) }
                    val inPip by model.calls.pip.collectAsState()
                    if (going != null && inPip) PipCall(model.calls, going)
                    else Box(Modifier.fillMaxSize()) {
                    // The call screen is drawn over the lists, which stay composed under it: minimising or hanging up shows them at once, not after composing them again.
                    // While it covers them they take no focus, no touch and no accessibility: the keyboard goes down when it opens (#572).
                    // A swipe-down sheet sliding away no longer blocks the screen under it: once a dismiss is committed they work at once (#683).
                    val covered = going != null && callOpen
                    // The call screen stays composed while it slides away after a swipe down (#683); it no longer blocks what it uncovers.
                    val callShown = going != null && (callOpen || releasing)
                    val focus = androidx.compose.ui.platform.LocalFocusManager.current
                    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
                    androidx.compose.runtime.LaunchedEffect(covered) { if (covered) { focus.clearFocus(true); keyboard?.hide() } }
                    // #852: a chat that closes hands the focus it had to the first focusable left — the topmost row of the list,
                    // half cut — and Compose scrolls that row into view as the list appears, so the list moved. While the lists
                    // are quiet (the close is handing it out) nothing in them is scrolled into view; a later Tab still reveals it.
                    val pivotBringIntoView = androidx.compose.foundation.gestures.LocalBringIntoViewSpec.current
                    val listsBringIntoView = androidx.compose.runtime.remember(pivotBringIntoView) {
                        object : androidx.compose.foundation.gestures.BringIntoViewSpec {
                            override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float =
                                if (model.slide.listsQuiet) 0f else pivotBringIntoView.calculateScrollDistance(offset, size, containerSize)
                        }
                    }
                    androidx.compose.foundation.layout.Column(
                        Modifier.fillMaxSize().then(if (covered) Modifier.focusProperties { canFocus = false }.clearAndSetSemantics { } else Modifier),
                    ) {
                        if (!restoring) Box(Modifier.onSizeChanged { bannerH = it.height }) { OfflineBanner(model) }
                        // #863: the offline banner takes the status bar's room while it is up, so everything below it (the lists, the
                        // chat, a pushed screen) must not take that room again. Otherwise each screen applies it itself.
                        Box(
                            Modifier.weight(1f).consumeWindowInsets(
                                if (bannerH > 0) WindowInsets.statusBars else WindowInsets(0),
                            ),
                        ) {
                            // The room covers the lists and the lists under it stay exactly where they are (they are only drawn while the room is
                            // moving or not open; #394). It comes from its own edge (a DM from the left, a channel from the right: the way the finger
                            // moves that opens it) and goes back out to it; a finger drag sets its place while it is down (#464).
                            var lastRoom by remember { mutableStateOf(open) }
                            if (open != null) lastRoom = open
                            else if (warm != null && model.slide.f.value < 0.001f) lastRoom = warm
                            val slide = model.slide
                            androidx.compose.runtime.LaunchedEffect(open != null, slide.dragging) {
                                if (!slide.dragging) {
                                    // The chat's first composition and layout is a long frame; the slide starts after it, or the frame's time is spent
                                    // from the slide's 300 ms and the pane seems to jump (the curve is fast at its start).
                                    if (open != null && slide.f.value < 0.001f && warm?.id != open.id) { androidx.compose.runtime.withFrameNanos { }; androidx.compose.runtime.withFrameNanos { } }
                                    slide.f.animateTo(if (open != null) 1f else 0f, Motion.slide())
                                    // The chat is gone: the keyboard's room it kept is the window's again (the list may fall back to
                                    // its own keyboard padding from here), and a swipe that springs back never got this far (#835).
                                    if (model.openRoom.value == null && slide.f.value < 0.001f) { slide.leaving = false; slide.leavingInset = 0; slide.leavingBase = 0 }
                                    // The focus a closed chat left has been given out (or let go) by now: the lists may take it again (#852).
                                    if (slide.listsQuiet) { androidx.compose.runtime.withFrameNanos { }; androidx.compose.runtime.withFrameNanos { }; slide.listsQuiet = false }
                                }
                            }
                            val at = slide.f.value
                            val listsDrawn = open == null || at < 0.999f
                            // A pushed screen (Settings and its pages, the inbox, new, reorder, security) is drawn over the lists; while it is,
                            // it owns Back — a room left open under it (the session restored one, say) must not take the press (#843).
                            val pushed = settingsOpen || reorderOpen || newOpen || inboxOpen || (securityOpen && shown != null)
                            // #1029: the lists under a pushed page do not drop out of the tree in one frame: they stay while the page comes in, then fade under it (it covers them) and only then leave
                            // the tree; a page being swiped or sliding away brings them back first (a short fade), so what is revealed is already drawn.
                            val coverAlpha = remember { androidx.compose.animation.core.Animatable(1f) }
                            val pageMoving = CoverGate.moving.intValue > 0
                            androidx.compose.runtime.LaunchedEffect(pushed, pageMoving) {
                                if (pushed && !pageMoving) { kotlinx.coroutines.delay(360); coverAlpha.animateTo(0f, androidx.compose.animation.core.tween(Motion.Short3)) }
                                else coverAlpha.animateTo(1f, androidx.compose.animation.core.tween(Motion.Short2))
                            }
                            val listsLeft = pushed && coverAlpha.value <= 0.01f
                            if (listsDrawn) {
                                // #863: the lists' own surface is the whole signed-in screen's backdrop, up to and under the transparent
                                // status bar: a bar's row over the lists is the lists' colour, never the darker rail colour.
                                Surface(Modifier.fillMaxSize().onGloballyPositioned { dev.morpheus.app.AppState.slide(0, it.positionInWindow().x) }, color = MaterialTheme.colorScheme.surface) {
                                    // The pushed screens stay over the signed-in screen, which stays composed under them (#657): swiping back or Back
                                    // reveals it already sitting still, without re-animating You or resetting list scroll.
                                    Box(
                                        Modifier.fillMaxSize().then(
                                            if (pushed) Modifier
                                                .focusProperties { canFocus = false }
                                                // A pushed screen owns the keyboard too (#843): a hardware Enter or Space meant for it
                                                // must not press a row of the lists left focused under it. The Settings search's own
                                                // Enter left the sign-out row (or the account row) focused as the field closed, and the
                                                // key opened that row's dialog over Settings, so Back met the dialog and the page stayed.
                                                .onPreviewKeyEvent { event -> event.key.pressesARow }
                                            else Modifier,
                                        ).graphicsLayer { alpha = coverAlpha.value }.then(if (listsLeft) Modifier.clearAndSetSemantics { } else Modifier),
                                    ) {
                                        androidx.compose.runtime.CompositionLocalProvider(androidx.compose.foundation.gestures.LocalBringIntoViewSpec provides listsBringIntoView) {
                                            SignedInScreen(model, signedIn, restoring = restoring) { model.open(it) }
                                        }
                                    }
                                    // A pushed screen goes back with a swipe either way (#507).
                                    if (settingsOpen) {
                                        Box(Modifier.fillMaxSize().then(if (bridgesOpen) Modifier.focusProperties { canFocus = false }.clearAndSetSemantics { } else Modifier)) {
                                            SettingsScreen(model)
                                        }
                                        if (bridgesOpen) SwipeBack(Modifier.fillMaxSize()) { BridgesScreen(model) }
                                    }
                                    else if (reorderOpen) SwipeBack(Modifier.fillMaxSize()) { PushedIn { ReorderScreen(model) } }
                                    else if (newOpen) SwipeBack(Modifier.fillMaxSize()) { PushedIn { NewScreen(model) } }
                                    else if (inboxOpen) SwipeBack(Modifier.fillMaxSize()) { PushedIn { InboxScreen(model) } }
                                    else if (securityOpen && shown != null) SwipeBack(Modifier.fillMaxSize()) { PushedIn { SecurityScreen(model, shown) } }
                                }
                            }
                            val shownRoom = lastRoom
                            // A chat the lock-after timer just closed is not drawn at all, even while its slide leaves: nothing of it
                            // shows behind the blank lock screen (#935).
                            val shownLocked = shownRoom != null && model.morpheus.lockState(shownRoom.id).locked
                            if (shownRoom != null && !shownLocked && (open != null || at > 0.001f || warm != null)) {
                                val sign = if (slide.leaveSign != 0) slide.leaveSign else if (uniffi.morpheus_ffi.chatEdgeIsLeft(shownRoom.isDm)) -1 else 1
                                // The chat keeps the keyboard's whole room while it is swiped away: the app above is laid out as if
                                // the keyboard were already gone, so the chat is given exactly the room it had with the keyboard up
                                // (bar and all: the keyboard covered the bar), and neither it nor the list behind re-lays-out as
                                // the keyboard slides away (#835, #908).
                                val leaving = slide.leaving || (open == null && at > 0.001f)
                                val keep = if (leaving && slide.keepingKeyboard) slide.leavingInset else 0
                                val keepDp = with(androidx.compose.ui.platform.LocalDensity.current) { keep.toDp() }
                                // #908: what rests inside the room (its composer and the timeline above them) is placed from
                                // measurements taken in its first layout. A chat brushed in (a peek) is composed on the very frame
                                // its pane reaches the finger, and drawn right then its messages rest where the unmeasured inset
                                // leaves them and jump up a frame later. Until the room has measured itself the page is its
                                // surface alone: no content, and it is not the chat pane yet.
                                val measured = slide.measured == shownRoom.id
                                Surface(
                                    Modifier.fillMaxSize()
                                        .layout { m, c -> val p = m.measure(c); layout(p.width, p.height) { p.place((sign * (1f - at) * p.width).toInt(), 0) } }
                                        .then(if (measured) Modifier.testTag("chat-page") else Modifier)
                                        .onGloballyPositioned { dev.morpheus.app.AppState.slide(1, it.positionInWindow().x) },
                                    color = MaterialTheme.colorScheme.background,
                                ) {
                                    // The page is let go: the room it held is measured no more, and the next one starts over (#908).
                                    androidx.compose.runtime.DisposableEffect(shownRoom.id) { onDispose { if (slide.measured == shownRoom.id) slide.measured = null } }
                                    Box(Modifier.fillMaxSize().then(if (keep > 0) Modifier.padding(bottom = keepDp) else Modifier).then(if (measured) Modifier else Modifier.graphicsLayer { alpha = 0f })) { androidx.compose.runtime.key(shownRoom.id) { RoomScreen(model, shownRoom, covered = pushed && listsDrawn) } }
                                }
                            }
                            RoomPageHost(model)
                            if (switcherOpen) SwipeBack(Modifier.fillMaxSize()) { PushedIn { QuickFind(model) } }
                        }
                    }
                    if (callShown && going != null) Box(Modifier.fillMaxSize()) {
                        SwipeBack(Modifier.fillMaxSize(), leftGoes = true) {
                            CallScreen(model.calls, going) { model.openRoomWhenKnown(going.roomId); model.calls.show(false) }
                        }
                    }
                    // The ONE floating window (#632): drawn over the call screen, so it is there from the moment the call is let go (the slide of the call screen
                    // under it cannot hide it, and it is not made again when the slide ends: its video does not restart), and over the lists once the call is closed.
                    // Laid out as the lists' area is (below the offline bar), so it rests where it always did.
                    if (going != null && !callOpen && !switcherOpen && going.phase.let { it == uniffi.morpheus_ffi.CallPhase.JOINING || it == uniffi.morpheus_ffi.CallPhase.CONNECTED }) {
                        Column(Modifier.fillMaxSize()) {
                            androidx.compose.foundation.layout.Spacer(Modifier.height(with(androidx.compose.ui.platform.LocalDensity.current) { bannerH.toDp() }))
                            Box(Modifier.weight(1f)) { FloatingCall(model.calls, going, onTop = true) }
                        }
                    }
                    }
                }
            }
            // Adding an account: the sign-in screen over the signed-in one; back goes back.
            if (adding && screen is Screen.SignedIn) {
                androidx.activity.compose.BackHandler { model.cancelAddAccount() }
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) { SignInScreen(model) }
            }
            if (screen is Screen.SignedIn) ActionSheetHost(model)
            if (screen is Screen.SignedIn) SignOutDialog(model)
            if (screen is Screen.SignedIn) { AccountChooserHost(model); AccountLooksKeeper(model) }
            if (screen is Screen.SignedIn) {
                val profile by model.profile.collectAsState()
                profile?.let { ProfileSheet(model, it) { model.closeProfile() } }
            }
            rings.lastOrNull()?.takeIf { screen is Screen.SignedIn }?.let { ring ->
                Box(Modifier.align(Alignment.TopCenter).statusBarsPadding()) { RingCard(ring, { model.answerRing(ring) }, { model.declineRing(ring) }) }
            }
            // The first-run setup (#934), over everything once signed in (Settings too, when reopened from Help).
            val onboarding by model.onboarding.collectAsState()
            if (screen is Screen.SignedIn && onboarding != null) OnboardingScreen(model)
        }
        } }
    }
}

/** Whether the key presses the focused row: the keys a clickable row takes as a click (Compose's clickable keys). */
private val Key.pressesARow: Boolean
    get() = this == Key.Enter || this == Key.NumPadEnter || this == Key.DirectionCenter || this == Key.Spacebar

/** A pushed page (reorder, new, inbox, security) comes in: it fades and slides a little from the side over 220 ms instead of being there at once (#1029). Only drawn, never laid out: nothing under it moves. */
@androidx.compose.runtime.Composable
internal fun PushedIn(content: @androidx.compose.runtime.Composable () -> Unit) {
    val at = androidx.compose.runtime.remember { androidx.compose.animation.core.Animatable(0f) }
    androidx.compose.runtime.LaunchedEffect(Unit) { at.animateTo(1f, androidx.compose.animation.core.tween(220, easing = androidx.compose.animation.core.FastOutSlowInEasing)) }
    androidx.compose.foundation.layout.Box(
        androidx.compose.ui.Modifier.fillMaxSize().graphicsLayer { alpha = at.value; translationX = (1f - at.value) * 32.dp.toPx() },
    ) { content() }
}
