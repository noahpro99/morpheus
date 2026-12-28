package dev.morpheus.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import kotlinx.coroutines.launch
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.zIndex
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.traversalIndex
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import dev.morpheus.app.LockMarks
import dev.morpheus.app.openLink
import dev.morpheus.app.CallModel
import dev.morpheus.app.openUpdate
import dev.morpheus.app.installedUpdateManager
import dev.morpheus.app.People
import dev.morpheus.app.Screen
import dev.morpheus.app.Tab
import dev.morpheus.app.syncStates
import uniffi.morpheus_ffi.InviteItem
import uniffi.morpheus_ffi.RoomItem
import uniffi.morpheus_ffi.ScopeItem
import uniffi.morpheus_ffi.ScopeKind

/**
 * Signed in: the place the bottom bar names. Servers is the rail with the open server's channels
 * beside it, Direct messages the list of people, Profile the account.
 */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
fun SignedInScreen(model: AppModel, state: Screen.SignedIn, restoring: Boolean = false, onOpenRoom: (RoomItem) -> Unit) {
    val saved by model.tab.collectAsState()
    // While the session is restored there is nothing live for You to show: the bar opens on Servers then.
    val tab = if (restoring && saved == Tab.Profile) Tab.Servers else saved
    // Back from Direct messages or Profile goes to Servers, the home; only from there does it leave the app.
    androidx.activity.compose.BackHandler(enabled = tab != Tab.Servers) { model.selectTab(if (tab == Tab.Profile) Tab.Dms else Tab.Servers) }
    // Whether the lists are composed (under the call screen too, #572): the debug bridge reports it, as the semantics tree hides them there.
    androidx.compose.runtime.DisposableEffect(Unit) {
        dev.morpheus.app.AppState.behindComposed = true
        onDispose { dev.morpheus.app.AppState.behindComposed = false }
    }
    Box(Modifier.fillMaxSize().testTag("signed-in")) {
        // #863: the bottom-most thing (the verify banner, or the lists) takes the navigation bar's room, so its own background
        // runs under the bar while its content stays above it.
        val verifyBanner = verifyBannerShown(model)
        // After an update: the new version's patch notes, once (#578). The offer of a newer version comes under it (#670).
        val whatsNew by model.whatsNew.collectAsState()
        val offer by model.update.collectAsState()
        var updateDismissed by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }
        // The push setup sheet is a modal over the lists too (#685, #897): the idle peek (#898) waits while it is up.
        var pushSheetOpen by remember { mutableStateOf(false) }
        val covered = pushSheetOpen || whatsNew != null || (offer != null && !updateDismissed && whatsNew == null)
        // The status bar's room is taken here, once, for every banner and list below it. The page's surface shows in it, over the rail too (#884):
        // the rail starts below the bar with its own rounded top.
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.surface) {
        Column(Modifier.fillMaxSize().statusBarsPadding()) {
            // Background notifications need a push app; warn once it is missing (#685). It sits at the bottom (#897), above the list bar.
            androidx.compose.runtime.LaunchedEffect(Unit) { model.refreshPushSetup() }
            ListsPane(
                model, tab, state, onOpenRoom, Modifier.weight(1f).fillMaxWidth(),
                navInset = !verifyBanner,
                quiet = !covered,
                bottomBanner = { PushSetupBanner(model, pushSheetOpen) { pushSheetOpen = it } },
            )
            SecurityBanner(model)
        }
        }
        // What is over the lists: the patch notes, then the offer of a newer version.
        whatsNew?.let { notes ->
            WhatsNewSheet(notes, onDismiss = { model.whatsNewSeen() })
        }
        if (offer != null && !updateDismissed && whatsNew == null) {
            val context = androidx.compose.ui.platform.LocalContext.current
            val manager = remember { context.installedUpdateManager() }
            val currentOffer = offer!!
            ConfirmDialog(
                title = currentOffer.headline.ifEmpty { t("Update available") },
                text = currentOffer.detail.ifEmpty { t("Morpheus %{version} is available.", "version" to currentOffer.version) },
                confirm = if (manager != null) t("Open %{app}", "app" to manager.appName) else t("Install ObtainX"),
                confirmTag = "update-confirm",
                onConfirm = {
                    context.openUpdate(currentOffer.link)
                    updateDismissed = true
                },
                dismiss = t("Later"),
                onDismiss = {
                    updateDismissed = true
                },
                content = {
                    androidx.compose.foundation.layout.Spacer(Modifier.height(Space.sm))
                    TextButton(
                        onClick = {
                            context.openLink(currentOffer.link)
                            updateDismissed = true
                        },
                        modifier = Modifier.testTag("update-release-page"),
                    ) {
                        Text(t("Or download APK directly"), style = MaterialTheme.typography.bodySmall)
                    }
                },
            )
        }
    }
}

/** The full-height swipeable bottom sheet for patch notes (#670). */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
fun WhatsNewSheet(notes: uniffi.morpheus_ffi.WhatsNew, onDismiss: () -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val bullets = if (notes.bullets.isNotEmpty()) notes.bullets else notes.text.lines().map { it.trim().removePrefix("- ").removePrefix("* ").trim() }.filter { it.isNotEmpty() }
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = false)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = Modifier.testTag("whats-new-sheet"),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = Space.lg)
                .padding(bottom = Space.lg),
        ) {
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    notes.title,
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.testTag("whats-new-title"),
                )
                IconAction(dev.morpheus.app.R.drawable.ic_ms_close, t("Close"), "whats-new-dismiss", onDismiss)
            }
            androidx.compose.foundation.layout.Spacer(Modifier.height(Space.md))
            val notesScroll = rememberScrollState()
            Column(
                Modifier
                    .stretch(notesScroll)
                    .weight(1f, fill = false)
                    .verticalScroll(notesScroll)
                    .testTag("whats-new-text"),
                verticalArrangement = Arrangement.spacedBy(Space.md),
            ) {
                bullets.forEach { bullet ->
                    Row(
                        Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(Space.sm),
                        verticalAlignment = Alignment.Top,
                    ) {
                        Text("•", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary)
                        val colonIdx = bullet.indexOf(':')
                        if (colonIdx in 1..25) {
                            val prefix = bullet.substring(0, colonIdx + 1)
                            val rest = bullet.substring(colonIdx + 1)
                            Text(
                                androidx.compose.ui.text.buildAnnotatedString {
                                    withStyle(androidx.compose.ui.text.SpanStyle(fontWeight = FontWeight.SemiBold, color = MaterialTheme.colorScheme.onSurface)) {
                                        append(prefix)
                                    }
                                    withStyle(androidx.compose.ui.text.SpanStyle(color = MaterialTheme.colorScheme.onSurfaceVariant)) {
                                        append(rest)
                                    }
                                },
                                style = MaterialTheme.typography.bodyMedium,
                            )
                        } else {
                            Text(
                                bullet,
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
            androidx.compose.foundation.layout.Spacer(Modifier.height(Space.lg))
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(Space.md),
            ) {
                androidx.compose.material3.OutlinedButton(
                    onClick = { context.openLink(notes.link); onDismiss() },
                    modifier = Modifier.weight(1f).testTag("whats-new-page"),
                ) {
                    Text(t("Release page"))
                }
                androidx.compose.material3.Button(
                    onClick = onDismiss,
                    modifier = Modifier.weight(1f).testTag("whats-new-close"),
                ) {
                    Text(t("Close"))
                }
            }
        }
    }
}

/**
 * The place the bar names. DMs and Servers are two pages side by side (DMs on the left, as the bar has them): a drag moves them with
 * the finger, a swipe past a tenth of the width (or a quick flick) commits (to the other list, or on to the last chat; which direction does what is in
 * view-model list_swipes), a shorter one springs back, and a tap on the bar slides them the same way (#459). While they are at rest only
 * the one shown is composed. The lists scroll vertically, so this takes only sideways drags. You is not one of the pages.
 *
 * `bottomBanner` sits above the shared list bar (the push-setup warning, #897); `quiet` is false while something is over the lists
 * (the idle peek toward the DMs waits then, #898).
 */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun ListsPane(
    model: AppModel, tab: Tab, state: Screen.SignedIn, onOpenRoom: (RoomItem) -> Unit, modifier: Modifier,
    navInset: Boolean = true, quiet: Boolean = true, bottomBanner: @Composable () -> Unit = {},
) {
    val slide = model.slide
    // 0 is the DMs, 1 is Servers, and between is a slide.
    val place = remember { androidx.compose.animation.core.Animatable(if (tab == Tab.Dms) 0f else 1f) }
    var settle by remember { mutableIntStateOf(0) }
    var dragging by remember { mutableStateOf(false) }
    var before by remember { mutableStateOf(tab) }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    // #898: sitting still on the channel list peeks the DMs, like TikTok peeking the next video: after ~6 s with no touch
    // the panes come part of the way toward the DMs and spring back, so the swipe is known without a toast. A touch starts
    // the wait over, a page/sheet/chat or the keyboard holds it off, it is off when animations are off, and after a few
    // swipes to the DMs (remembered) it stops.
    val context = androidx.compose.ui.platform.LocalContext.current
    val animationsOn = remember {
        android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) > 0f
    }
    val peekAllowed by dev.morpheus.app.AppState.idlePeek.collectAsState()
    val dmSwipes by model.dmSwipes.collectAsState()
    val covered by model.listsCovered.collectAsState()
    val imeUp = androidx.compose.foundation.layout.WindowInsets.isImeVisible
    // Every touch on the lists signals this (from the swipe handler's own gesture, so no second pointer handler sits on the
    // lists and a tap right after a swipe still lands, #633): it starts the wait over, without recomposing anything (#898).
    val touches = remember { kotlinx.coroutines.channels.Channel<Unit>(kotlinx.coroutines.channels.Channel.CONFLATED) }
    val canPeek = peekAllowed && animationsOn && !imeUp && !covered && quiet && tab == Tab.Servers && dmSwipes < dev.morpheus.app.IDLE_PEEK_SWIPES
    LaunchedEffect(canPeek) {
        if (!canPeek) return@LaunchedEffect
        try {
            while (true) {
                // The wait is the touch-free six seconds: a touch during it starts it over.
                if (kotlinx.coroutines.withTimeoutOrNull(6_000) { touches.receive() } != null) continue
                if (place.value != 1f || dragging || model.peeking.value) continue
                // A hair's width composes the DMs pane, so its first long frame passes before the peek moves (as a tab switch does).
                place.snapTo(1f - 0.001f)
                androidx.compose.runtime.withFrameNanos { }
                androidx.compose.runtime.withFrameNanos { }
                place.animateTo(0.78f, androidx.compose.animation.core.tween(420, easing = Motion.StandardDecelerate))
                kotlinx.coroutines.delay(160)
                place.animateTo(1f, androidx.compose.animation.core.spring(dampingRatio = 0.72f, stiffness = androidx.compose.animation.core.Spring.StiffnessMediumLow))
            }
        } finally {
            // What took the peek away (a touch, a page over the lists, the keyboard) leaves them at rest, never part-way (#898).
            if (!dragging && place.value != 1f) {
                kotlinx.coroutines.withContext(kotlinx.coroutines.NonCancellable) { place.snapTo(1f) }
            }
        }
    }
    LaunchedEffect(tab, settle) {
        if (tab == Tab.Profile) {
            place.snapTo(0f)
            before = tab
            return@LaunchedEffect
        }
        val goal = if (tab == Tab.Dms) 0f else 1f
        // Coming from You, or from under a chat that is moving off the screen, there is nothing to slide from.
        if (before == Tab.Profile || slide.f.value > 0f) place.snapTo(goal)
        else if (!dragging) {
            // The list coming in is composed only once the place leaves its end: a hair's width brings it in and its first, long frame passes before the
            // slide starts, or that frame is spent from the slide's 300 ms and the pane takes longer than the call screen's swipe (the chat slide does the same).
            if (place.value == 0f || place.value == 1f) {
                place.snapTo(place.value + (goal - place.value) * 0.001f)
                androidx.compose.runtime.withFrameNanos { }
                androidx.compose.runtime.withFrameNanos { }
            }
            val began = android.os.SystemClock.elapsedRealtime()
            place.animateTo(goal, Motion.release())
            dev.morpheus.app.AppState.lastPaneMs = android.os.SystemClock.elapsedRealtime() - began
        }
        before = tab
    }
    val haptic = androidx.compose.ui.platform.LocalView.current
    val scrollWatch = remember { VerticalScrollWatch() }
    BoxWithConstraints(modifier.clipToBounds().tracksSidewaysTouches().nestedScroll(scrollWatch)
        // (The idle peek's wait starts over on every touch: the drag handler below says so, in its own gesture, #898.)
        .pointerInput(model, tab) {
        if (tab == Tab.Profile) return@pointerInput
        val drag = SwipeDrag(haptic)
        var startPlace = 0f
        var peeking = false
        var peekStarted = false
        var slideJob: kotlinx.coroutines.Job? = null
        val list = if (tab == Tab.Dms) uniffi.morpheus_ffi.SwipeList.DMS else uniffi.morpheus_ffi.SwipeList.SERVERS
        fun endPeek() {
            if (!peeking && !model.peeking.value && slide.f.value == 0f && !slide.dragging) return
            peeking = false
            model.closeRoom()
            slideJob?.cancel()
            slideJob = null
            scope.launch { slide.f.snapTo(0f) }
            slide.dragging = false
        }
        detectSidewaysDrags(scrollWatch,
            onTouch = { touches.trySend(Unit) },
            onDragStart = {
                if (model.peeking.value || slide.f.value > 0f) endPeek()
                drag.start()
                startPlace = place.value
                dragging = true
                peeking = false
                peekStarted = false
            },
            onDragEnd = {
                dragging = false
                val commits = drag.commits(size.width.toFloat())
                if (peeking && commits) {
                    // The chat came in under the finger: past a tenth it stays and comes the rest of the way, else it goes back out.
                    peeking = false
                    model.commitPeek()
                    slide.dragging = false
                } else if (peeking || peekStarted) {
                    endPeek()
                } else if (commits) {
                    (model.swipeStep(list, fingerLeft = drag.total < 0f) as? uniffi.morpheus_ffi.SwipeStep.Show)?.let {
                        model.selectTab(if (it.list == uniffi.morpheus_ffi.SwipeList.DMS) Tab.Dms else Tab.Servers)
                    }
                    model.closeRoom()
                } else {
                    model.closeRoom()
                }
                slide.dragging = false
                settle++
            },
            onDragCancel = { dragging = false; endPeek(); model.closeRoom(); slide.dragging = false; drag.cancel(); settle++ },
        ) { change, amount ->
            // A drag that reverses only comes back to its start; it never goes over into the opposite swipe (#525).
            drag.move(change, amount)
            val total = drag.total
            // What the finger is bringing in, a chat (it opens at once and follows the finger) or the other list.
            val step = if (total == 0f) null else model.swipeStep(list, fingerLeft = total < 0f)
            if (step is uniffi.morpheus_ffi.SwipeStep.Open) {
                if (!peeking && model.peekChat(step.room)) { peeking = true; peekStarted = true; slide.dragging = true }
                if (peeking) {
                    slideJob?.cancel()
                    slideJob = scope.launch { slide.f.snapTo((kotlin.math.abs(drag.total) / size.width).coerceIn(0f, 1f)) }
                }
            } else endPeek()
            // The finger moves the lists (past the far edge of either there is nothing to show, so they stay).
            // (From where the drag began and the clamped distance, not step by step: at an edge with nothing to show, coming back must not start the other pane.)
            scope.launch { place.snapTo((startPlace - drag.total / size.width).coerceIn(0f, 1f)) }
        }
    }) {
        val width = constraints.maxWidth
        val at = if (tab == Tab.Profile) 0f else place.value
        // #863: the lists' own surface runs under the transparent status bar; the signed-in screen above them takes the bar's room.
        SurfaceColumn(
            Modifier.fillMaxSize(),
            color = MaterialTheme.colorScheme.surface,
            contentModifier = if (navInset) Modifier.navigationBarsPadding() else Modifier,
        ) {
            // Only what is above the search bar moves with the finger; the bar stays where it is (#565).
            Box(Modifier.weight(1f).fillMaxWidth().clipToBounds()) {
                if (at < 1f) Box(Modifier.fillMaxSize().offset { androidx.compose.ui.unit.IntOffset((-at * width).toInt(), 0) }.testTag("dms-pane").then(if (tab == Tab.Profile) Modifier.clearAndSetSemantics { } else Modifier).onGloballyPositioned { dev.morpheus.app.AppState.slide(2, it.positionInWindow().x) }) { DmsPane(model, onOpenRoom, withBar = false) }
                if (at > 0f) Box(Modifier.fillMaxSize().offset { androidx.compose.ui.unit.IntOffset(((1f - at) * width).toInt(), 0) }.testTag("servers-pane").onGloballyPositioned { dev.morpheus.app.AppState.slide(3, it.positionInWindow().x) }) { ServersPane(model, onOpenRoom, withBar = false) }
            }
            // #897: the push-setup warning sits at the bottom of the lists, above their bar (near the thumb), not at the top.
            bottomBanner()
            SharedListBar(model, at)
        }
    }
}

/** The rail of servers and the channels of the one it points at, with the search bar under them (the quick switcher, #500). */
@Composable
fun ServersPane(model: AppModel, onOpenRoom: (RoomItem) -> Unit, modifier: Modifier = Modifier, selectedRoom: String? = null, withBar: Boolean = true) {
    val sidebar by model.sidebar.collectAsState()
    val key by model.scopeKey.collectAsState()
    val leftRail by model.leftRail.collectAsState()
    val bar = sidebar
    if (bar == null) {
        SurfaceColumn(modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            Row(Modifier.weight(1f).fillMaxWidth()) {
                if (leftRail) {
                    SurfaceBox(Modifier.width(Size.rail).fillMaxHeight(), color = MaterialTheme.colorScheme.background) {}
                    SurfaceColumn(Modifier.weight(1f).fillMaxHeight(), color = MaterialTheme.colorScheme.surface, verticalArrangement = Arrangement.Bottom) { SkeletonRows(8, avatars = false) }
                } else {
                    SurfaceColumn(Modifier.weight(1f).fillMaxHeight(), color = MaterialTheme.colorScheme.surface, verticalArrangement = Arrangement.Bottom) { SkeletonRows(8, avatars = false) }
                    SurfaceBox(Modifier.width(Size.rail).fillMaxHeight(), color = MaterialTheme.colorScheme.background) {}
                }
            }
            if (withBar) ListSearchBar(model, t("Search"))
        }
        return
    }
    val scopes = bar.scopes.filter { it.kind != ScopeKind.DMS }
    val railRows by model.railRows.collectAsState()
    LaunchedEffect(scopes.size) { model.refreshRail() }
    val scope = scopes.firstOrNull { it.key == key } ?: scopes.firstOrNull()
    LaunchedEffect(scope?.key) {
        if (scope?.kind == ScopeKind.SERVER) model.loadSpaceRooms(scope.key)
    }
    // The desktop's menu for the server, and the phone's way to the servers screen (order, folders) at its end.
    val serverMenu = rememberServerMenu(model)
    val serverRows = serverMenu.rows
    val manage = serverMenu.open
    SurfaceColumn(modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Row(Modifier.weight(1f).fillMaxWidth()) {
            val rail = @Composable {
                Rail(scopes, railRows, scope?.key, { f -> model.openSheet(f.name) { model.morpheus.folderMenuRows(f.id, f.name) } }, onReorder = { model.setRailOrder(it) }, onManage = manage, closeSheet = { model.closeSheet() }, onPress = { shown -> model.prefetchMenu("scope:${shown.key}") { serverRows(shown) } }, topDown = leftRail, onLeft = leftRail) { model.selectScope(it.key) }
            }
            val channels = @Composable {
                if (scope == null) {
                    EmptyState(dev.morpheus.app.R.drawable.ic_ms_tag, t("Nothing here yet"), t("Join a server or start a conversation from the search bar."), Modifier.weight(1f))
                } else {
                    val record by model.lastChats.collectAsState()
                    ChannelList(scope, bar.invites, model, onOpenRoom, Modifier.weight(1f), selectedRoom ?: model.lastChannelIn(scope.key, record), topDown = leftRail, loaded = bar.loaded, railOnLeft = leftRail)
                }
            }
            if (leftRail) {
                rail()
                channels()
            } else {
                channels()
                rail()
            }
        }
        if (withBar) {
            if (scope == null) ListSearchBar(model, t("Search"))
            else ListSearchBar(model, t("Search %{name}", "name" to scope.title)) { ServerButton(scope, { manage(scope) }) }
        }
    }
}

/** Direct messages: one list of people, the same row as a channel, newest at the bottom, with the search bar under it. */
@Composable
fun DmsPane(model: AppModel, onOpenRoom: (RoomItem) -> Unit, withBar: Boolean = true) {
    val bar by model.sidebar.collectAsState()
    val scope = bar?.scopes?.firstOrNull { it.kind == ScopeKind.DMS }
    // The DM a swipe right would open is marked like a server's last channel (#509); it follows the record, so it changes as soon as another is viewed.
    val record by model.lastChats.collectAsState()
    // The DM a swipe right would open: the last DM opened, or — with no DM history — the bottom DM (top on desktop) (#688);
    // re-read when the record or the DM list changes (the fallback needs the list).
    val lastDm = remember(record, bar) { (model.swipeStep(uniffi.morpheus_ffi.SwipeList.DMS, fingerLeft = false) as? uniffi.morpheus_ffi.SwipeStep.Open)?.room }
    val isLoaded = bar?.loaded ?: false
    SurfaceColumn(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.surface) {
        // Skeletons while loading or empty, never the previous account's entries: the list is cleared on account switch (#689).
        if (scope == null || (!isLoaded && scope.sections.all { it.rooms.isEmpty() })) {
            Column(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.Bottom) { SkeletonRows(8) }
        } else {
            ChannelList(scope, emptyList(), model, onOpenRoom, Modifier.weight(1f).fillMaxWidth(), lastDm, loaded = isLoaded)
        }
        if (withBar) ListSearchBar(model, t("Search DMs")) { MeButton(model) }
    }
}

@Composable
private fun Rail(
    scopes: List<ScopeItem>, rows: List<uniffi.morpheus_ffi.RailRowItem>, selected: String?,
    onFolder: (RailEntry.Folder) -> Unit, onReorder: (List<String>) -> Unit, onManage: (ScopeItem) -> Unit,
    closeSheet: () -> Unit, onPress: (ScopeItem) -> Unit,
    topDown: Boolean = false, onLeft: Boolean = false,
    onSelect: (ScopeItem) -> Unit,
) {
    // A long press on a server picks it up: drag it to where it goes. Let go without moving and the servers screen
    // (folders, order) opens. The order is the account's, so every device has it.
    val step = with(androidx.compose.ui.platform.LocalDensity.current) { (Size.railItem + Space.lg).toPx() }
    var dragging by remember { mutableStateOf<String?>(null) }
    var shift by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    var openFolders by remember { mutableStateOf(setOf<String>()) }
    val entries = railEntries(scopes, rows, openFolders, selected)
    var opened by remember { mutableStateOf(false) }
    // The corner where the rail meets the channel list at the bottom is the rail's own (#862), and the list's corners are square
    // (the list and its search bar are one surface): the surface is laid underneath the rail and the rail's fill is cut away there,
    // showing it through.
    Surface(
        Modifier.width(Size.rail).fillMaxHeight().testTag("rail").semantics { cornerDp = Radius.lg.value },
        color = MaterialTheme.colorScheme.surface,
    ) {
    Surface(Modifier.fillMaxSize().clip(railShape(onLeft)), color = MaterialTheme.colorScheme.background) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
    val railList = androidx.compose.foundation.lazy.rememberLazyListState()
    if (!topDown) {
        KeepAtFoot(railList, entries.firstOrNull()?.key)
    }
    LazyColumn(
        // The 16 dp gap under the last item is the rail's own, outside what scrolls (#862): inside a list that scrolls the room
        // under its last item is the list's to keep, and it scrolls away when the rail is at its foot (a phone has more servers
        // than fit), which left the bottom item flush against the edge there.
        Modifier.stretch(railList).fillMaxSize().padding(bottom = Space.lg), state = railList, reverseLayout = !topDown,
        // The first server is at the bottom, near the thumb (#503).
        // Room above the first item (#612, #658, #771): the list scrolls down until its top item is around halfway down the page.
        contentPadding = if (topDown) PaddingValues(top = Space.lg) else PaddingValues(top = maxHeight / 2),
        verticalArrangement = Arrangement.spacedBy(Space.lg, if (topDown) Alignment.Top else Alignment.Bottom),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        items(entries, key = { it.key }) { entry ->
            if (entry is RailEntry.Folder) {
                RailFolderBadge(entry, { onFolder(entry) }, onLeft = onLeft) { openFolders = if (entry.id in openFolders) openFolders - entry.id else openFolders + entry.id }
                return@items
            }
            val scope = (entry as RailEntry.Scope).item
            val inFolder = entry.inFolder
            val on = scope.key == selected
            val dragged = dragging == scope.key
            // A press that became a long press is not also a tap when the finger lifts.
            val held = remember { booleanArrayOf(false) }
            // The gesture outlives list updates (a sync mid-press must not restart it and lose the press),
            // so it reads the current list and server when it ends.
            val currentScopes by androidx.compose.runtime.rememberUpdatedState(entries.filter { !(it is RailEntry.Scope && it.inFolder) })
            val currentScope by androidx.compose.runtime.rememberUpdatedState(scope)
            val manage by androidx.compose.runtime.rememberUpdatedState(onManage)
            val reorder by androidx.compose.runtime.rememberUpdatedState(onReorder)
            val onPressed by androidx.compose.runtime.rememberUpdatedState(onPress)
            var itemWindowY by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
            var initialDragWindowY by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
            Box(
                Modifier.size(Size.rail, Size.railItem)
                    .zIndex(if (dragged) 1f else 0f)
                    .graphicsLayer { translationY = if (dragged) shift else 0f; alpha = if (dragged) 0.85f else 1f }
                    .onGloballyPositioned { itemWindowY = it.positionInWindow().y }
                    .pointerInput(Unit) {
                        awaitEachGesture {
                            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                            held[0] = false
                            onPressed(currentScope)
                        }
                    }
                    .then(
                        if (scope.kind != ScopeKind.SERVER) Modifier else Modifier.pointerInput(scope.key) {
                            detectDragGesturesAfterLongPress(
                                onDragStart = { offset ->
                                    held[0] = true
                                    dragging = currentScope.key
                                    initialDragWindowY = itemWindowY + offset.y
                                    shift = 0f
                                    opened = true
                                    manage(currentScope)
                                },
                                onDrag = { change, _ ->
                                    change.consume()
                                    // True finger movement on screen: immune to the item shifting under the finger (e.g. SecurityBanner popping up at the foot)
                                    val currentWindowY = itemWindowY + change.position.y
                                    shift = currentWindowY - initialDragWindowY
                                    // The sheet came at the long press (#530); a drag from there picks the server up instead, so the sheet goes.
                                    val dragThreshold = (step / 3f).coerceAtLeast(24f)
                                    if (opened && !inFolder && kotlin.math.abs(shift) > dragThreshold) { opened = false; closeSheet() }
                                },
                                onDragEnd = {
                                    // The list is drawn from the bottom: a drag up moves the server later in the order.
                                    val by = if (topDown) Math.round(shift / step) else -Math.round(shift / step)
                                    dragging = null; shift = 0f
                                    if (by != 0 && !inFolder) {
                                        val order = currentScopes.toMutableList()
                                        val index = order.indexOfFirst { it.key == currentScope.key }
                                        if (index >= 0) {
                                            order.add((index + by).coerceIn(0, order.lastIndex), order.removeAt(index))
                                            reorder(order.filter { it is RailEntry.Folder || (it is RailEntry.Scope && it.item.kind == ScopeKind.SERVER) }.map { it.key.removePrefix("space:") })
                                        }
                                    }
                                },
                                // A press let go without a move ends as a cancel.
                                onDragCancel = { dragging = null; shift = 0f },
                            )
                        },
                    ),
                contentAlignment = Alignment.Center,
            ) {
                // As on the desktop's rail: every icon a rounded square (48 dp, a corner of a third of it), the selected one
                // in the accent with a tall white mark at the edge, 8 dp for news and none otherwise.
                val shape = RoundedCornerShape(Radius.lg)
                Surface(
                    onClick = { if (!held[0]) onSelect(scope) },
                    modifier = Modifier
                        .size(if (inFolder) 40.dp else 48.dp)
                        .clip(shape)
                        .semantics { contentDescription = scope.title }
                        .testTag("scope-${scope.title}"),
                    color = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceContainerHigh,
                ) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    when (scope.kind) {
                        ScopeKind.SERVER -> ServerIcon(scope.avatar, scope.title, if (inFolder) 40.dp else 48.dp, key = scope.avatarKey)
                        else -> GlyphIcon(
                            when (scope.kind) {
                                ScopeKind.FAVORITES -> if (on) dev.morpheus.app.R.drawable.ic_ms_star_fill else dev.morpheus.app.R.drawable.ic_ms_star
                                ScopeKind.NETWORK -> if (on) dev.morpheus.app.R.drawable.ic_ms_link_fill else dev.morpheus.app.R.drawable.ic_ms_link
                                else -> if (on) dev.morpheus.app.R.drawable.ic_ms_tag_fill else dev.morpheus.app.R.drawable.ic_ms_tag
                            },
                            tint = if (on) onColour(MaterialTheme.colorScheme.primary) else MaterialTheme.colorScheme.onSurface,
                        )
                    }
                    }
                }
                RailCallBadge(scope.callBadge, scope.inCall, scope.title, if (inFolder) 40.dp else 48.dp, Modifier.align(Alignment.Center))
                Surface(
                    Modifier.align(if (onLeft) Alignment.CenterStart else Alignment.CenterEnd).width(uniffi.morpheus_ffi.screenTokens().railMarkWidth.dp)
                        .height(if (on) uniffi.morpheus_ffi.screenTokens().railMarkSelected.dp else if (scope.hasUnread) uniffi.morpheus_ffi.screenTokens().railMarkNews.dp else 0.dp)
                        .clip(if (onLeft) RoundedCornerShape(topEnd = Radius.xs, bottomEnd = Radius.xs) else RoundedCornerShape(topStart = Radius.xs, bottomStart = Radius.xs)) // white on the rail, as the desktop mark; red for news that mentions you (#778)
                        .then(if (on) Modifier.testTag("rail-pill-selected") else if (scope.hasUnread) Modifier.testTag("dot-${scope.title}").semantics { stateDescription = if (scope.highlights > 0UL) "mentions" else "unread" } else Modifier),
                    color = if (!on && scope.highlights > 0UL) MaterialTheme.colorScheme.error else Identity.MediaLight,
                ) {}
                if (scope.kind == ScopeKind.DMS && scope.unreadCount > 0UL) { // only the direct messages count; the rest are the dot (#778)
                    BadgePill(scope.unreadCount, scope.highlights > 0UL, "mentions-${scope.title}", Modifier.align(Alignment.BottomEnd).padding(end = Space.sm))
                }
            }
        }
    }
    }
    }
    }
}

@Composable
private fun ChannelList(
    scope: ScopeItem, invites: List<InviteItem>, model: AppModel, onOpenRoom: (RoomItem) -> Unit,
    modifier: Modifier, selectedRoom: String?,
    topDown: Boolean = false, loaded: Boolean = true, railOnLeft: Boolean? = null,
) {
    androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.listDrawn() }
    // The list is one square surface with its search bar (#862): the join's one curve is the rail's own bottom corner, never the
    // list's (#551's rounded list corner showed the background through the join and is gone).
    SurfaceColumn(
        modifier.testTag("channel-panel"),
        color = MaterialTheme.colorScheme.surface,
    ) {
        if (scope.sections.all { it.rooms.isEmpty() } && invites.isEmpty() && scope.unjoined.isEmpty() && !scope.unjoinedLoading) {
            if (!loaded) {
                Column(Modifier.fillMaxSize().padding(top = Space.xl)) { SkeletonRows(8, avatars = false) }
            } else {
                EmptyState(
                    if (scope.kind == ScopeKind.DMS) dev.morpheus.app.R.drawable.ic_ms_forum else dev.morpheus.app.R.drawable.ic_ms_tag,
                    if (scope.kind == ScopeKind.DMS) t("No conversations yet") else t("No channels yet"),
                    t("Start one from the search bar."),
                    // The obvious next step: the search bar's quick switcher, where a conversation is started (or joined).
                    actionLabel = t("Search"),
                    onAction = { model.openSwitcher() },
                )
            }
            return@SurfaceColumn
        }
        // Each rail entry has its own scroll position.
        key(scope.key) {
            val listState = rememberLazyListState()
            if (!topDown) {
                KeepAtFoot(listState, scope.sections.firstOrNull { it.rooms.isNotEmpty() }?.rooms?.first()?.id)
            }
            // A new invitation goes above the rooms (the far end of the list): the list stays on the room it was showing, so go and look.
            LaunchedEffect(invites.size) {
                if (invites.isNotEmpty()) {
                    if (topDown) listState.animateScrollToItem(0)
                    else listState.animateScrollToItem(listState.layoutInfo.totalItemsCount - 1)
                }
            }
            // Every list is anchored at the bottom, near the thumb: the first room is the lowest, later ones go up, and a short list rests at the
            // bottom (#471, #503). The list is laid out from the bottom, so a section's rooms come before its heading (drawn above them), and the
            // invitations come last (they are at the top).
            // TalkBack reads a reverse-layout list bottom-up unless told otherwise (#607): the list is one
            // traversal group and every item carries a traversalIndex in visual top-to-bottom order.
            val reverseLayout = !topDown
            // One grey row per child the server lists that we are not in yet, so the real rows land
            // exactly where the skeletons stood and nothing already drawn moves (#807, AGENTS.md §4).
            // Latched: joined rooms still arriving make the count fall, but a drawn placeholder stays until the real rows replace it.
            val latch = remember(scope.key) { intArrayOf(0) }
            val loadingPlaceholders = scope.unjoinedLoading && scope.kind == ScopeKind.SERVER
            latch[0] = if (loadingPlaceholders) maxOf(latch[0], scope.unjoinedPlaceholder.toInt()) else 0
            val placeholders = latch[0]
            // One flat list of everything in insertion order; `key` keys Compose, `traversalIndex` is assigned separately.
            val entries: List<ChannelEntry> = buildList {
                if (topDown) {
                    if (invites.isNotEmpty()) {
                        add(ChannelEntry.Header(t("Invites"), "invites-heading"))
                        for (invite in invites) add(ChannelEntry.Invite(invite, "invite-${invite.id}"))
                    }
                    for ((index, section) in scope.sections.withIndex()) {
                        section.title?.let { add(ChannelEntry.Header(it, "section-$index-$it")) }
                        for (room in section.rooms) add(ChannelEntry.Room(room, room.id))
                    }
                    if (scope.unjoined.isNotEmpty()) {
                        add(ChannelEntry.Header(t("More channels"), "more-channels-heading"))
                        for (channel in scope.unjoined) add(ChannelEntry.Unjoined(channel, "unjoined-${channel.id}"))
                    } else if (placeholders > 0) {
                        add(ChannelEntry.Header(t("More channels"), "more-channels-heading"))
                        for (i in 0 until placeholders) add(ChannelEntry.MoreChannelsSkeleton(i, "more-channels-skeleton-$i"))
                    }
                } else {
                    for ((index, section) in scope.sections.withIndex()) {
                        for (room in section.rooms) add(ChannelEntry.Room(room, room.id))
                        section.title?.let { add(ChannelEntry.Header(it, "section-$index-$it")) }
                    }
                    if (scope.unjoined.isNotEmpty()) {
                        for (channel in scope.unjoined.asReversed()) add(ChannelEntry.Unjoined(channel, "unjoined-${channel.id}"))
                        add(ChannelEntry.Header(t("More channels"), "more-channels-heading"))
                    } else if (placeholders > 0) {
                        // Bottom-first: the lowest skeleton row sits where the last real row lands, with the heading above it.
                        for (i in (0 until placeholders).reversed()) add(ChannelEntry.MoreChannelsSkeleton(i, "more-channels-skeleton-$i"))
                        add(ChannelEntry.Header(t("More channels"), "more-channels-heading"))
                    }
                    if (invites.isNotEmpty()) {
                        for (invite in invites) add(ChannelEntry.Invite(invite, "invite-${invite.id}"))
                        add(ChannelEntry.Header(t("Invites"), "invites-heading"))
                    }
                }
            }
            val totalItems = entries.size
            BoxWithConstraints(Modifier.fillMaxSize().testTag("rooms-list")) {
            LazyColumn(
                Modifier.stretch(listState).fillMaxSize().semantics { isTraversalGroup = true },
                state = listState,
                reverseLayout = reverseLayout,
                // Room above the first item (#612, #658, #771): the list scrolls down until its top item is around halfway down the page.
                contentPadding = if (topDown) PaddingValues(top = Space.lg, bottom = Space.lg) else PaddingValues(top = maxHeight / 2),
            ) {
                items(totalItems, key = { entries[it].key }) { insertionIndex ->
                    // Insertion order is drawing order; a reverse-layout list draws it bottom-up, so count down from the total for TalkBack (#607).
                    val order = Modifier.animateItem().semantics { traversalIndex = if (reverseLayout) (totalItems - 1 - insertionIndex).toFloat() else insertionIndex.toFloat() }
                    when (val entry = entries[insertionIndex]) {
                        is ChannelEntry.Header -> SectionHeader(entry.title, order)
                        is ChannelEntry.Invite -> InviteCard(entry.invite, model, order)
                        is ChannelEntry.MoreChannelsSkeleton -> SkeletonItem(entry.index, avatars = false, modifier = order.testTag("more-channels-skeleton"))
                        is ChannelEntry.Unjoined -> UnjoinedChannelRow(
                            entry.channel,
                            onClick = { model.joinUnjoined(entry.channel.id, entry.channel.via) },
                            modifier = order,
                        )
                        is ChannelEntry.Room -> {
                            val room = entry.room
                            RoomRow(
                                room, room.id == selectedRoom,
                                onOpen = { if (room.isVoice) model.startCall(room.id, room.name) else onOpenRoom(room) },
                                onChat = { onOpenRoom(room) },
                                onMenu = { model.openSheet(room.name) { model.menu("room:${room.id}") { model.androidRoomMenu(model.morpheus.roomMenuRows(room.id)) } } },
                                onPress = { model.prefetchMenu("room:${room.id}") { model.androidRoomMenu(model.morpheus.roomMenuRows(room.id)) } },
                                onHold = { if (!room.isVoice) model.warm(room) },
                                modifier = order,
                                footRailOnLeft = if (railOnLeft != null && entry === (if (topDown) entries.lastOrNull() else entries.firstOrNull())) railOnLeft else null,
                                callName = { id ->
                                    val names by model.callNames.collectAsState()
                                    LaunchedEffect(id) { model.wantName(id) }
                                    model.nameOf(id, names)
                                },
                            )
                        }
                    }
                }
            }
            }
        }
    }
}

/** One item of the room list (#607): insertion order picks the drawing order; `key` keys Compose; traversal order is assigned separately. */
private sealed interface ChannelEntry {
    val key: String
    data class Header(val title: String, override val key: String) : ChannelEntry
    data class Room(val room: RoomItem, override val key: String) : ChannelEntry
    data class Invite(val invite: InviteItem, override val key: String) : ChannelEntry
    data class Unjoined(val channel: uniffi.morpheus_ffi.UnjoinedChannel, override val key: String) : ChannelEntry
    data class MoreChannelsSkeleton(val index: Int, override val key: String) : ChannelEntry
}

@Composable
private fun UnjoinedChannelRow(
    channel: uniffi.morpheus_ffi.UnjoinedChannel,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val glyph = if (channel.isVoice) dev.morpheus.app.R.drawable.ic_ms_volume_up else dev.morpheus.app.R.drawable.ic_ms_tag
    // The same 56 dp one-line Material list row as a joined channel, its icon on the same line (#566, #807).
    ListRow(
        channel.name, "unjoined-${channel.name}",
        modifier = modifier.height(RowHeight),
        quiet = true,
        leading = {
            Row(Modifier.padding(start = RowIconLine - Space.lg - RowGlyph / 2), verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(glyph, size = RowGlyph, tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        },
        onClick = onClick,
    )
}

/** Where the left icons of a row are centred, from the panel's edge: the line of the search bar's search icon (#566). */
val RowIconLine = 40.dp
internal val RowGlyph = 24.dp
/** A channel row is a Material 3 one-line list item: 56 dp tall (#570). */
internal val RowHeight = 56.dp

/**
 * A channel or a DM on a list: as wide as the list (M3 ListItem: its press, its selection and its tap target span the row; a count sits in the trailing
 * slot, so a name never runs under it), at least 48 dp tall (a DM 60). `callName` names someone in the room's call.
 */
@Composable
fun RoomRow(room: RoomItem, selected: Boolean, onOpen: () -> Unit, onMenu: () -> Unit, callName: @Composable (String) -> String, modifier: Modifier = Modifier, onChat: () -> Unit = {}, onPress: () -> Unit = {}, onHold: () -> Unit = {}, footRailOnLeft: Boolean? = null) {
    val unread = (room.unread > 0UL || room.highlights > 0UL) && !room.muted
    // A locked chat shows its fingerprint at the row's trailing end, where the unread and voice marks go, so the name starts where every other row's does (#942).
    val lockEpoch by LockMarks.epoch.collectAsState()
    val locked = remember(room.id, lockEpoch) { LockMarks.has(room.id) }
    Surface(modifier.fillMaxWidth().pointerInput(room.id) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            onPress()
            // Still down and not moved after a moment: most likely a tap, so the chat is composed while the finger is on the row.
            val slop = viewConfiguration.touchSlop
            val ended = withTimeoutOrNull(30) {
                var done = false
                while (!done) {
                    val change = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == down.id }
                    done = change == null || !change.pressed || (change.position - down.position).getDistance() > slop
                }
                true
            }
            if (ended == null) onHold()
        }
    }, color = if (selected) MaterialTheme.colorScheme.surfaceContainerHigh else Color.Transparent, shape = rowFootShape(footRailOnLeft)) {
        // Just left (#497): my own name is out of the list at once, not when the server's echo arrives.
        val inCall = if (dev.morpheus.app.LeftCalls.hidesMe(room.id)) room.call.filter { it.userId != dev.morpheus.app.LeftCalls.me } else room.call
        Column {
            ListRow(
                if (room.isDm) dev.morpheus.app.Streamer.name(room.name) else room.name, "room-${room.name}",
                headlineTag = "room-name-${room.name}",
                // 56 dp, the Material one-line list item with a picture or an icon, for a person and a channel alike (#551, #570, #620).
                modifier = Modifier.height(RowHeight).semantics { if (selected) stateDescription = t("Last opened") },
                strong = unread, quiet = !unread,
                leading = {
                    // The left icon stands on the line of the search bar's search icon (#566): 40 dp from the panel's edge to its centre.
                    val showRoomIcon = !room.isDm && !room.isVoice && !room.inServer && (room.avatar != null || room.avatarKey != null)
                    Row(Modifier.padding(start = RowIconLine - Space.lg - (if (room.isDm) Size.avatar else RowGlyph) / 2), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.md)) {
                        if (room.isDm) {
                            Avatar(room.avatar, room.name, Size.avatar, Modifier.testTag("dm-avatar-${room.name}"), key = room.avatarKey, userId = room.dmUser)
                        } else if (showRoomIcon) {
                            Avatar(room.avatar, room.name, RowGlyph, Modifier.testTag("room-icon-${room.name}"), key = room.avatarKey)
                        } else {
                            GlyphIcon(if (room.isVoice) (if (selected) dev.morpheus.app.R.drawable.ic_ms_volume_up_fill else dev.morpheus.app.R.drawable.ic_ms_volume_up) else (if (selected) dev.morpheus.app.R.drawable.ic_ms_tag_fill else dev.morpheus.app.R.drawable.ic_ms_tag), Modifier.testTag(if (room.isVoice) "voice-icon-${room.name}" else "text-icon-${room.name}"), size = RowGlyph, tint = if (room.isVoice && inCall.isNotEmpty()) Identity.Green else if (unread) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                        if (room.pinned) GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_keep_fill, Modifier.semantics { contentDescription = t("Pinned") }.testTag("pin-${room.name}"), size = 16.dp)
                        if (room.muted) GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_notifications_off_fill, Modifier.semantics { contentDescription = t("Muted") }.testTag("muted-room-${room.name}"), size = 16.dp)
                    }
                },
                trailing = if (locked || room.isVoice || room.highlights > 0UL || room.unread > 0UL) ({
                    // The chat glyph (24 dp in its 48 dp button) ends 28 dp from the panel's right edge, as the left icon (24 dp, centred 40 dp in) starts 28 dp from its left edge (#566).
                    Row(Modifier, horizontalArrangement = Arrangement.spacedBy(Space.xs), verticalAlignment = Alignment.CenterVertically) {
                        LockMark(room.id, "locked-room-${room.name}")
                        if (room.isVoice && inCall.isNotEmpty()) CallRowTimer(room.name, inCall.firstOrNull()?.startedMs)
                        if (room.isVoice) IconAction(dev.morpheus.app.R.drawable.ic_voice_chat, t("Open chat"), "voice-chat-${room.name}", { if (!SwipeTouch.isSwipeTail()) onChat() })
                        if (room.highlights > 0UL) MentionPill(room.highlights, "mention-${room.name}")
                        if (room.unread > 0UL) UnreadBadge(room.unread, "badge-${room.name}", muted = room.muted)
                    }
                }) else null,
                onLongClick = onMenu,
                onClick = { if (!SwipeTouch.isSwipeTail()) onOpen() },
            )
            if (inCall.isNotEmpty()) {
                Column(Modifier.fillMaxWidth().padding(bottom = Space.xs)) {
                    for (member in inCall) {
                        val name = callName(member.userId)
                        val avatars by dev.morpheus.app.People.avatars.collectAsState()
                        val speakers by CallModel.speakers.collectAsState()
                        val speaks = speakers.first == room.id && member.userId in speakers.second
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .height(32.dp)
                                .padding(start = 28.dp, end = Space.lg),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(Space.sm),
                        ) {
                            Box(
                                Modifier
                                    .size(24.dp)
                                    .then(if (speaks) Modifier.border(2.dp, Identity.Green, CircleShape) else Modifier),
                                contentAlignment = Alignment.Center,
                            ) {
                                Avatar(avatars[member.userId], name, 20.dp, Modifier.testTag("in-call-avatar-${room.name}-$name"), userId = member.userId)
                            }
                            Text(
                                name,
                                Modifier.weight(1f).testTag("in-call-${room.name}-$name"),
                                color = if (speaks) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                style = MaterialTheme.typography.bodySmall,
                            )
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(Space.xs),
                            ) {
                                if (member.muted || member.deafened) {
                                    GlyphIcon(
                                        if (member.deafened) dev.morpheus.app.R.drawable.ic_lucide_headphone_off else dev.morpheus.app.R.drawable.ic_ms_mic_off,
                                        Modifier.testTag("in-call-muted-${room.name}-$name"),
                                        size = 16.dp,
                                        tint = if (member.alert) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                CallMemberMarks(room.id, room.name, name, member.userId, member)
                                // The game they play, with the mute marks (#1057).
                                GameBadge(member.userId, 16.dp, "in-call-game-${room.name}-$name", MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                    }
                }
            }
        }
    }
}

/** Whether the verify banner is at the bottom of the lists (and so takes the navigation bar's room, #863). */
@Composable
private fun verifyBannerShown(model: AppModel): Boolean {
    val security by model.security.collectAsState()
    val status = security?.status?.collectAsState()?.value ?: return false
    return !(status.deviceVerified && status.recovery != uniffi.morpheus_ffi.RecoveryKind.NEEDS_KEY)
}

/** Shown while this device is not verified or cannot read the key backup yet. */
@Composable
private fun SecurityBanner(model: AppModel) {
    if (!verifyBannerShown(model)) return
    // #863: the row's own raised fill runs under the transparent navigation bar; the row itself stays above it.
    Surface(Modifier.fadeInOnce().fillMaxWidth(), color = MaterialTheme.colorScheme.surfaceContainerHigh) {
        Box(Modifier.navigationBarsPadding()) {
        ListRow(
            t("Verify this device to read your encrypted messages"), "verify-banner",
            selected = true,
            leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_shield, tint = MaterialTheme.colorScheme.primary) },
            trailing = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_chevron_right) },
        ) { model.openSecurity() }
        }
    }
}

/** Background notifications are off (#685): no push app is installed. Noticeable; a tap opens the setup sheet. */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun PushSetupBanner(model: AppModel, sheetOpen: Boolean, onSheetOpen: (Boolean) -> Unit) {
    val needsSetup by model.needsPushSetup.collectAsState()
    val hidden by dev.morpheus.app.AppState.pushSetupHidden.collectAsState()
    if (!needsSetup || hidden) return
    androidx.compose.material3.Card(
        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.md, vertical = Space.xs).testTag("push-setup-warning"),
        shape = RoundedCornerShape(Radius.lg),
        colors = androidx.compose.material3.CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            contentColor = MaterialTheme.colorScheme.onSurface,
        ),
    ) {
        ListRow(
            t("Background notifications are off"), "push-setup-warning-row",
            supporting = t("Tap to set up notifications"),
            selected = true,
            leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_notifications_off, tint = Identity.Warn) },
            trailing = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_chevron_right) },
        ) { onSheetOpen(true) }
    }
    if (sheetOpen) PushSetupSheet(model = model, onDismiss = { onSheetOpen(false); model.refreshPushSetup() })
}

/** An invitation: who asked, to what, and the two answers. */
@Composable
fun InviteCard(invite: InviteItem, model: AppModel, modifier: Modifier = Modifier) {
    androidx.compose.material3.Card(
        modifier.fillMaxWidth().padding(horizontal = Space.md, vertical = Space.xs).testTag("invite-${invite.name}"),
        colors = androidx.compose.material3.CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh, contentColor = MaterialTheme.colorScheme.onSurface),
    ) {
        Column(Modifier.padding(Space.md), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
            Text(invite.name, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(invite.line, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("invite-line"))
            Row(horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                androidx.compose.material3.Button({ model.answerInvite(invite.id, true) }, Modifier.testTag("invite-accept-${invite.name}")) { Text(t("Accept")) }
                TextButton({ model.answerInvite(invite.id, false) }, Modifier.testTag("invite-decline-${invite.name}")) { Text(t("Decline")) }
            }
        }
    }
}



/**
 * The rail's corners where it meets the channel list, at the bottom (#862) and the top (#884, below the status bar): the list and its search bar are one surface, and the
 * list's own corners are square, so the join's one curve belongs to the rail's fill there (bottom-left with the rail on the right,
 * bottom-right with it on the left), and the surface shows through it.
 */
internal fun railShape(railOnLeft: Boolean): RoundedCornerShape =
    if (railOnLeft) RoundedCornerShape(topEnd = Radius.lg, bottomEnd = Radius.lg) else RoundedCornerShape(topStart = Radius.lg, bottomStart = Radius.lg)

/** The rail's corner at the list's foot, as the bottom item's highlight draws it on its own side (#884): the same radius, so the two curves meet. */
internal fun rowFootShape(railOnLeft: Boolean?): androidx.compose.ui.graphics.Shape = when (railOnLeft) {
    null -> androidx.compose.ui.graphics.RectangleShape
    true -> RoundedCornerShape(bottomStart = Radius.lg)
    false -> RoundedCornerShape(bottomEnd = Radius.lg)
}

/** The menu of a server on the rail and on the bar: what the sheet holds, and opening it (the servers screen is at its end). */
class ServerMenu(val rows: suspend (ScopeItem) -> List<uniffi.morpheus_ffi.MenuRow>, val open: (ScopeItem) -> Unit)

@Composable
fun rememberServerMenu(model: AppModel): ServerMenu = remember(model) {
    val rows: suspend (ScopeItem) -> List<uniffi.morpheus_ffi.MenuRow> = { shown ->
            (if (shown.kind == ScopeKind.SERVER) model.morpheus.serverMenuRows(shown.key.removePrefix("space:")) + uniffi.morpheus_ffi.MenuRow("reorder-channels:${shown.key.removePrefix("space:")}", "Reorder channels", t("Reorder channels"), "move", false, false, false, null, emptyList()) else emptyList()) + uniffi.morpheus_ffi.MenuRow("reorder", "Reorder servers", t("Reorder servers"), "move", false, false, false, null, emptyList())
    }
    ServerMenu(rows) { shown -> model.openSheet(shown.title) { model.menu("scope:${shown.key}") { rows(shown) } } }
}

/**
 * The search bar under the two lists: one bar that stays put while the lists slide (#565), its hint and its button crossfading between the DMs
 * (your picture) and the server the Servers page is on (its icon). The Rooms scope (the rooms in no server) is nobody's server: its end button
 * is your picture too, opening Settings as on the DMs (#937).
 */
@Composable
private fun SharedListBar(model: AppModel, at: Float) {
    val dms = at < 0.5f
    val sidebar by model.sidebar.collectAsState()
    val key by model.scopeKey.collectAsState()
    val scopes = sidebar?.scopes?.filter { it.kind != ScopeKind.DMS }.orEmpty()
    val scope = scopes.firstOrNull { it.key == key } ?: scopes.firstOrNull()
    // No server is open on the Rooms scope, so there is nothing to fade to: the picture stays as the DMs' does (#937).
    val rooms = scope?.kind == ScopeKind.ROOMS
    LaunchedEffect(scope?.key) {
        if (scope?.kind == ScopeKind.SERVER) model.loadSpaceRooms(scope.key)
    }
    val menu = rememberServerMenu(model)
    val hint = if (dms) t("Search DMs") else if (scope == null) t("Search") else t("Search %{name}", "name" to scope.title)
    // The picture and the server's icon are the same size in the same place (one box), and fade into each other as the lists slide: the picture
    // by 1 - progress, the icon by progress (#596).
    ListSearchBar(model, hint) {
        androidx.compose.foundation.layout.Box(Modifier.padding(end = (Size.target - BarButtonSize) / 2).size(Size.target)) {
            val meAlpha = if (rooms) 1f else (1f - at).coerceIn(0f, 1f)
            val serverAlpha = if (rooms) 0f else at.coerceIn(0f, 1f)
            androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.barFade(at, meAlpha, serverAlpha) }
            if (meAlpha > 0f) Box(Modifier.graphicsLayer { alpha = meAlpha }) { MeButton(model) }
            if (serverAlpha > 0f && scope != null) Box(Modifier.graphicsLayer { alpha = serverAlpha }) { ServerButton(scope, { menu.open(scope) }, padded = false) }
        }
    }
}

/**
 * A bottom-anchored list (reverse layout: its first item is the lowest) that rests at its foot stays there when its first item changes (a room
 * arrives, or one moves up to be the newest). Otherwise the list keeps its scroll anchor on the row it was showing and the new first row sits under the
 * edge until the person scrolls (#644). A list the person has scrolled away from, or is dragging, does not move. Whether it was at rest at its foot
 * is noted as the list settles, not read while composing (a read here would recompose the screen at every frame of a scroll).
 */
@Composable
private fun KeepAtFoot(state: androidx.compose.foundation.lazy.LazyListState, firstKey: Any?) {
    val atFoot = remember { BooleanArray(1) }
    LaunchedEffect(state) {
        androidx.compose.runtime.snapshotFlow { state.firstVisibleItemIndex == 0 && state.firstVisibleItemScrollOffset == 0 && !state.isScrollInProgress }
            .collect { atFoot[0] = it }
    }
    val last = remember { arrayOf(firstKey) }
    if (last[0] != firstKey) {
        if (atFoot[0]) state.requestScrollToItem(0)
        last[0] = firstKey
    }
}

/**
 * A chat locked with the phone's screen lock shows a small fingerprint (#942) in its row in every list it is in: the channel list,
 * Rooms, the DM list, the inbox and the search. It is 16 dp like the pin and the mute marks beside it, in the muted ink, so a row
 * keeps its height whether it has one or not.
 */
@Composable
fun LockMark(roomId: String, tag: String, modifier: Modifier = Modifier) {
    val epoch by LockMarks.epoch.collectAsState()
    if (remember(roomId, epoch) { LockMarks.has(roomId) }) {
        GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_fingerprint, modifier.semantics { contentDescription = t("Locked") }.testTag(tag), size = 16.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}
