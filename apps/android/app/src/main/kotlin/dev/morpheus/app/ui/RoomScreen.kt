package dev.morpheus.app.ui

import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.ui.graphics.SolidColor
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.combinedClickable
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitHorizontalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.horizontalDrag
import kotlinx.coroutines.flow.first
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.ui.layout.layout
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.material3.Icon
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.semantics.testTag
import androidx.compose.foundation.text.input.delete
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.foundation.BorderStroke
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Surface
import androidx.compose.material3.TextButton
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import dev.morpheus.app.RoomHooks
import dev.morpheus.app.open
import dev.morpheus.app.read
import dev.morpheus.app.size
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.FileKind
import uniffi.morpheus_ffi.ImageBody
import uniffi.morpheus_ffi.SuggestionItem
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.morpheus.app.AppModel
import dev.morpheus.app.People
import dev.morpheus.app.RoomModel
import uniffi.morpheus_ffi.MediaHandle
import uniffi.morpheus_ffi.MessageBody
import uniffi.morpheus_ffi.MessageItem
import uniffi.morpheus_ffi.GalleryBody
import uniffi.morpheus_ffi.GalleryItemBody
import uniffi.morpheus_ffi.GalleryItemKind
import uniffi.morpheus_ffi.GalleryTile
import uniffi.morpheus_ffi.RoomItem
import uniffi.morpheus_ffi.TimelineRow

private val quickReactions: List<String> by lazy { uniffi.morpheus_ffi.screenQuickReactions() } // the core's (#995): both apps offer the same five

/** What the picture viewer is showing: the pictures it swipes through and the one it opens on (#905: a gallery's own items). */
private class Viewer(val pictures: List<MediaHandle>, val start: Int)

/** The tint and bar of a message that mentions you (the desktop's gold). */
private val MentionGold = Identity.Mention

/** A room: its messages (newest at the bottom), a composer, and what a tap on a message offers. */
@Composable
fun RoomScreen(app: AppModel, room: RoomItem, threadRoot: String? = null, onClose: () -> Unit = { app.closeRoom() }, covered: Boolean = false) {
    // #922: the model (and its live timeline) outlives this composition for the last few rooms, so a chat drawn again for a
    // swipe keeps exactly the rows it rested with; AppModel lets it go when another account is in front or it is evicted.
    val model = remember(room.id, threadRoot) { app.roomModel(room, threadRoot) }
    androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.stage("room_screen") }
    var thread by remember(room.id) { mutableStateOf<String?>(null) }
    // Whether a room is composed (under the call screen too, #572): the debug bridge reports it.
    DisposableEffect(Unit) {
        dev.morpheus.app.AppState.chatComposed = true
        onDispose { dev.morpheus.app.AppState.chatComposed = false }
    }
    val allRows by model.rows.collectAsState()
    val hidden by model.hidden.collectAsState()
    // Chat bubbles (#894): the shared Appearance setting; off is today's layout.
    val bubbles by app.chatBubbles.collectAsState()
    val rows = remember(allRows, hidden) { if (hidden.isEmpty()) allRows else allRows.filterNot { it is TimelineRow.Message && it.message.eventId in hidden } }
    val replyingTo by model.replyingTo.collectAsState()
    // A long-press sheet is a window of its own: while it is up the keyboard goes away, and a reply from it brings the
    // keyboard back (#933). The timeline keeps the keyboard's space across that cycle while scrolled up.
    val sheet by app.sheet.collectAsState()
    if (rows.any { it is TimelineRow.Message }) androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.roomDrawn() }
    // The global page (Pins and the sheets' pages) over this room, if one is: the chat is composed under it (#912).
    val overPage by app.page.collectAsState()
    // A room just joined is listed before its name is known: the title follows the list.
    val sidebar by app.sidebar.collectAsState()
    val title = sidebar?.scopes?.flatMap { it.sections }?.flatMap { it.rooms }?.firstOrNull { it.id == room.id }?.name ?: room.name
    // A room's direct-or-not is the model's answer (the room's own m.direct targets over ffi), not this screen reading its lists:
    // a DM just made is a DM as soon as the model says so, and the reply row never names the obvious person (#766).
    val isDm by model.isDm.collectAsState()
    val encrypted = sidebar?.scopes?.flatMap { it.sections }?.flatMap { it.rooms }?.firstOrNull { it.id == room.id }?.isEncrypted ?: room.isEncrypted
    // What the composer's label shows before the name (#502): the person's picture for a DM, the server's icon for a channel.
    val listed = sidebar?.scopes?.flatMap { it.sections }?.flatMap { it.rooms }?.firstOrNull { it.id == room.id } ?: room
    val serverOfRoom = if (isDm) null else sidebar?.scopes?.firstOrNull { it.kind == uniffi.morpheus_ffi.ScopeKind.SERVER && it.sections.any { s -> s.rooms.any { r -> r.id == room.id } } }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val draftKey = room.id + "|" + (threadRoot ?: "")
    Drafts.attach(context)
    // Something another app shared and the person picked this chat for (#786): its text in the box, its files as tiles. Nothing is sent.
    val shared = remember(room.id, threadRoot) { if (threadRoot == null) dev.morpheus.app.ShareInbox.consume(room.id) else null }
    remember(shared) {
        shared?.text?.takeIf { it.isNotBlank() }?.let { text ->
            val key = room.id + "|"
            val had = Drafts.get(key).text
            val all = if (had.isBlank()) text else had + "\n" + text
            Drafts.put(key, androidx.compose.ui.text.input.TextFieldValue(all, androidx.compose.ui.text.TextRange(all.length)))
        }
    }
    // The button row above the composer goes while the box is focused or has text and returns when it is empty and not focused, or on a pull down (#502).
    // Seeded from the saved draft on the first frame so an incoming pane never lays out with the pills and shifts mid-swipe (#846).
    var composing by remember(room.id, threadRoot) { mutableStateOf(Drafts.get(draftKey).text.isNotEmpty()) }
    var pulled by remember(room.id, threadRoot) { mutableStateOf(false) }
    // The emoji panel stands in the keyboard's place; it is up here so scrolling the timeline can put it away like the keyboard (#890).
    var emojiPanel by remember(room.id, threadRoot) { mutableStateOf(false) }
    var boxEmpty by remember(room.id, threadRoot) { mutableStateOf(Drafts.get(draftKey).text.isEmpty()) }
    val scrollFocus = androidx.compose.ui.platform.LocalFocusManager.current
    val scrollKeyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val scrollView = androidx.compose.ui.platform.LocalView.current
    val editing by model.editing.collectAsState()
    var info by remember(room.id) { mutableStateOf(false) }
    var searching by remember(room.id) { mutableStateOf(false) }
    val typingLine by model.typing.collectAsState()
    var viewing by remember { mutableStateOf<Viewer?>(null) }
    val selection = remember(room.id, threadRoot) { MessageSelection() }
    // Files wait in the box as tiles and go with the next message, after its text (#418).
    var staged by remember(room.id, threadRoot) {
        mutableStateOf(shared?.files.orEmpty().mapIndexed { i, f -> Staged(System.nanoTime() + i, f.name, f.mime, f.file.readBytes().also { f.file.delete() }) })
    }
    val stage: (String, String, ByteArray) -> Unit = { name, mime, bytes -> staged = staged + Staged(System.nanoTime(), name, mime, bytes) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { uris ->
        scope.launch { for (uri in uris) context.read(uri)?.let { stage(it.name, it.mime, it.bytes) } }
    }
    // A chat composed off screen before its tap (see AppModel.warm) takes neither Back nor the share and attach hooks.
    val active = app.openRoom.collectAsState().value != null
    if (threadRoot == null && active) DisposableEffect(model) {
        RoomHooks.attach = { name, mime, bytes -> stage(name, mime, bytes) }
        onDispose { RoomHooks.attach = null }
    }

    // Opening a chat (a tap or a swipe) never focuses the message box or raises the keyboard (#480); a tap on the box does.
    val composerFocus = remember { androidx.compose.ui.focus.FocusRequester() }
    // Replying (a double tap on a message, or the menu) puts the cursor in the box and brings the keyboard up at once (#766).
    val replyKeyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val replyView = androidx.compose.ui.platform.LocalView.current
    androidx.compose.runtime.LaunchedEffect(replyingTo?.eventId) {
        if (replyingTo != null) {
            androidx.compose.runtime.withFrameNanos { }
            runCatching { composerFocus.requestFocus() }
            repeat(4) {
                kotlinx.coroutines.delay(120)
                val imeUp = androidx.core.view.ViewCompat.getRootWindowInsets(replyView)?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) == true
                if (imeUp) return@LaunchedEffect
                runCatching { composerFocus.requestFocus() }
                replyKeyboard?.show()
                androidx.core.view.ViewCompat.getWindowInsetsController(replyView)?.show(androidx.core.view.WindowInsetsCompat.Type.ime())
            }
        }
    }
    androidx.activity.compose.BackHandler(enabled = thread != null && !covered) { thread = null }
    BackHandler(enabled = active && !covered) {
        when {
            thread != null -> thread = null
            searching -> searching = false
            info -> info = false
            selection.active -> selection.clear()
            viewing != null -> viewing = null
            editing != null -> model.edit(null)
            else -> onClose()
        }
    }

    // What is read is what is in front of the person: the newest message.
    val newest = (rows.lastOrNull { it is TimelineRow.Message } as? TimelineRow.Message)?.message?.key
    // Only while this room is the one open: one that is sliding out (it stays drawn a moment) reads nothing more.
    val openNow by app.openRoom.collectAsState()
    // (Not while the chat is only peeked at, a swipe under the finger that may turn back: it is read once the finger lets go and it stays, #633.)
    val peeking by app.peeking.collectAsState()
    LaunchedEffect(newest, openNow?.id == room.id, peeking) { if (newest != null && threadRoot == null && openNow?.id == room.id && !peeking) model.markRead() }

    Box(Modifier.fillMaxSize().onGloballyPositioned { dev.morpheus.app.AppState.stage("room_laid_out") }.drawWithContent { dev.morpheus.app.AppState.stage("room_draw"); drawContent(); dev.morpheus.app.AppState.stage("room_drawn") }) {
        // The chat is drawn first and the pages a chip opens are drawn over it (#912): swiping a page away follows the finger
        // and shows the chat already in place under it, as every other pushed screen reveals what is behind it.
        // While a page covers it the chat is out of the way of the screen reader and of focus, as a screen under a pushed one is:
        // it is there to be shown, not read or typed into. (`chat-under` stays in the tree so a test can see it is composed, and
        // `chat_under_seen` says a page is over this chat, composed here under it, so a test can see both, #912.)
        Box(Modifier.fillMaxSize().then(
            if (searching || info) Modifier.focusProperties { canFocus = false }.clearAndSetSemantics { testTag = "chat-under" }
            else Modifier.testTag("chat-under")
        )) {
            // (Read in composition, so the effect runs again when a page opens or closes over the chat.)
            val pageOver = searching || info || overPage?.roomId == room.id
            androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.chatUnderSeen = pageOver }
            if (thread != null) {
                Box(Modifier.fillMaxSize().testTag("thread-panel")) { RoomScreen(app, room, thread, onClose = { thread = null }) }
            }
            // A chat has no top bar (#502), and a thread has none either (#896): both open on their content, the root message heading
            // the thread. Back is the system gesture, and it closes the thread (the BackHandler above).
            else RoomPages(app, room, threadRoot == null, isDm) { ScreenScaffold(if (threadRoot == null) "room-screen" else "thread-screen", {}, keyboardKept = app.slide.keepingKeyboard) { inner ->
            // Where the pill's top is and where the room's bottom edge is (in the root's coordinates): the timeline's content
            // rests that far up, less the 2 dp a message keeps under its text, so the newest message's text rests the pill's
            // own 8 dp above it (#865). Bars above the pill (a reply, an edit) take their room from the timeline too, so messages
            // stop at the top of the bar (#886, #766).
            var pillTop by remember { mutableFloatStateOf(0f) }
            var roomBottom by remember { mutableFloatStateOf(0f) }
            var dockTop by remember { mutableFloatStateOf(0f) }
            // Where the reply or edit bar above the pill starts (NaN with none). The bar is opaque and takes its room from the
            // timeline, so the newest message rests on its top and is never behind it (#886): the timeline follows the newest end
            // and is pushed up by the bar's growth, and a chat scrolled up takes the growth off the bottom without moving a row
            // (#766). It never floats over the messages.
            var barsTop by remember { mutableFloatStateOf(Float.NaN) }
            var barsHeight by remember { mutableFloatStateOf(0f) }
            val roomDensity = androidx.compose.ui.platform.LocalDensity.current
            // The room the bars take, known before they are laid out: one is a line of text beside a 48 dp button (#766) plus the
            // 8 dp gap it keeps under it to the field (#915). Taking it on the very frame a bar appears keeps the newest message
            // on the bar's top from that frame; a measured top only arrives a frame later, which showed the newest message behind
            // the bar for one frame (or, with the gap, 8 dp too low for one frame). Once the bar has been measured its own height
            // wins (a bigger font, two bars at once).
            val barsOpen = replyingTo != null || editing != null
            val barRoomPx = if (barsOpen && barsHeight > 0f) barsHeight else with(roomDensity) { (Size.target + Space.sm).toPx() }
            // Where the floating composer rests (the room's bottom edge less its pill's top), as this room has it now that its
            // first layout has measured both — or, on the frame before that, where it rested the last time this room was drawn
            // (#908). A chat composed again (a peek after a tap, a swipe back in) is drawn from its first frame with its
            // timeline already at rest, so nothing in the pane moves as the pane comes in.
            // The typing line has a line of its own above the composer while someone types, and the timeline follows up by it, so the
            // line never covers a message (#941); scrolled up, the room it takes comes off the bottom without moving a row (#766).
            var typingHeight by remember { mutableFloatStateOf(0f) }
            val typingNow = typingLine != null
            // #1029: the line comes and goes over short-4 (the slot grows or shrinks and the line fades), so the timeline above it glides by the line's height instead of jumping.
            val typingAmount = remember { androidx.compose.animation.core.Animatable(if (typingNow) 1f else 0f) }
            androidx.compose.runtime.LaunchedEffect(typingNow) { typingAmount.animateTo(if (typingNow) 1f else 0f, androidx.compose.animation.core.tween(Motion.Short4, easing = Motion.Standard)) }
            var lastTyping by remember { mutableStateOf("") }
            typingLine?.let { lastTyping = it }
            val typingRoomPx = (if (typingHeight > 0f) typingHeight else with(roomDensity) { 28.dp.toPx() }) * typingAmount.value
            val topAbove = (if (barsOpen && pillTop > 0f) pillTop - barRoomPx else pillTop).let { if (it > 0f) it - typingRoomPx else it }
            val gapPx = if (roomBottom > 0f && topAbove > 0f) roomBottom - topAbove else 0f
            val restPx = if (roomBottom > 0f && gapPx > 0f) gapPx else ComposerRest.of(room.id)
            // #908: the room's composer and its own bottom edge are measured now (its first layout set both), so where the
            // timeline rests is known: the pane may be drawn as the chat (Root holds it back until then, so its first drawn
            // frame is its resting one).
            androidx.compose.runtime.SideEffect {
                if (roomBottom > 0f && gapPx > 0f) {
                    ComposerRest.put(room.id, gapPx)
                    if (app.slide.measured != room.id) app.slide.measured = room.id
                }
            }
            // The timeline runs the room's whole height, under the floating composer and the transparent navigation bar (#865,
            // #863): only the top of the scaffold's insets is taken here, and the dock below keeps clear of the bar itself.
            Box(Modifier.fillMaxSize().padding(top = inner.calculateTopPadding()).onGloballyPositioned { roomBottom = it.positionInRoot().y + it.size.height }) {
            androidx.compose.runtime.CompositionLocalProvider(LocalProfileRoom provides room.id, LocalSelection provides selection) {
            Timeline(
                model, rows, modifier = Modifier.fillMaxSize(), bubbles = bubbles,
                sheetOpen = sheet != null && active,
                onActions = { message, held ->
                    // What the sheet is about: the message as it is now (a sent one still pending is replaced when the server has it).
                    var current = message
                    app.openSheet(
                        message.senderName, longPress = held, startFull = false, quickReactions = quickReactions,
                        onOutcome = { outcome ->
                            when (outcome) {
                                is uniffi.morpheus_ffi.MenuOutcome.Reply -> model.replyTo(current)
                                is uniffi.morpheus_ffi.MenuOutcome.Edit -> model.edit(current)
                                is uniffi.morpheus_ffi.MenuOutcome.Thread -> thread = current.eventId
                                is uniffi.morpheus_ffi.MenuOutcome.React -> current.eventId?.let { model.react(it, outcome.key) }
                                is uniffi.morpheus_ffi.MenuOutcome.Delete -> current.eventId?.let { model.deleteUndoable(it) }
                                is uniffi.morpheus_ffi.MenuOutcome.ViewReactions -> app.openPage(dev.morpheus.app.PageRequest("reactions", room.id, message = current))
                                is uniffi.morpheus_ffi.MenuOutcome.Report -> current.eventId?.let { app.openPage(dev.morpheus.app.PageRequest("report", room.id, it)) }
                                is uniffi.morpheus_ffi.MenuOutcome.OpenRoom -> {}
                                is uniffi.morpheus_ffi.MenuOutcome.Page -> if (outcome.kind == "select-messages") selection.start(current.key)
                                else -> {}
                            }
                        },
                        refreshWhen = if (message.eventId != null) null else ({
                            // A message that was still sending has no Reply, thread or reactions in its menu: when the server has it, the sheet is built again.
                            val confirmed = model.rows.first { rows -> rows.any { it is TimelineRow.Message && it.message.key == message.key && it.message.eventId != null } }
                                .filterIsInstance<TimelineRow.Message>().first { it.message.key == message.key }.message
                            current = confirmed
                            val rebuilt: suspend () -> List<uniffi.morpheus_ffi.MenuRow> = { app.morpheus.messageMenuRows(room.id, confirmed) + uniffi.morpheus_ffi.MenuRow("select-messages", "Select messages", t("Select messages"), "check", false, false, false, null, emptyList()) }
                            rebuilt
                        }),
                    ) { app.morpheus.messageMenuRows(room.id, current) + uniffi.morpheus_ffi.MenuRow("select-messages", "Select messages", t("Select messages"), "check", false, false, false, null, emptyList()) }
                },
                onThread = { thread = it },
                onImage = { media ->
                    // A picture swipes through the room's pictures, as before; a gallery's tile through the gallery's own items (#905).
                    val pictures = rows.filterIsInstance<TimelineRow.Message>().mapNotNull { (it.message.body as? MessageBody.Image)?.image?.media }
                    viewing = Viewer(pictures.ifEmpty { listOf(media) }, pictures.indexOfFirst { it.key() == media.key() }.coerceAtLeast(0))
                },
                onGallery = { gallery, index ->
                    val pictures = gallery.items.filter { it.kind == GalleryItemKind.IMAGE }.map { it.media }
                    val tapped = gallery.items.getOrNull(index)?.media
                    viewing = Viewer(pictures.ifEmpty { listOfNotNull(tapped) }, pictures.indexOfFirst { tapped != null && it.key() == tapped.key() }.coerceAtLeast(0))
                },
                onFile = { media, name -> scope.launch { context.open(media, name)?.let { model.fail(it) } } },
                onFull = { app.openPage(dev.morpheus.app.PageRequest("full-message", room.id, message = it)) },
                onLearnMore = { app.openSecurity() },
                isDm = isDm,
                onPull = { if (boxEmpty) pulled = true },
                panelUp = emojiPanel,
                // Starting to scroll towards older messages puts the keyboard away, for more of the conversation (#526); a draft stays, and the button row stays hidden while it does (#550).
                onScrollOlder = { pulled = false; emojiPanel = false; dev.morpheus.app.AppState.olderScrolls++; androidx.core.view.ViewCompat.getWindowInsetsController(scrollView)?.hide(androidx.core.view.WindowInsetsCompat.Type.ime()); scrollKeyboard?.hide() },
                listTag = if (threadRoot == null) "timeline" else "thread-timeline",
                bottomInset = with(roomDensity) { restPx.toDp() } + Space.sm - 2.dp,
                // The jump-to-present button floats above the whole composer, as it did when the timeline ended there (#865).
                controlsInset = with(roomDensity) { (roomBottom - dockTop).toDp() } + Space.sm,
            )
            }
            // Behind the composer and the chips under it the composer's area has a background of its own: the page's colour,
            // solid, as every search bar's area (the Settings search pill's, #891) — from the same 8 dp above the field that the
            // field has below it (above the chips, or the navigation bar when they are away) down to the screen's bottom edge,
            // and 8 dp above a reply or edit strip when one is open, so the strip sits inside it with equal gaps (#915).
            // The messages stop at its top; nothing of them shows through behind the field or the chips (#913, before it the
            // lower half of the floating composer was backed and a short band faded the messages out, #877).
            val page = MaterialTheme.colorScheme.surface
            // (The composer floats over the timeline (#865) — the timeline still runs on behind it — and the band is measured from
            // the pill itself, so it follows a growing box, a banner and the keyboard.)
            Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth().onGloballyPositioned { dockTop = it.positionInRoot().y }.drawBehind {
                // (The 8 dp above the field is over the timeline, above this column's own top: drawing there is not clipped — nothing
                // clips the room's content — and it is what puts the field on the same background as a search bar's pill.)
                if (dockTop <= 0f || pillTop <= 0f) return@drawBehind
                // The whole composer block (a reply or edit strip, the field, the chips) sits inside the background (#913, #915): its top
                // edge is 8 dp above the topmost of them. Nobody typing adds no room above it (#941).
                val blockTop = if (topAbove > 0f) topAbove else if (barsTop.isNaN()) pillTop else minOf(pillTop, barsTop)
                val top = blockTop - dockTop - Space.sm.toPx()
                drawRect(page, androidx.compose.ui.geometry.Offset(0f, top), androidx.compose.ui.geometry.Size(size.width, size.height - top))
            }.padding(bottom = inner.calculateBottomPadding())) {
            // The typing line takes a line of its own at the top of the composer block, inside the background, and the timeline rests
            // above it (#941: it was drawn over the newest message). With nobody typing the slot is one pixel high (a node with no
            // size has no place on screen for the tests to read) and the padding above the field stays the 8 dp of #913.
            Box(Modifier.fillMaxWidth().testTag("typing-slot").layout { measurable, constraints ->
                val placeable = measurable.measure(constraints.copy(minHeight = 0, maxHeight = androidx.compose.ui.unit.Constraints.Infinity))
                val slotHeight = maxOf((placeable.height * typingAmount.value).let { kotlin.math.round(it).toInt() }, 1)
                layout(placeable.width, slotHeight) { placeable.place(0, slotHeight - placeable.height) }
            }) {
                val typing = typingLine ?: lastTyping
                if (typingNow || typingAmount.value > 0f) {
                    Surface(
                        Modifier.onSizeChanged { if (it.height > 0) typingHeight = it.height.toFloat() }.graphicsLayer { alpha = typingAmount.value }.padding(start = 16.dp, end = 16.dp, bottom = 4.dp),
                        shape = androidx.compose.foundation.shape.CircleShape,
                        color = MaterialTheme.colorScheme.surfaceContainerHigh,
                    ) {
                        Text(typing, Modifier.padding(horizontal = 12.dp, vertical = 2.dp).testTag("typing-line"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall, maxLines = 1)
                    }
                }
            }
            Column(Modifier.fillMaxWidth().onGloballyPositioned {
                barsTop = if (it.size.height > 0) it.positionInRoot().y else Float.NaN
                barsHeight = it.size.height.toFloat()
            }) {
            replyingTo?.let { reply ->
                ComposerBanner(dev.morpheus.app.R.drawable.ic_ms_reply, "reply-bar", t("Cancel reply"), "reply-cancel", { model.replyTo(null) }) {
                    if (!isDm) {
                        Avatar(reply.senderAvatar, reply.senderName ?: "", 16.dp, Modifier.testTag("reply-bar-avatar"), key = reply.senderAvatarKey, userId = reply.senderId)
                        // The name keeps its size and may ellipsize itself: the quoted text, which takes what is left, can never push the close off the bar (#833).
                        Text("${reply.senderName}: ", Modifier.testTag("reply-bar-name").widthIn(max = 120.dp), maxLines = 1, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    }
                    Text(summary(reply.body), Modifier.testTag("reply-banner").weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                }
            }
            editing?.let {
                ComposerBanner(dev.morpheus.app.R.drawable.ic_ms_edit, "edit-bar", t("Cancel editing"), "edit-cancel", { model.edit(null) }) {
                    Text(t("Editing your message"), Modifier.testTag("edit-banner").weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                }
            }
            }
            // Messages that did not go stay here, to send again or drop (the text is not lost with the composer).
            val unsent by model.failed.collectAsState()
            for (item in unsent) {
                SurfaceRow(Modifier.fadeInOnce().fillMaxWidth().padding(start = Space.lg).testTag("send-failed"), color = MaterialTheme.colorScheme.surfaceContainerHigh, verticalAlignment = Alignment.CenterVertically, fill = false) {
                    Column(Modifier.weight(1f)) {
                        Text(t("Not sent: %{text}", "text" to (item.text ?: t("a change"))), Modifier.testTag("send-failed-text"), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Text(item.reason, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    TextButton({ model.retry(item.id) }, Modifier.testTag("send-retry")) { Text(t("Retry")) }
                    TextButton({ model.discard(item.id) }, Modifier.testTag("send-discard")) { Text(t("Discard")) }
                }
            }
            // The floating call window (#528) keeps above this, the composer.
            KeepClear("composer")
            // What the person asked for and could not have is said in the app's toast (#1005), in words: never a line drawn over the messages.
            val problem by model.error.collectAsState()
            LaunchedEffect(problem) { problem?.let { Toasts.say(it, "room-error", long = true) } }
            if (selection.active) SelectionBar(selection, rows.filterIsInstance<TimelineRow.Message>().map { it.message })
            ComposerDock {
            Composer(
                model, room.id + "|" + (threadRoot ?: ""), editing, composerFocus, title = title, dm = isDm, encrypted = encrypted, room = listed, server = serverOfRoom,
                // (A chat that is leaving keeps its buttons as they were: the focus going with the keyboard must not bring
                // the row back and move the composer while the chat slides away, #835.)
                panel = emojiPanel, onPanel = { emojiPanel = it },
                onComposing = { if (!app.slide.leaving) { composing = it; pulled = false } }, onEmpty = { boxEmpty = it }, onAttach = { picker.launch("*/*") },
                staged = staged, onUnstage = { gone -> staged = staged.filterNot { it.id == gone.id } },
                onToggleSpoiler = { file ->
                    val updated = !file.spoiler
                    staged = staged.map { if (it.id == file.id) Staged(it.id, it.name, it.mime, it.bytes, updated) else it }
                },
                onReceive = stage,
                onFieldTop = { pillTop = it },
            ) { text ->
                // Several pictures or clips go as ONE gallery message (#905), with the typed text as its caption; the text is
                // not a message of its own then. A single file, or the text alone, goes on its own as before.
                val gallery = editing == null && uniffi.morpheus_ffi.filesMakeGallery(staged.map { it.mime }, staged.map { it.spoiler })
                if (text.isNotEmpty() && !gallery) model.send(text)
                if (editing == null) {
                    if (gallery) model.sendGallery(text, staged)
                    else for (file in staged) {
                        val fileName = if (file.spoiler && !file.name.startsWith("SPOILER_")) "SPOILER_${file.name}" else file.name
                        model.sendFile(fileName, file.mime, file.bytes)
                    }
                    staged = emptyList()
                }
            }
            if (threadRoot == null) {
                val inThis = app.calls.snapshot.collectAsState().value?.roomId == room.id
                ChatActions(
                    visible = !composing || pulled, encrypted = encrypted,
                    onCall = { if (inThis) app.calls.show(true) else app.startCall(room.id, title) },
                    onSearch = { searching = true },
                    // A page over the chat takes the keyboard's room with it: the box lets go of the focus and the keyboard goes,
                    // as it did when a page replaced the chat (#912). Search is the one that brings it up for its own field.
                    onPins = {
                        scrollFocus.clearFocus()
                        scrollKeyboard?.hide()
                        app.openPage(dev.morpheus.app.PageRequest("pinned", room.id))
                    },
                    onInfo = {
                        scrollFocus.clearFocus()
                        scrollKeyboard?.hide()
                        info = true
                    },
                )
            }
            }
        } } } }
        }
        // A chip's page over the chat, swiped away like any pushed screen: the chat stays composed and drawn under it (#912).
        if (searching) SwipeBack(Modifier.fillMaxSize()) { SearchPanel(model) { id ->
            searching = false
            if (id.isNotEmpty()) model.jumpTo(id)
        } }
        else if (info) SwipeBack(Modifier.fillMaxSize()) { RoomInfo(app, model, room, title) { info = false } }
        viewing?.let { shown ->
            PictureViewer(shown.pictures, shown.start) { viewing = null }
        }
    }
}

private fun summary(body: MessageBody): String = when (body) {
    is MessageBody.Text -> body.text
    is MessageBody.Notice -> body.text
    is MessageBody.Emote -> body.text
    is MessageBody.Image -> body.image.caption
    is MessageBody.Gallery -> body.gallery.caption.ifEmpty { t("Pictures") }
    is MessageBody.File -> body.file.name
    is MessageBody.Other -> body.summary
}

@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun Timeline(
    model: RoomModel,
    rows: List<TimelineRow>,
    onActions: (MessageItem, Boolean) -> Unit,
    onThread: (String) -> Unit,
    onImage: (MediaHandle) -> Unit,
    onGallery: (GalleryBody, Int) -> Unit,
    onFile: (MediaHandle, String) -> Unit,
    onFull: (MessageItem) -> Unit,
    onLearnMore: () -> Unit,
    onPull: () -> Unit,
    isDm: Boolean,
    modifier: Modifier = Modifier,
    // Chat bubbles (#894): each message in its own Material 3 bubble, yours on the right; off is today's layout.
    bubbles: Boolean = false,
    onScrollOlder: () -> Unit = {},
    // The emoji panel is up in the keyboard's place: it is the room a scroll gives back, like the keyboard's (#890).
    panelUp: Boolean = false,
    // A long-press sheet is up over the chat: its own window takes the keyboard away, and replying from it brings it back (#933).
    sheetOpen: Boolean = false,
    listTag: String = "timeline",
    // The room's floating composer, from the pill's top or the bar above it down to the bottom: the list rests it above (#865).
    bottomInset: androidx.compose.ui.unit.Dp = Space.md,
    // Where the jump-to-present button rests (clear of the floating composer), from the room's bottom (#865).
    controlsInset: androidx.compose.ui.unit.Dp = Space.sm,
) {
    val state = rememberLazyListState()
    // The debug bridge samples this list's position every 10 ms (#864); nothing else reads the entry.
    DisposableEffect(state, listTag) {
        dev.morpheus.app.AppState.timelineScrolls[listTag] = state
        onDispose { if (dev.morpheus.app.AppState.timelineScrolls[listTag] === state) dev.morpheus.app.AppState.timelineScrolls.remove(listTag) }
    }
    // When a scroll towards older messages puts the keyboard away (#849), the timeline keeps the space the keyboard took as
    // scrollable bottom padding, so the messages on screen stay where they are. The list reports how far it has been scrolled
    // towards older messages since then; once that is the space's own height, the space has been scrolled out of view below
    // the newest message and is given back: dropping the padding and moving the scroll position by the same amount in one
    // frame moves nothing on screen, and the list ends at the newest message again, so the empty space can never be scrolled
    // back onto. Back at the newest without having scrolled that far, it folds away instead.
    val densityObj = androidx.compose.ui.platform.LocalDensity.current
    val imePx = (androidx.compose.foundation.layout.WindowInsets.ime.getBottom(densityObj) -
        androidx.compose.foundation.layout.WindowInsets.systemBars.union(androidx.compose.foundation.layout.WindowInsets.displayCutout).getBottom(densityObj)).coerceAtLeast(0)
    // The keyboard or the emoji panel covers the bottom: what a scroll towards older messages puts away and keeps the room of (#849, #890).
    val coverPx = if (panelUp) maxOf(imePx, 1) else imePx
    val currentImePx by androidx.compose.runtime.rememberUpdatedState(coverPx)
    val imeSpace = remember { KeyboardSpaceHolder() }
    // The sheet takes the keyboard away and the reply from it brings it back (#933). Scrolled away from the newest, keep the
    // keyboard's space for that cycle as #906 does for a scroll that hides it, so neither its going nor the reply strip opening
    // moves a row already drawn. (At the newest end the keyboard's room may come and go with the list following it.)
    LaunchedEffect(sheetOpen) {
        if (!sheetOpen || imeSpace.keeping || currentImePx <= 0) return@LaunchedEffect
        if (state.firstVisibleItemIndex == 0 && state.firstVisibleItemScrollOffset == 0) return@LaunchedEffect
        imeSpace.anchorHeight = imeSpace.lastHeight
        imeSpace.anchorInsetPx = imeSpace.lastInsetPx
        imeSpace.takenPx = 0
        imeSpace.sawGone = false
        imeSpace.keeping = true
    }
    // The start of a scroll towards older messages (the first item of this bottom-up list moves away from the newest), once per gesture.
    val older by androidx.compose.runtime.rememberUpdatedState(onScrollOlder)
    LaunchedEffect(state) {
        var from = -1L
        var fired = false
        androidx.compose.runtime.snapshotFlow { Triple(state.isScrollInProgress, state.firstVisibleItemIndex, state.firstVisibleItemScrollOffset) }.collect { (going, i, o) ->
            val pos = i.toLong() * 100_000 + o
            // A scroll that is over starts the count of what the next one moves towards older messages afresh, unless a space is being kept (#906).
            if (!going) { from = -1L; fired = false; if (!imeSpace.keeping) imeSpace.scrolledOlderPx = 0f }
            else if (from < 0) from = pos
            else if (!fired && pos - from > 20) {
                fired = true
                // A scroll with the keyboard up puts it away, and the room it takes becomes padding under the newest message
                // so nothing on screen moves: measured from the height the timeline has with the keyboard up, from here.
                if (currentImePx > 0) {
                    imeSpace.anchorHeight = imeSpace.lastHeight
                    imeSpace.anchorInsetPx = imeSpace.lastInsetPx
                    imeSpace.takenPx = 0
                    imeSpace.sawGone = false
                    imeSpace.keeping = true
                }
                older()
            }
        }
    }
    LaunchedEffect(state) {
        androidx.compose.runtime.snapshotFlow {
            listOf(
                if (state.isScrollInProgress) 1 else 0,
                state.firstVisibleItemIndex,
                state.firstVisibleItemScrollOffset,
                currentImePx,
                imeSpace.resetTick,
            )
        }.collect { v ->
            if (!imeSpace.keeping) return@collect
            val space = imeSpace.extraBottomPx
            val wasGone = imeSpace.sawGone
            if (currentImePx == 0) imeSpace.sawGone = true
            when {
                // What the finger has scrolled towards older messages since it touched down is taken off the kept space (#906): the
                // space under the newest message only ever shrinks, until the keyboard is up again. The scroll position moves back by the
                // same amount in the same frame, so nothing on screen moves, and scrolling back towards the newest has nothing left to
                // come back onto: the space never grows, and there is no fold-away animation to spring back.
                space > 0 && imeSpace.scrolledOlderPx >= 1f -> {
                    val taken = minOf(space, imeSpace.scrolledOlderPx.toInt())
                    imeSpace.scrolledOlderPx -= taken
                    imeSpace.takenPx += taken
                    imeSpace.extraBottomPx = space - taken
                    imeSpace.resetTick++
                    state.dispatchRawDelta(-taken.toFloat())
                }
                // The keyboard is gone and nothing is left to keep.
                space == 0 && wasGone -> {
                    imeSpace.keeping = false
                    imeSpace.takenPx = 0
                    imeSpace.scrolledOlderPx = 0f
                }
            }
        }
    }
    // A pull down at the newest message (the finger moving down while the list rests at the bottom) brings the button row back (#502).
    val pull by androidx.compose.runtime.rememberUpdatedState(onPull)
    val pullDown = remember(state) {
        object : androidx.compose.ui.input.nestedscroll.NestedScrollConnection {
            override fun onPreScroll(available: androidx.compose.ui.geometry.Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): androidx.compose.ui.geometry.Offset {
                if (available.y > 0f && state.firstVisibleItemIndex == 0 && state.firstVisibleItemScrollOffset == 0 && !imeSpace.keeping && currentImePx == 0) pull()
                return androidx.compose.ui.geometry.Offset.Zero
            }
            // How far the list itself has been scrolled towards older messages since the keyboard's space was kept (#849):
            // it is out of view once that is the space's own height.
            override fun onPostScroll(consumed: androidx.compose.ui.geometry.Offset, available: androidx.compose.ui.geometry.Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): androidx.compose.ui.geometry.Offset {
                // From the finger's first move with the keyboard up, so what it scrolled before the keyboard went counts too (#906).
                if ((imeSpace.keeping || currentImePx > 0) && consumed.y != 0f) imeSpace.scrolledOlderPx = maxOf(0f, imeSpace.scrolledOlderPx + consumed.y)
                return androidx.compose.ui.geometry.Offset.Zero
            }
        }
    }
    // Newest first: the list is laid out from the bottom.
    val newKeeper = remember { NewKeeper() }
    val keeperTick = newKeeper.tick.intValue
    val items = remember(rows, keeperTick) { newKeeper.merge(rows).asReversed() }
    LaunchedEffect(items) { if (newKeeper.leaving) { kotlinx.coroutines.delay(260); newKeeper.drop() } }
    // #1029: rows glide to their new places when the rows change at the newest end or in place; never for prepended history and never for the keyboard or a scroll.
    val moveGate = remember { MoveGate() }
    androidx.compose.runtime.SideEffect { moveGate.observe(items.lastOrNull()?.let { rowKey(it) }, items, state.firstVisibleItemIndex <= 1 && !state.isScrollInProgress) }
    LaunchedEffect(items) { kotlinx.coroutines.delay(400); moveGate.disarm() }
    // The newest message of a list resting at the bottom may grow and push the timeline up; every other row stays as drawn (#904).
    val newestKey = (items.firstOrNull() as? TimelineRow.Message)?.message?.key
    // #1029: a message that arrives after the room was first drawn fades in (alpha only: no wrapper, nothing moves); what was there at the start or comes with older pages does not.
    var baselineKey by remember { mutableStateOf<String?>(null) }
    if (baselineKey == null && newestKey != null) baselineKey = newestKey
    val atNewest by remember { derivedStateOf { state.firstVisibleItemIndex == 0 } }
    val atStart = rows.any { it is TimelineRow.Start }
    val sayHi = remember(rows, isDm) { uniffi.morpheus_ffi.sayHiOffered(isDm, atStart, rows.filterIsInstance<TimelineRow.Message>().map { it.message.isEvent }) }
    val nearTop by remember {
        derivedStateOf {
            val last = state.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0
            last >= state.layoutInfo.totalItemsCount - 6
        }
    }
    // Asked again when a request ends: the page that arrived may not have been
    // the last, and a request made while one was out was ignored.
    val loading by model.loadingOlder.collectAsState()
    LaunchedEffect(nearTop, items.size, atStart, loading) { if (nearTop && !atStart && !loading) model.loadOlder() }
    // The skeleton stays until the older rows are in the list, not only until the request ends: the rows arrive a moment after it, and a list at
    // its far end that lost the skeleton first would shift under the reader (#501).
    var askedAt by remember { androidx.compose.runtime.mutableIntStateOf(-1) }
    LaunchedEffect(loading) { if (loading) askedAt = rows.size else { kotlinx.coroutines.delay(400); askedAt = -1 } }
    val waitingForOlder = (loading || (askedAt >= 0 && rows.size == askedAt)) && !atStart && rows.isNotEmpty()
    // The list stays pinned to the newest message while the person is at the bottom (#537): a message sent or received (the list anchors on what was in
    // view, so a new row would land below it), the composer, the button row or the keyboard changing height, a row growing. A drag or fling away from the
    // bottom unpins it; coming back to the bottom pins it again.
    var userScrolling by remember { mutableStateOf(false) }
    var pinned by remember { mutableStateOf(true) }
    // The room the floating composer and the bars above it take below the newest message. At the newest end it is taken at once:
    // a list following the bottom is pushed up by it (AGENTS.md section 4's exception). Scrolled up, taking new room would move
    // every message already drawn, so the padding holds where it was and the room is taken again at the newest end: the growth
    // goes off the bottom without a row moving (#766).
    val followingBottom by remember { derivedStateOf { state.firstVisibleItemIndex == 0 && state.firstVisibleItemScrollOffset == 0 } }
    var newestInset by remember { mutableStateOf(bottomInset) }
    if (followingBottom) newestInset = bottomInset
    val listInset = if (followingBottom) bottomInset else newestInset
    // The composer's growth (a reply strip opening, a longer box) changes the room the list keeps under the newest message
    // (#915, #865). At the newest end that push follows the composer; scrolled up the list's own bottom inset stays where it
    // was (#766), so the drawn rows do not move (AGENTS.md section 4).
    LaunchedEffect(state) {
        var sawGoing = false
        launch { state.interactionSource.interactions.collect { if (it is androidx.compose.foundation.interaction.DragInteraction.Start) { userScrolling = true; sawGoing = false } } }
        androidx.compose.runtime.snapshotFlow { state.isScrollInProgress }.collect { going -> if (going) sawGoing = true else if (sawGoing) userScrolling = false }
    }
    LaunchedEffect(state) {
        var lastTotal = state.layoutInfo.totalItemsCount
        androidx.compose.runtime.snapshotFlow { listOf(state.firstVisibleItemIndex, state.firstVisibleItemScrollOffset, state.layoutInfo.viewportSize.height, state.layoutInfo.totalItemsCount, if (userScrolling) 1 else 0) }.collect { v ->
            val atBottom = state.firstVisibleItemIndex == 0 && state.firstVisibleItemScrollOffset == 0
            // While the keyboard's space is kept the list is away from the newest on purpose: it is not pulled back (#849).
            if (atBottom) pinned = true else if (userScrolling || imeSpace.keeping) pinned = false else if (pinned) {
                // #1029: rows that came in at the newest end pull the list back to it by gliding, not in one frame; any other pull back snaps.
                if (v[3] > lastTotal && state.firstVisibleItemIndex in 1..3) state.animateScrollToItem(0) else state.scrollToItem(0)
            }
            lastTotal = v[3]

        }
    }
    // What the last run kept (#313) is drawn first and the live rows replace it: the list anchors on the message that
    // was in view, so the first live rows would leave a person who was at the newest looking at old messages. Go back to
    // the newest once, unless they have scrolled since.
    val live by model.live.collectAsState()
    var touched by remember { mutableStateOf(false) }
    LaunchedEffect(state) { state.interactionSource.interactions.collect { if (it is androidx.compose.foundation.interaction.DragInteraction.Start) touched = true } }
    LaunchedEffect(live) { if (live && !touched) state.scrollToItem(0) }

    // A search result to go to: scroll to it once it is in the list, and light it a moment.
    val jump by model.jump.collectAsState()
    val lit by model.highlight.collectAsState()
    LaunchedEffect(jump, items) {
        val target = jump ?: return@LaunchedEffect
        val at = items.indexOfFirst { it is TimelineRow.Message && it.message.eventId == target }
        if (at >= 0) {
            pinned = false
            state.animateScrollToItem(at)
            model.highlight(target)
            model.clearJump()
        }
    }
    // The light goes out two seconds after it came on, whatever the list does meanwhile (a new row restarts the jump effect above).
    LaunchedEffect(lit) { if (lit != null) { kotlinx.coroutines.delay(2000); model.highlight(null) } }
    // People you ignore are folded into a line that shows the message when tapped.
    val ignored by People.ignored.collectAsState()
    var revealed by remember { mutableStateOf(setOf<String>()) }
    val dividerAt = items.indexOfFirst { it is TimelineRow.New }
    // Once the history is exhausted (not while older messages load) the oldest item can come down to the middle of the screen: half the list's
    // height of extra room above it, less the start row and half a line, so the oldest message is at the middle (#892). The newest end stays at the composer.
    // While older messages load the oldest loaded message may be pulled down just the same (#931): the room above it is there before the page lands,
    // and the page lands above it, out of view, so nothing drawn moves. At the room's start the room above the first message only ever shrinks (#931):
    // scrolling back towards the newest takes it off a cap, and dragging down again cannot bring it back.
    // The room is also kept for as long as it is on screen (#944): the oldest loaded message pulled down below the top edge. A page that lands with
    // nothing to draw (events the timeline hides) leaves nothing to fill the room, and taking it away then would shift every message on screen by
    // the room it held while the finger is up. It goes when the oldest message is back at the top edge or off screen, where taking it away moves nothing.
    val roomInUse by remember {
        derivedStateOf {
            val info = state.layoutInfo
            val oldest = info.visibleItemsInfo.lastOrNull() ?: return@derivedStateOf false
            oldest.index == info.totalItemsCount - 1 && info.viewportSize.height - (oldest.offset + oldest.size) > with(densityObj) { Space.sm.toPx() } + 1f
        }
    }
    val roomAbove by androidx.compose.runtime.rememberUpdatedState(atStart || waitingForOlder || roomInUse)
    val atStartNow by androidx.compose.runtime.rememberUpdatedState(atStart && !waitingForOlder)
    val topRoom = remember { TopRoomHolder() }
    val listPadding = remember(densityObj, imeSpace, listInset) {
        object : PaddingValues {
            override fun calculateLeftPadding(layoutDirection: androidx.compose.ui.unit.LayoutDirection) = 0.dp
            override fun calculateTopPadding(): androidx.compose.ui.unit.Dp {
                if (!roomAbove) return Space.sm
                val full = with(densityObj) { (imeSpace.lastHeight / 2f).toDp() - 64.dp }.coerceAtLeast(0.dp)
                val cap = topRoom.capPx
                return Space.sm + if (cap >= 0) minOf(full, with(densityObj) { cap.toDp() }) else full
            }
            override fun calculateRightPadding(layoutDirection: androidx.compose.ui.unit.LayoutDirection) = 0.dp
            override fun calculateBottomPadding(): androidx.compose.ui.unit.Dp {
                return listInset + with(densityObj) { (imeSpace.extraBottomPx + (imeSpace.resetTick and 0)).toDp() }
            }
        }
    }
    Box(modifier.layout { measurable, constraints ->
        // The room above the keyboard shrinking while scrolled away from the newest end moves no message (#943): the list rests on its
        // bottom edge, so it would carry every row up with the edge. The shrink is seen here, in the very layout pass that draws it, and
        // the scroll position takes the same amount back before the list is measured: the keyboard just covers more. At the newest end
        // the list follows the keyboard as before, and a scroll's own kept space (#906) does its own work.
        val shrink = imeSpace.lastHeight - constraints.maxHeight
        if (shrink > 0 && imeSpace.lastHeight > 0 && !imeSpace.keeping && (state.firstVisibleItemIndex > 0 || state.firstVisibleItemScrollOffset > 0)) state.takeBack(shrink)
        imeSpace.lastHeight = constraints.maxHeight
        // The keyboard's room is the height the timeline has gained since the scroll began, from the height it had with the
        // keyboard up, less the inset under the floating composer that the system bars take back (#865): only what is left
        // over moves the newest message's rest, so with it kept as padding the messages on screen stay exactly put.
        val insetPx = with(densityObj) { listInset.toPx() }
        imeSpace.lastInsetPx = insetPx
        val space = if (imeSpace.keeping) {
            (constraints.maxHeight - imeSpace.anchorHeight - (insetPx - imeSpace.anchorInsetPx).toInt() - imeSpace.takenPx).coerceAtLeast(0)
        } else 0
        if (space != imeSpace.extraBottomPx) { imeSpace.extraBottomPx = space; imeSpace.resetTick++ }
        val placeable = measurable.measure(constraints)
        layout(placeable.width, placeable.height) { placeable.place(0, 0) }
    }) {
    // Nothing yet: placeholders where the messages will be.
    if (rows.isEmpty()) Column(Modifier.align(Alignment.BottomStart).padding(bottom = Space.lg)) { SkeletonRows(7) }
    LazyColumn(
        Modifier.stretch(state).fillMaxSize().nestedScroll(pullDown).onGloballyPositioned { topRoom.listTop = it.positionInRoot().y }.testTag(listTag),
        state = state,
        reverseLayout = true,
        contentPadding = listPadding,
    ) {
        items(items, key = { rowKey(it) }) { row ->
            // #1029: a row moves to its new place (a message arrived, a pill or an edit changed a height) over short-4 instead of jumping, and a row that leaves
            // (a deleted message, the NEW divider after a send) fades out; the NEW divider fades in. Prepended history never animates (the gate is shut for it).
            Box(Modifier.animateItem(fadeInSpec = if (row is TimelineRow.New) androidx.compose.animation.core.tween(Motion.Short4) else null, placementSpec = moveGate, fadeOutSpec = androidx.compose.animation.core.tween(Motion.Short3))) {
            when (row) {
                is TimelineRow.Message -> if (row.message.senderId in ignored && row.message.key !in revealed) {
                    Surface(onClick = { revealed = revealed + row.message.key }, modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).testTag("ignored-fold"), color = Color.Transparent) {
                        Text(
                            t("Ignored message · Show"),
                            color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                } else {
                    // #924: a row drawn with its name header keeps it while it is on screen. An older page landing above the oldest loaded message can
                    // make it a continuation of the new rows above it; without this the header would vanish and the row shrink under the reader's eye.
                    // #922: the header a row was drawn with is remembered for the run, not only for this composition: a chat drawn again (a peek
                    // under the finger, a swipe back in after a tap and back) draws its rows exactly as they rested, headers and all, so nothing
                    // in it moves as its pane comes in.
                    var drawnHeader by remember { mutableStateOf(row.message.showHeader || DrawnHeaders.has(row.message.eventId ?: row.message.key)) }
                    if (row.message.showHeader) { drawnHeader = true; DrawnHeaders.add(row.message.eventId ?: row.message.key) }
                    val shown = if (drawnHeader && !row.message.showHeader) row.message.copy(showHeader = true) else row.message
                    MessageRow(shown, model, onActions, onThread, onImage, onGallery, onFile, onFull, onLearnMore, isDm, bubbles = bubbles, highlighted = lit != null && lit == row.message.eventId, newest = atNewest && row.message.key == newestKey, arrives = baselineKey != null && row.message.key == newestKey && newestKey != baselineKey)
                }
                is TimelineRow.Date -> Row(
                    Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.md),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Space.md),
                ) {
                    HorizontalDivider(Modifier.weight(1f), color = MaterialTheme.colorScheme.outlineVariant)
                    Text(dayLabel(row.timestampMs.toLong(), rememberNow()), Modifier.testTag("date-divider"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold))
                    HorizontalDivider(Modifier.weight(1f), color = MaterialTheme.colorScheme.outlineVariant)
                }
                TimelineRow.Start -> Column(Modifier.onGloballyPositioned { c ->
                    // The room above the first message only shrinks (#931): what is left of it is the most the next drag may bring back.
                    if (atStartNow) {
                        val gap = c.positionInRoot().y - topRoom.listTop - with(densityObj) { Space.sm.toPx() }
                        val before = topRoom.lastGap
                        topRoom.lastGap = gap
                        if (before != null && gap < before - 0.5f) topRoom.capPx = minOf(if (topRoom.capPx >= 0) topRoom.capPx else Int.MAX_VALUE, gap.coerceAtLeast(0f).toInt())
                    }
                }.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(Space.md)) {
                    // No words here: the list's native stretch says it is the start (#524). A 1 dp marker is what the tests look for.
                    // Out of the list (scrolled away), the room above the start is all there again for the next time it is pulled into view.
                    DisposableEffect(Unit) { onDispose { topRoom.capPx = -1; topRoom.lastGap = null } }
                    Spacer(Modifier.height(1.dp).testTag("timeline-start"))
                    // An empty direct message offers a greeting (#421).
                    if (sayHi) {
                        androidx.compose.material3.FilledTonalButton({ model.send(uniffi.morpheus_ffi.sayHiGreeting()) }, Modifier.testTag("say-hi")) { Text(t("Say hi! 👋")) }
                    }
                }
                // #918: the red line runs across the timeline with the NEW badge centred on it, as the date dividers' label is.
                TimelineRow.New -> {
                // #1029: the divider that leaves (a send, a read) stays 200 ms more, fading out, instead of dropping out of the list in one frame.
                val gone = remember { androidx.compose.animation.core.Animatable(1f) }
                LaunchedEffect(newKeeper.leaving) { if (newKeeper.leaving) gone.animateTo(0f, androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.StandardAccelerate)) }
                Row(
                    Modifier.graphicsLayer { alpha = gone.value }.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.sm).testTag("new-divider"),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Space.md),
                ) {
                    HorizontalDivider(Modifier.weight(1f).testTag("new-line"), color = MaterialTheme.colorScheme.error)
                    Surface(color = MaterialTheme.colorScheme.error, shape = androidx.compose.foundation.shape.RoundedCornerShape(Radius.xs)) {
                        Text(
                            t("NEW"),
                            Modifier.padding(horizontal = Space.sm, vertical = 1.dp).testTag("new-pill"),
                            color = onColour(MaterialTheme.colorScheme.error),
                            style = MaterialTheme.typography.labelSmall,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                    HorizontalDivider(Modifier.weight(1f).testTag("new-line"), color = MaterialTheme.colorScheme.error)
                }
                }
            }
            }
        }
        // Older messages on their way (#501): skeleton rows above the oldest, so scrolling up never meets a blank edge. They are the last item of
        // this bottom-up list, past the one the list is anchored on (#470), so their coming and going moves nothing the person is reading.
        // The item keeps its height while no page is awaited, drawn invisible (#944): taking it away would shorten the list by its height, and a
        // list resting at its far end (pulled past the oldest message) would shift every message by that much with no finger on it.
        if (waitingForOlder || (!atStart && rows.isNotEmpty())) item(key = "older-skeleton") {
            Box(Modifier.padding(vertical = Space.md).graphicsLayer { alpha = if (waitingForOlder) 1f else 0f }.testTag(if (waitingForOlder) "older-skeleton" else "older-room")) { SkeletonRows(3) }
        }
    }
    // Scrolled away from the newest messages: a way back down (#414), and the only time the handle shows (#555).
    val density = androidx.compose.ui.platform.LocalDensity.current.density
    val away by remember { derivedStateOf { uniffi.morpheus_ffi.awayFromPresent(state.firstVisibleItemIndex.toUInt(), state.firstVisibleItemScrollOffset / density) } }
    // A long history has a handle on its right edge with the date under it (#493).
    val dateAt = remember(items) { items.indices.filter { items[it] is TimelineRow.Date } }
    val clock = rememberNow()
    FastScroll(state, items.size, away, { i -> dateAt.firstOrNull { it >= i }?.let { dayLabel((items[it] as TimelineRow.Date).timestampMs.toLong(), clock) } }, Modifier.padding(bottom = controlsInset))
    // (The scope lives outside the button: the button goes while the scroll is still on its way.)
    val jumpScope = androidx.compose.runtime.rememberCoroutineScope()
    // How many messages came in while the reader was up in the history: the badge on the button.
    val messageCount = items.count { it is TimelineRow.Message }
    val unreadBelow by remember(items, dividerAt) { derivedStateOf { if (dividerAt < 0) 0 else items.withIndex().count { (i, row) -> row is TimelineRow.Message && i < minOf(state.firstVisibleItemIndex, dividerAt) } } }
    var countWhenAway by remember { mutableIntStateOf(messageCount) }
    LaunchedEffect(away) { if (away) countWhenAway = messageCount }
    // It fades and scales in and fades out (#1029), on the Material 3 motion tokens; it is drawn at its place from the first frame.
    androidx.compose.animation.AnimatedVisibility(
        visible = away,
        modifier = Modifier.align(Alignment.BottomEnd).padding(end = Space.sm, bottom = controlsInset),
        enter = androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(Motion.Short4, easing = Motion.EmphasizedDecelerate)) +
            androidx.compose.animation.slideInVertically(androidx.compose.animation.core.tween(Motion.Short4, easing = Motion.EmphasizedDecelerate)) { it / 2 },
        exit = androidx.compose.animation.fadeOut(androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.StandardAccelerate)) +
            androidx.compose.animation.slideOutVertically(androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.StandardAccelerate)) { it / 2 },
    ) {
        val scope = jumpScope
        // The unread messages below what is on the screen: those newer than the NEW divider, or what came in while the reader was up here (#556).
        val fresh = if (dividerAt >= 0) unreadBelow else (messageCount - countWhenAway).coerceAtLeast(0)
        // A round button the same size and horizontal inset as the send button (#848), above the composer; a count of what is new below on its corner.
        androidx.compose.material3.BadgedBox(
            { if (fresh > 0) androidx.compose.material3.Badge { Text(if (fresh > 99) "99+" else fresh.toString(), Modifier.testTag("jump-present-count")) } },
        ) {
            androidx.compose.material3.SmallFloatingActionButton(
                { scope.launch { state.jumpToPresent(density) } },
                Modifier.size(Size.target).semantics { contentDescription = t("Jump to present") }.testTag("jump-present"),
                shape = androidx.compose.foundation.shape.CircleShape,
            ) { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_down, size = 24.dp) }
        }
    }
    }
}

/**
 * #864: to the newest message in one motion. A long way up, Compose's animateScrollToItem animates in bursts of at most
 * 2500 dp and teleports 100 rows at a time, which reads as a pause halfway and then a jump to another part of the
 * history. Snap to a couple of screens above the newest first, then animate the rest: one motion, well inside the
 * distance the framework animates in a single run.
 */
private suspend fun androidx.compose.foundation.lazy.LazyListState.jumpToPresent(density: Float) {
    val visible = layoutInfo.visibleItemsInfo
    // The distance to the newest in px, as Compose's own animateScrollToItem estimates it: the rows in view say how tall a row is.
    val average = if (visible.isEmpty()) 0 else visible.sumOf { it.size } / visible.size
    if (average <= 0) { scrollToItem(0); return }
    val distance = average.toFloat() * firstVisibleItemIndex + firstVisibleItemScrollOffset
    if (distance > 2500f * density) scrollToItem((1400f * density / average).toInt().coerceAtMost(firstVisibleItemIndex))
    animateScrollToItem(0)
}

private fun rowKey(row: TimelineRow): String = when (row) {
    // #922: a message's row is its event, so a chat opened again (a peek under the finger, a swipe back in) finds the same
    // rows it rested with: a reopened timeline gives the event a new item id, and keyed by that every row was new, the list
    // lost the row it was anchored on and the rows drawn again took the grouping of a fresh page (a header come or gone).
    is TimelineRow.Message -> "m${row.message.eventId ?: row.message.key}"
    is TimelineRow.Date -> "date-${row.timestampMs}"
    TimelineRow.Start -> "start"
    TimelineRow.New -> "new"
}

@Composable
private fun MessageRow(
    message: MessageItem,
    model: RoomModel,
    onActions: (MessageItem, Boolean) -> Unit,
    onThread: (String) -> Unit,
    onImage: (MediaHandle) -> Unit,
    onGallery: (GalleryBody, Int) -> Unit,
    onFile: (MediaHandle, String) -> Unit,
    onFull: (MessageItem) -> Unit,
    onLearnMore: () -> Unit,
    isDm: Boolean,
    bubbles: Boolean,
    highlighted: Boolean = false,
    newest: Boolean = false,
    arrives: Boolean = false,
) {
    // The gesture lives as long as the message's key: it must see the message as it is now (a reaction that came since), not as it was.
    val latest by androidx.compose.runtime.rememberUpdatedState(message)
    val view = androidx.compose.ui.platform.LocalView.current
    val selection = LocalSelection.current
    val selecting = selection?.active == true
    val picked = selecting && message.key in selection!!.keys
    // A join, a leave or another room event is one compact line (#559): its icon, the small avatar of the same size, the words.
    val body = message.body
    // #821: the faces never cover the text. They sit at the row's bottom edge beside a last line that leaves room for
    // them; a last line that fills the width moves them to their own line under it (the row grows only then).
    val textual = body is MessageBody.Text || body is MessageBody.Notice || body is MessageBody.Emote
    // #922: a message's row is its event, the same in every timeline it is opened in; its remembered state (the text it was
    // measured from, a trapped sheet) follows that, not the timeline's own per-instance item id.
    val rowId = message.eventId ?: message.key
    // #1029: a message that has just arrived fades in over 200 ms, once (alpha only, so no row moves).
    val arrival = remember(message.key) { androidx.compose.animation.core.Animatable(if (arrives && message.key !in ArrivedRows.done) 0f else 1f) }
    LaunchedEffect(message.key) { if (arrival.value < 1f) { ArrivedRows.done.add(message.key); arrival.animateTo(1f, androidx.compose.animation.core.tween(220, easing = androidx.compose.animation.core.FastOutSlowInEasing)) { dev.morpheus.app.AppState.arrivalLog.add(value) } } }
    // #922: the measure a row was last drawn with is remembered for the run, so a row drawn again draws its faces where they
    // rest from its first frame instead of measuring them null for a frame (the receipts' own line came and went, 23 dp).
    var bodyLayout by remember(rowId) { mutableStateOf(BodyLayouts.of(rowId, body)) }
    val density = androidx.compose.ui.platform.LocalDensity.current
    val facesWidth = (receiptsWidth(message.readBy) + Space.xs - if (message.shield != null) shieldFaceShift(message.readBy.size) else 0.dp).coerceAtLeast(0.dp)
    val receiptsBelow = message.readBy.isNotEmpty() && textual && bodyLayout?.let { (available, lastLine) ->
        lastLine + with(density) { facesWidth.toPx() } > available
    } ?: false
    // Their own line makes the row taller: only if the row was drawn with the faces, never added under the reader (#904).
    val receiptsBelowAllowed = allowedLate(rowId, { message.readBy.isNotEmpty() }, newest)
    val onBodyLayout: (androidx.compose.ui.text.TextLayoutResult?) -> Unit = { result ->
        val metrics: Pair<Float, Float>? = result
            ?.takeIf { it.lineCount > 0 && it.layoutInput.constraints.hasBoundedWidth }
            ?.let {
                val last = it.lineCount - 1
                it.layoutInput.constraints.maxWidth.toFloat() to (it.getLineRight(last) - it.getLineLeft(last))
            }
        if (metrics != null && metrics != bodyLayout) { bodyLayout = metrics; BodyLayouts.put(rowId, body, metrics) }
    }
    val compact = message.state != null && body is MessageBody.Other
    val isCall = message.call != null || message.state?.glyph == "phone"
    val isMediaOrLong = body is MessageBody.Image
        || body is MessageBody.File
        || (body is MessageBody.Text && (body.text.length > 120 || body.text.contains('\n')))
        || message.previewUrl != null
    // The highlight (a jumped-to or picked message, a mention) is a tinted container, rounded and inset from the screen edges, that fades in and out
    // on the motion tokens (#886).
    val lit = highlighted || picked
    val tintAlpha by androidx.compose.animation.core.animateFloatAsState(if (lit) 0.6f else if (message.mentionsMe) 0.25f else 0f, androidx.compose.animation.core.tween(Motion.Long2, easing = Motion.Standard), label = "message-highlight")
    // A message for you (a mention, a reply to you) is the same tonal container in the tertiary role, with a slim rounded edge of its accent.
    val tint = if (!lit && message.mentionsMe) MaterialTheme.colorScheme.tertiaryContainer else MaterialTheme.colorScheme.primaryContainer
    val accent = MaterialTheme.colorScheme.tertiary
    // Chat bubbles (#894): off, the timeline keeps today's layout exactly. On, each message is a Material 3 bubble —
    // yours on the right in a fill that stands clear of theirs, everyone else's on the left with their avatar on the
    // first of a group — and the tail corner is squarer on the messages that continue a group.
    val scheme = MaterialTheme.colorScheme
    val own = message.isOwn
    val bubble = bubbles && !compact && !isCall
    val bubbleFill = if (own) BubbleColours.fillOwn(scheme) else BubbleColours.fillOther(scheme)
    val bubbleInk = if (own) BubbleColours.onOwn(scheme) else scheme.onSurface
    // Inside a bubble the secondary ink must read on its fill, not on the timeline.
    val bubbleMuted = if (bubble) readable(scheme.onSurfaceVariant, bubbleFill) else scheme.onSurfaceVariant
    val bubbleRadius = Radius.lg
    val bubbleShape = RoundedCornerShape(
        topStart = if (!own && !message.showHeader) Radius.xs else bubbleRadius,
        topEnd = if (own && !message.showHeader) Radius.xs else bubbleRadius,
        bottomStart = bubbleRadius,
        bottomEnd = bubbleRadius,
    )
    var shieldSheet by remember(rowId) { mutableStateOf(false) }
    var reactionSheet by remember(rowId) { mutableStateOf<String?>(null) }
    // The reactions this screen just tapped on this message are the reader's own input: their pills show at once (#938).
    val taps by model.reactionTaps.collectAsState()

    // What every layout above draws, in order: the name and time, the reply, the body, the faces and the card.
    val header: @Composable () -> Unit = {
        if (message.showHeader && !compact && !isCall) {
            if (bubble && own) {
                // Yours show no avatar or name: just when it was sent, at the bubble's end.
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        whenSent(message.timestampMs.toLong(), rememberNow()),
                        Modifier.testTag("msg-time"),
                        color = bubbleMuted,
                        style = MaterialTheme.typography.labelSmall,
                    )
                    message.shield?.let { MessageShield(it) { shieldSheet = true } }
                }
            } else {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Bottom) {
                    // #910: the time is measured first, so a long sender name never squeezes it into wrapped lines
                    // that stretch the header (and put a blank gap above the first message); the name takes the rest and ellipsises.
                    Text(
                        dev.morpheus.app.Streamer.name(message.senderName),
                        Modifier.weight(1f, fill = false).alignByBaseline().testTag("msg-sender").senderTaps(message),
                        color = readable(colourOf(message.senderId, scheme), if (bubble) bubbleFill else scheme.background),
                        fontWeight = FontWeight.Bold,
                        style = MaterialTheme.typography.bodyLarge,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        whenSent(message.timestampMs.toLong(), rememberNow()),
                        Modifier.alignByBaseline().testTag("msg-time"),
                        color = if (bubble) bubbleMuted else scheme.onSurfaceVariant.copy(alpha = 0.75f),
                        style = MaterialTheme.typography.labelSmall,
                        maxLines = 1,
                        softWrap = false,
                    )
                    if (bubble) message.shield?.let { MessageShield(it) { shieldSheet = true } }
                }
            }
        }
    }
    val replyStrip: @Composable () -> Unit = {
        message.replyTo?.let { reply ->
            // A compact quoted strip (#886): a leading accent bar, the reply glyph, in a group the original sender's face and name, and
            // one line of the original; the whole strip is one tap that jumps to it. The bar is inside the strip's rounded clip.
            // In a bubble the strip takes the highest container, so it still stands out from the bubble's own fill.
            val stripColour = if (bubble) scheme.surfaceContainerHighest else scheme.surfaceContainerHigh
            val ink = readable(scheme.onSurfaceVariant, stripColour)
            // The strip is drawn as big as its layout (#950): no invisible 48 dp touch target around it (it made the air above and below the
            // strip twice what the eye took it for), and the gaps above and below are tightened by the text lines' own empty space
            // (a line box is taller than its glyphs), so that the eye sees 4 dp on both sides.
            androidx.compose.runtime.CompositionLocalProvider(androidx.compose.material3.LocalMinimumInteractiveComponentSize provides 0.dp) {
            Surface(
                onClick = { model.jumpTo(reply.eventId) },
                modifier = Modifier
                    .layout { measurable, constraints ->
                        val placeable = measurable.measure(constraints)
                        // (Inside a group the strip cannot reach above its own row: the row gives up its 2 dp top padding instead.)
                        // (In a bubble the bubble's own top padding is the gap above: 3 dp of it are given back, so the eye sees the same above as below.)
                        val top = (if (message.showHeader) QuoteTrimTop else if (bubble) QuoteTrimTopInBubble else 0.dp).roundToPx()
                        val bottom = (if (message.showHeader) QuoteTrimBottom else QuoteTrimBottomInGroup).roundToPx()
                        layout(placeable.width, placeable.height - top - bottom) { placeable.place(0, -top) }
                    }
                    .clip(RoundedCornerShape(Radius.chip))
                    .testTag("msg-reply"),
                color = stripColour,
                shape = RoundedCornerShape(Radius.chip),
            ) {
                Row(Modifier.height(androidx.compose.foundation.layout.IntrinsicSize.Min), verticalAlignment = Alignment.CenterVertically) {
                    Surface(Modifier.width(Space.xs).fillMaxHeight().testTag("msg-reply-bar"), color = MaterialTheme.colorScheme.primary) {}
                    Row(
                        Modifier.padding(horizontal = Space.sm, vertical = Space.xs),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(Space.xs),
                    ) {
                        GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_reply, Modifier.testTag("msg-reply-icon"), size = 16.dp, tint = ink)
                        if (!isDm) {
                            Avatar(reply.senderAvatar, reply.senderName ?: "", 16.dp, Modifier.testTag("msg-reply-avatar"), key = reply.senderAvatarKey)
                            Text(
                                "${dev.morpheus.app.Streamer.name(reply.senderName ?: "")}: ",
                                Modifier.testTag("msg-reply-name"),
                                maxLines = 1,
                                style = MaterialTheme.typography.labelLarge,
                                color = readable(MaterialTheme.colorScheme.primary, stripColour),
                            )
                        }
                        Text(
                            reply.summary ?: "…",
                            Modifier.weight(1f, fill = false),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            color = ink,
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                }
            }
            }
        }
    }
    val messageBody: @Composable () -> Unit = {
        when (val shown = message.body) {
            is MessageBody.Text -> {
                // A very long message shows its first lines and a bar that opens the whole text on a page (#408).
                val lines = message.collapsedLines
                LinkedText(shown, message.edited, message.sending, message.sendState, maxLines = lines?.toInt() ?: Int.MAX_VALUE, lines = message.lines, color = if (bubble) bubbleInk else Color.Unspecified, onFill = if (bubble) bubbleFill else null, onLayout = onBodyLayout)
                if (lines != null) {
                    TextButton({ onFull(message) }, Modifier.testTag("show-more")) { Text(t("Show more")) }
                }
            }
            is MessageBody.Notice -> {
                val lines = message.collapsedLines
                LinkedText(shown, message.edited, message.sending, message.sendState, maxLines = lines?.toInt() ?: Int.MAX_VALUE, lines = message.lines, color = if (bubble) bubbleMuted else scheme.onSurfaceVariant, onFill = if (bubble) bubbleFill else null, onLayout = onBodyLayout)
                if (lines != null) {
                    TextButton({ onFull(message) }, Modifier.testTag("show-more")) { Text(t("Show more")) }
                }
            }
            is MessageBody.Emote -> {
                val lines = message.collapsedLines
                LinkedText(shown, message.edited, message.sending, message.sendState, maxLines = lines?.toInt() ?: Int.MAX_VALUE, lines = message.lines, italic = true, color = if (bubble) bubbleInk else Color.Unspecified, onFill = if (bubble) bubbleFill else null, onLayout = onBodyLayout)
                if (lines != null) {
                    TextButton({ onFull(message) }, Modifier.testTag("show-more")) { Text(t("Show more")) }
                }
            }
            is MessageBody.Other -> {
                if (isCall) {
                    val isEnded = message.call?.ended ?: (message.state?.kind == "call-ended")
                    val kind = message.state?.kind ?: if (isEnded) "call-ended" else "call-started"
                    val drawable = if (isEnded) dev.morpheus.app.R.drawable.ic_ms_call_end else dev.morpheus.app.R.drawable.ic_ms_call
                    val tone = if (isEnded) MaterialTheme.colorScheme.onSurfaceVariant else Identity.Green
                    val name = if (isEnded) "quiet" else "good"
                    Surface(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 4.dp)
                            .testTag("call-card"),
                        shape = RoundedCornerShape(Radius.chip),
                        color = MaterialTheme.colorScheme.surfaceContainerHigh,
                        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = Space.md, vertical = Space.sm),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(Space.md),
                        ) {
                            SurfaceBox(
                                Modifier
                                    .size(36.dp)
                                    .clip(CircleShape),
                                color = if (isEnded) MaterialTheme.colorScheme.surfaceContainerHighest else Identity.Green.copy(alpha = 0.15f),
                                contentAlignment = Alignment.Center,
                            ) {
                                GlyphIcon(
                                    drawable,
                                    modifier = Modifier
                                        .semantics { stateDescription = "$kind $name" }
                                        .testTag("state-icon"),
                                    size = Size.stateIcon,
                                    tint = tone,
                                )
                            }
                            val statusText = if (message.call != null) {
                                if (isEnded) {
                                    val dur = message.call?.duration
                                    if (dur != null) {
                                        t("Call ended · lasted %{duration}", "duration" to dur)
                                    } else {
                                        t("Call ended")
                                    }
                                } else {
                                    t("Started a call")
                                }
                            } else {
                                shown.summary
                            }
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    statusText,
                                    modifier = Modifier.testTag("msg-body"),
                                    color = MaterialTheme.colorScheme.onSurface,
                                    style = MaterialTheme.typography.bodyMedium,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Row(
                                    horizontalArrangement = Arrangement.spacedBy(Space.sm),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        dev.morpheus.app.Streamer.name(message.senderName),
                                        modifier = Modifier.alignByBaseline().testTag("msg-sender"),
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        style = MaterialTheme.typography.bodySmall,
                                    )
                                    Text(
                                        whenSent(message.timestampMs.toLong(), rememberNow()),
                                        modifier = Modifier.alignByBaseline().testTag("msg-time"),
                                        color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.75f),
                                        style = MaterialTheme.typography.labelSmall,
                                    )
                                }
                            }
                        }
                    }
                } else {
                    StateOrText(shown.summary, message.state) { Avatar(message.senderAvatar, message.senderName, Size.stateIcon, Modifier.testTag("msg-avatar"), key = message.senderAvatarKey, userId = message.senderId) }
                }
            }
            is MessageBody.Image -> PictureBody(shown.image, onImage) { onActions(latest, true) }
            is MessageBody.Gallery -> GalleryBodyView(shown.gallery, onOpen = { index -> onGallery(shown.gallery, index) }, onFile = onFile) { onActions(latest, true) }
            is MessageBody.File -> shown.file.let { file -> if (file.kind == FileKind.VIDEO) VideoCard(file) { onActions(latest, true) } else Surface(
                onClick = { onFile(file.media, file.name) },
                modifier = Modifier
                    .padding(top = 8.dp)
                    .clip(RoundedCornerShape(Radius.chip))
                    .testTag("msg-file"),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
            ) {
                Row(
                    Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.sm),
            ) {
                GlyphIcon(
                    when (file.kind) { FileKind.VIDEO -> dev.morpheus.app.R.drawable.ic_ms_play_arrow; FileKind.AUDIO -> dev.morpheus.app.R.drawable.ic_ms_equalizer; else -> dev.morpheus.app.R.drawable.ic_ms_attach_file },
                    size = 20.dp,
                )
                Text(file.name + (size(file.size).let { if (it.isEmpty()) "" else " ($it)" }), style = MaterialTheme.typography.bodyLarge)
            } } }
        }
    }
    val preview: @Composable () -> Unit = {
        val dismissed by model.dismissed.collectAsState()
        val url = message.previewUrl
        val eventId = message.eventId
        if (url != null && eventId != null && model.previewsAllowed && eventId !in dismissed) {
            // The card is drawn only if it was ready when the row was first drawn (or the row is the newest of a following list): arriving later it would push the rows around it (#904).
            val cardAllowed = allowedLate(rowId, { model.cachedPreview(url)?.let { c -> c.image == null || Images.memory(c.image!!.key(), 600, 400) != null } == true }, newest)
            PreviewCardView(model, url, eventId, show = cardAllowed)
        }
    }
    val threadChip: @Composable () -> Unit = {
        // #1029: a thread chip that comes while the row is on screen fades in; one that was there when the row was drawn rests.
        val threadResting = remember(message.key) { message.thread != null }
        message.thread?.let { chip ->
            Text(
                chip.count + (chip.latest?.let { " $it" } ?: ""),
                Modifier.fadeInUnless(threadResting)
                    .padding(top = 8.dp)
                    .pointerInput(message.key) { detectTapGestures { message.eventId?.let(onThread) } }
                    .semantics { onClick("Open thread") { message.eventId?.let(onThread); true } }
                    .testTag("thread-chip"),
                color = MaterialTheme.colorScheme.primary,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
    val reactions: @Composable () -> Unit = {
        // The reader's own reaction is their own input: a pill this screen just tapped shows at once, and the row may grow for it
        // (#938). Everything else — another person's pill, or this account's from another device — waits until the row is drawn
        // again (#904).
        val tapped = message.eventId?.let { taps[it] }.orEmpty()
        val pills = reactionsWhileVisible(message.reactions, newest, tapped)
        // #1029: a pill that was there when the row was drawn rests; one that comes while it is on screen fades in (its words and place are final from the first frame).
        val restingPills = remember { pills.map { it.key }.toSet() }
        if (pills.isNotEmpty()) {
            reactionSheet?.let { first ->
                PeopleSheet(
                    "reactions-sheet",
                    pills.map { PeopleGroup(it.key, if (it.emoji != null) "${it.count}" else "${it.key} ${it.count}", it.senders) },
                    first = pills.indexOfFirst { it.key == first }, room = LocalProfileRoom.current,
                ) { reactionSheet = null }
            }
            // 2 dp under the message (the column's own gap; the line height's trailing leading is trimmed, #920). It comes
            // first in the column, before the faces' own line, so a message with read receipts still hugs its pills.
            // A clickable Material Surface enforces a 48 dp minimum touch target around its 28 dp chip, and that invisible
            // padding above the chip is what the eye saw as air under the last line (#920). The chip itself is the target.
            androidx.compose.runtime.CompositionLocalProvider(androidx.compose.material3.LocalMinimumInteractiveComponentSize provides 0.dp) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (reaction in pills) {
                        Surface(
                            onClick = { message.eventId?.let { model.react(it, reaction.key) } },
                            modifier = Modifier
                                .fadeInUnless(reaction.key in restingPills)
                                .longPress { reactionSheet = reaction.key }
                                // One stop for TalkBack ("👍 1, you reacted", a button that adds or takes back the reaction, a long press for who reacted).
                                .semantics(mergeDescendants = true) {
                                    role = Role.Button
                                    if (reaction.mine) stateDescription = t("You reacted")
                                }
                                .testTag("reaction-${reaction.key}"),
                            color = androidx.compose.animation.animateColorAsState(if (reaction.mine) MaterialTheme.colorScheme.primary.copy(alpha = 0.2f) else MaterialTheme.colorScheme.primary.copy(alpha = 0f), androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.Standard), label = "reaction-fill").value,
                            shape = RoundedCornerShape(Radius.card),
                            border = androidx.compose.foundation.BorderStroke(1.dp, androidx.compose.animation.animateColorAsState(if (reaction.mine) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceContainerHigh, androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.Standard), label = "reaction-edge").value),
                        ) {
                            Row(
                                Modifier.padding(horizontal = 12.dp, vertical = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(4.dp),
                            ) {
                                val emoji = reaction.emoji
                                if (emoji != null) EmoteImage(emoji, Modifier.size(20.dp), "reaction-emote")
                                Text(if (emoji != null) "${reaction.count}" else "${reaction.key} ${reaction.count}", style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                    }
                }
            }
        }
    }

    // A tap anywhere on a message offers its actions. (Not `clickable`: that
    // merges the message into one semantics node, and the tests, like a
    // screen reader, want the parts.)
    SurfaceRow(
        Modifier
            .fillMaxWidth()
            // #1029: the arrival's rise and fade wraps the row's node (so a sampler sees it move); a layer, never a layout change.
            .graphicsLayer { alpha = arrival.value; translationY = (1f - arrival.value) * 8.dp.toPx() }
            .testTag("message-row")
            .alpha(if (message.sending) 0.6f else 1f)
            // Drawn, not laid out: the row's own geometry is the same with or without a highlight.
            .drawBehind {
                if (tintAlpha > 0f) {
                    val inset = Space.xs.toPx()
                    drawRoundRect(tint.copy(alpha = tintAlpha), androidx.compose.ui.geometry.Offset(inset, 0f), androidx.compose.ui.geometry.Size(size.width - 2 * inset, size.height), androidx.compose.ui.geometry.CornerRadius(Radius.card.toPx()))
                }
            }
            .then(if (message.mentionsMe) Modifier.drawBehind {
                // The accent edge is cut by the same rounded shape as the tint, so its ends follow the corners.
                val inset = Space.xs.toPx()
                val band = androidx.compose.ui.graphics.Path().apply { addRoundRect(androidx.compose.ui.geometry.RoundRect(inset, 0f, size.width - inset, size.height, androidx.compose.ui.geometry.CornerRadius(Radius.card.toPx()))) }
                clipPath(band) { drawRect(accent, androidx.compose.ui.geometry.Offset(inset, 0f), androidx.compose.ui.geometry.Size(Space.xs.toPx(), size.height)) }
            }.testTag("mention-bar") else Modifier)
            // The tap that waits for a second one is silent: only the double tap buzzes (#603). In selection mode a tap toggles, with the usual haptic.
            .pointerInput(selecting) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false, pass = androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                    dev.morpheus.app.ui.Haptics.ownTap = !selecting
                }
            }
            .pointerInput(message.key, selecting) {
                // A tap does nothing; a double tap starts a reply and a long press opens the sheet (a tap with no handler
                // waits for nothing: neither a long press nor a scroll is delayed).
                detectTapGestures(
                    onDoubleTap = { if (latest.eventId != null && !selecting) { dev.morpheus.app.ui.Haptics.tap(view); model.replyTo(latest) } },
                    onLongPress = { if (selecting) selection?.toggle(latest.key) else onActions(latest, true) },
                    onTap = if (selecting) fun(_: androidx.compose.ui.geometry.Offset) { selection?.toggle(latest.key) } else null,
                )
            }
            .semantics { onClick("Message actions") { onActions(latest, true); true } }
            .padding(
                start = Space.lg,
                end = Space.lg,
                top = if (compact) 2.dp else if (message.showHeader) Space.sm else if (message.replyTo != null) 0.dp else 2.dp,
                bottom = 2.dp,
            ),
        color = Color.Transparent,
        horizontalArrangement = if (bubble && own) Arrangement.End else Arrangement.spacedBy(Space.md),
        verticalAlignment = Alignment.Top,
    ) {
        if (!compact) {
            if (!bubble || !own) {
                if (message.showHeader) {
                    Avatar(message.senderAvatar, message.senderName, Size.avatar, Modifier.testTag("msg-avatar").padding(top = Space.xs), key = message.senderAvatarKey, userId = message.senderId)
                } else {
                    Spacer(Modifier.width(Size.avatar))
                }
            }
        }
        if (bubble) {
            // At most three quarters of the timeline: the row's remaining width, taken as the cap.
            androidx.compose.foundation.layout.BoxWithConstraints {
                val cap = maxWidth * 0.75f
                Column(
                    Modifier.widthIn(max = cap),
                    horizontalAlignment = if (own) Alignment.End else Alignment.Start,
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    Surface(
                        modifier = Modifier.testTag(if (own) "bubble-own" else "bubble-other"),
                        shape = bubbleShape,
                        color = bubbleFill,
                    ) {
                        Column(
                            Modifier.padding(horizontal = Space.md, vertical = Space.sm),
                            horizontalAlignment = if (own) Alignment.End else Alignment.Start,
                            verticalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            header()
                            replyStrip()
                            messageBody()
                            preview()
                            // The pills hug the body, before the faces' own line (#920).
                            reactions()
                            // A last line that fills the width: the faces take their own line under the text (and its pills), and the row grows.
                            if (receiptsBelow && receiptsBelowAllowed) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) { ReadReceiptsBelow(message.readBy, Modifier.padding(top = 2.dp)) }
                            // The receipts overlay the bubble's bottom edge without adding height.
                            if (message.readBy.isNotEmpty() && !receiptsBelow) ReadReceipts(message.readBy, inShieldColumn = message.shield != null)
                        }
                    }
                    // The thread chip sits under the bubble, on its side (the pills hug the text inside it, #920).
                    threadChip()
                }
            }
        } else {
            // The receipts overlay the content's bottom edge without adding height.
            Box(Modifier.weight(1f)) {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    header()
                    replyStrip()
                    messageBody()
                    threadChip()
                    preview()
                    // Right under the body, before the faces' own line, so the gap never depends on receipts (#920).
                    reactions()
                    // A last line that fills the width: the faces take their own line under the text (and its pills), and the row grows.
                    if (receiptsBelow && receiptsBelowAllowed) ReadReceiptsBelow(message.readBy, Modifier.align(Alignment.End).padding(top = 2.dp))
                }
                if (message.readBy.isNotEmpty() && !receiptsBelow) ReadReceipts(message.readBy, Modifier.align(Alignment.BottomEnd), inShieldColumn = message.shield != null)
            }
        }
        if (selecting) SelectMark(picked)
        // A tap on the shield opens the sheet that explains the message (#866); it lives in the row like the reaction sheet does.
        // (In a bubble the shield sits in the message's own header, on its fill.)
        if (!bubble) message.shield?.let { MessageShield(it) { shieldSheet = true } }
        if (shieldSheet) message.shield?.let { shield -> ShieldSheet(message, shield, onLearnMore) { shieldSheet = false } }
    }
}
@Composable
// An MSC4274 gallery (#905): one message of many pictures/clips, in the grid `view-model::gallery` decides. Every tile is
// drawn at its grid size from the item's own w/h from the first frame (a picture arriving fills it, so nothing moves), and a
// picture's tile opens the viewer on the gallery's items. A clip opens the player; another file is fetched.
private fun GalleryBodyView(gallery: GalleryBody, onOpen: (Int) -> Unit, onFile: (MediaHandle, String) -> Unit, onLongPress: () -> Unit) {
    // One Column, so the function emits from one source (compose-rules); it stacks the grid and the caption as the parent did.
    Column {
        BoxWithConstraints(Modifier.padding(top = Space.xs)) {
            val layout = remember(gallery.items, maxWidth) {
                uniffi.morpheus_ffi.galleryLayout(maxWidth.value, gallery.items.map { uniffi.morpheus_ffi.GallerySize(it.width, it.height) })
            }
            Box(Modifier.width(layout.width.dp).height(layout.height.dp).testTag("gallery")) {
                for (tile in layout.tiles) {
                    val item = gallery.items.getOrNull(tile.index.toInt()) ?: continue
                    GalleryTileView(item, tile, onOpen, onFile, onLongPress)
                }
            }
        }
        if (gallery.caption.isNotEmpty()) {
            Text(
                gallery.caption,
                Modifier.padding(top = Space.xs).testTag("gallery-caption"),
                color = MaterialTheme.colorScheme.onSurface,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}

@Composable
private fun GalleryTileView(item: GalleryItemBody, tile: GalleryTile, onOpen: (Int) -> Unit, onFile: (MediaHandle, String) -> Unit, onLongPress: () -> Unit) {
    val index = tile.index.toInt()
    val open = {
        if (item.kind == GalleryItemKind.IMAGE) onOpen(index) else onFile(item.media, item.name)
    }
    Surface(
        Modifier
            .offset(tile.x.dp, tile.y.dp)
            .size(tile.w.dp, tile.h.dp)
            .pointerInput(item.media.key(), index) { detectTapGestures(onLongPress = { onLongPress() }, onTap = { open() }) }
            .semantics { onClick(if (item.kind == GalleryItemKind.IMAGE) t("Open picture") else item.name) { open(); true } }
            .testTag("gallery-tile-$index"),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        shape = RoundedCornerShape(Radius.chip),
    ) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            when (item.kind) {
                GalleryItemKind.IMAGE -> GalleryTilePicture(item)
                GalleryItemKind.VIDEO -> GalleryTileVideo(item)
                else -> Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                    GlyphIcon(
                        if (item.kind == GalleryItemKind.AUDIO) dev.morpheus.app.R.drawable.ic_ms_equalizer else dev.morpheus.app.R.drawable.ic_ms_attach_file,
                        size = 20.dp,
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        item.name,
                        Modifier.padding(horizontal = Space.xs).testTag("gallery-name"),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.labelSmall,
                    )
                }
            }
            tile.more?.let { more ->
                Surface(Modifier.fillMaxSize(), color = Identity.Scrim) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Text(
                            "+$more",
                            Modifier.testTag("gallery-more"),
                            color = onColour(Identity.MediaBackdrop),
                            style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun GalleryTilePicture(item: GalleryItemBody) {
    // #1029: a tile whose picture is in memory is drawn with it; one that arrives later crossfades from the placeholder (its BlurHash) over 200 ms.
    val cached = remember(item.media.key()) { Images.memory(item.media.key(), 720, 720) != null }
    val bitmap by produceState<ImageBitmap?>(Images.memory(item.media.key(), 720, 720), item.media.key()) {
        if (value != null) return@produceState
        if (dev.morpheus.app.AppState.imageDelayMs > 0) kotlinx.coroutines.delay(dev.morpheus.app.AppState.imageDelayMs)
        value = Images.load(item.media, 720, 720)
    }
    val loaded = bitmap
    if (loaded != null) {
        val blur = remember(item.blurhash) { item.blurhash?.let { uniffi.morpheus_ffi.blurPlaceholderPng(it) }?.let { android.graphics.BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() } }
        val arrived = rememberArrival(cached)
        Box(Modifier.fillMaxSize()) {
            if (arrived.value < 1f && blur != null) Image(blur, null, Modifier.fillMaxSize().testTag("gallery-loading"), contentScale = ContentScale.Crop, filterQuality = androidx.compose.ui.graphics.FilterQuality.Medium)
            Image(loaded, item.name, Modifier.fillMaxSize().graphicsLayer { alpha = arrived.value }.testTag("gallery-image"), contentScale = ContentScale.Crop)
        }
    } else {
        // The tile's own reserved size is the placeholder (its BlurHash, stretched, when it has one): the picture fills it
        // and nothing on the screen moves.
        val blur = remember(item.blurhash) { item.blurhash?.let { uniffi.morpheus_ffi.blurPlaceholderPng(it) }?.let { android.graphics.BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() } }
        Box(Modifier.fillMaxSize().testTag("gallery-loading")) {
            blur?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, filterQuality = androidx.compose.ui.graphics.FilterQuality.Medium) }
        }
    }
}

@Composable
private fun GalleryTileVideo(item: GalleryItemBody) {
    val poster = item.thumbnail ?: item.media
    val posterCached = remember(poster.key()) { Images.memory(poster.key(), 720, 720) != null }
    val bitmap by produceState<ImageBitmap?>(Images.memory(poster.key(), 720, 720), poster.key()) {
        if (value != null) return@produceState
        if (dev.morpheus.app.AppState.imageDelayMs > 0) kotlinx.coroutines.delay(dev.morpheus.app.AppState.imageDelayMs)
        value = Images.load(poster, 720, 720)
    }
    // One Box (the tile's own, filled and centred), so the function emits from one source (compose-rules).
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        bitmap?.let { Image(it, item.name, Modifier.fillMaxSize().fadeInOnArrival(posterCached), contentScale = ContentScale.Crop) }
        Surface(Modifier.size(28.dp).clip(CircleShape), color = Identity.Scrim) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_play_arrow, size = 20.dp, tint = onColour(Identity.MediaBackdrop))
            }
        }
    }
}

@Composable
// A long press on the picture opens the message sheet like anywhere on the message (the picture takes its own taps).
private fun PictureBody(body: ImageBody, onImage: (MediaHandle) -> Unit, onLongPress: () -> Unit) {
    // #1029: a picture in memory is drawn with its row; one that arrives later crossfades from the placeholder (its BlurHash) over 200 ms.
    val cached = remember(body.media.key()) { Images.memory(body.media.key(), 720, 720) != null }
    val bitmap by produceState<ImageBitmap?>(Images.memory(body.media.key(), 720, 720), body.media.key()) {
        if (value != null) return@produceState
        if (dev.morpheus.app.AppState.imageDelayMs > 0) kotlinx.coroutines.delay(dev.morpheus.app.AppState.imageDelayMs)
        value = Images.load(body.media, 720, 720)
    }
    // The picture's own BlurHash, stretched, stands in while it loads (what the desktop does).
    val blur = remember(body.blurhash) { body.blurhash?.let { uniffi.morpheus_ffi.blurPlaceholderPng(it) }?.let { android.graphics.BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() } }
    val shape = RoundedCornerShape(Radius.chip)
    val ratio = if ((body.width ?: 0u) > 0u && (body.height ?: 0u) > 0u) body.width!!.toFloat() / body.height!!.toFloat() else 1.5f
    val isSpoiler = body.spoiler || body.caption.startsWith("SPOILER_")
    var revealed by androidx.compose.runtime.saveable.rememberSaveable(body.media.key()) { mutableStateOf(!isSpoiler) }
    val loaded = bitmap
    if (loaded != null && (!isSpoiler || revealed)) {
        val frame = Modifier
            .padding(top = 4.dp)
            .widthIn(max = 280.dp)
            .aspectRatio(ratio.coerceIn(0.4f, 3f))
            .clip(shape)
            .pointerInput(body.media.key()) { detectTapGestures(onLongPress = { onLongPress() }) { onImage(body.media) } }
            .semantics { onClick("Open picture") { onImage(body.media); true } }
            .testTag("msg-image")
        val arrived = rememberArrival(cached)
        Box {
            // The placeholder stays under the picture while it fades in, in the same box, so the swap is a crossfade and nothing moves.
            if (arrived.value < 1f && blur != null) Image(blur, null, Modifier.padding(top = 4.dp).widthIn(max = 280.dp).aspectRatio(ratio.coerceIn(0.4f, 3f)).clip(shape).testTag("msg-image-loading"), contentScale = ContentScale.Crop, filterQuality = androidx.compose.ui.graphics.FilterQuality.Medium)
            val fade = Modifier.graphicsLayer { alpha = arrived.value }
            if (body.animated) AnimatedPicture(body.media, body.caption, frame.then(fade)) else Image(loaded, body.caption, frame.then(fade), contentScale = ContentScale.Fit)
            if (isSpoiler) {
                Surface(
                    onClick = { revealed = false },
                    modifier = Modifier
                        .align(Alignment.TopEnd).padding(8.dp)
                        .size(28.dp).clip(CircleShape)
                        .testTag("hide-spoiler"),
                    color = Identity.ScrimSoft,
                ) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_visibility_off, tint = onColour(Identity.MediaBackdrop))
                    }
                }
            }
        }
    } else if (isSpoiler && !revealed) {
        val frame = Modifier
            .padding(top = 4.dp)
            .widthIn(max = 280.dp)
            .aspectRatio(ratio.coerceIn(0.4f, 3f))
            .clip(shape)
            .semantics { stateDescription = "spoiler"; onClick("Reveal spoiler") { revealed = true; true } }
            .testTag("msg-image-spoiler")
        Surface(onClick = { revealed = true }, modifier = frame, color = MaterialTheme.colorScheme.surfaceContainerHigh) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            blur?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, filterQuality = androidx.compose.ui.graphics.FilterQuality.Low) }
            Surface(Modifier.fillMaxSize(), color = Identity.ScrimStrong) {}
            androidx.compose.material3.Surface(
                shape = RoundedCornerShape(Radius.lg),
                color = Identity.ScrimDeep,
                border = androidx.compose.foundation.BorderStroke(1.dp, Identity.OverlayHairline),
            ) {
                Text(
                    "SPOILER",
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp),
                    color = onColour(Identity.MediaBackdrop),
                    style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.Bold),
                )
            }
        }
        }
    } else {
        Surface(
            modifier = Modifier.padding(top = 4.dp).widthIn(max = 280.dp).aspectRatio(ratio.coerceIn(0.4f, 3f)).clip(shape)
                .semantics { stateDescription = if (blur != null) "blurred" else "" }.testTag("msg-image-loading"),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
        ) { blur?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, filterQuality = androidx.compose.ui.graphics.FilterQuality.Medium) } }
    }
}

@Composable
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class, androidx.compose.foundation.ExperimentalFoundationApi::class)
private fun Composer(
    model: RoomModel, draftKey: String, editing: MessageItem?, focus: androidx.compose.ui.focus.FocusRequester,
    title: String?, dm: Boolean, encrypted: Boolean, room: RoomItem, server: uniffi.morpheus_ffi.ScopeItem?, panel: Boolean, onPanel: (Boolean) -> Unit, onComposing: (Boolean) -> Unit, onEmpty: (Boolean) -> Unit, onAttach: () -> Unit,
    staged: List<Staged>, onUnstage: (Staged) -> Unit, onToggleSpoiler: (Staged) -> Unit, onReceive: (String, String, ByteArray) -> Unit,
    // Where the pill's top is on screen (root coordinates): the composer's background starts 8 dp above it and the timeline's
    // content rests its gap above it (#865, #913).
    onFieldTop: (Float) -> Unit = {},
    onSend: (String) -> Unit,
) {
    // What is typed is kept with its cursor or selected range for this chat or thread (#460), and comes back when it is opened again.
    androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.stage("composer_composed") }
    Drafts.attach(androidx.compose.ui.platform.LocalContext.current)
    // The box is the state-based text field: only it selects a word on a double tap and shows the handles and the toolbar (the value-based one of Compose 1.7 has no touch double tap, #770).
    val field = remember(draftKey) { Drafts.get(draftKey).let { androidx.compose.foundation.text.input.TextFieldState(it.text, it.selection) } }
    val textSelectionActive = !field.selection.collapsed
    fun kept() = androidx.compose.ui.text.input.TextFieldValue(field.text.toString(), field.selection)
    // (A selected range collapses to its end when the field goes with the screen: this state-based field reads that way
    // in onDispose (#770, before it the value-based field kept the range). Keep the value as it was last composed, so a draft
    // comes back with the range the person selected, #460.)
    val lastKept by androidx.compose.runtime.rememberUpdatedState(kept())
    DisposableEffect(draftKey) {
        onDispose {
            Drafts.put(draftKey, lastKept)
            SwipeTouch.setTextSelectionActive(false)
            SwipeTouch.setTextFieldBounds(null)
        }
    }
    androidx.compose.runtime.SideEffect { SwipeTouch.setTextSelectionActive(textSelectionActive) }
    // Every change is kept on the disk as it is typed: the process may be killed in the background without a goodbye.
    val text = field.text.toString()
    LaunchedEffect(draftKey, text) { Drafts.put(draftKey, kept()) }
    fun setText(value: String) { field.setTextAndPlaceCursorAtEnd(value) }
    // Focused or with text: the button row is out of the way (#502). The keyboard closing (back) while the box keeps its focus lets the row return
    // (the focus stays, so a selection in the draft is kept); the keyboard coming up again, or a change of focus, takes it away again.
    var focused by remember { mutableStateOf(false) }
    // How tall the keyboard was (above the navigation bar): the emoji panel that takes its place is as tall, so nothing jumps (#484).
    val density = androidx.compose.ui.platform.LocalDensity.current
    val imeHeight: Int = androidx.compose.foundation.layout.WindowInsets.ime.getBottom(density) - androidx.compose.foundation.layout.WindowInsets.navigationBars.getBottom(density)
    val keyboardUp = androidx.compose.foundation.layout.WindowInsets.isImeVisible || imeHeight > 0
    LaunchedEffect(imeHeight) { if (imeHeight > KeyboardHeight.px) KeyboardHeight.px = imeHeight }
    val panelHeight = with(density) { (if (KeyboardHeight.px > 0) KeyboardHeight.px.toDp() else 300.dp) }
    var keyboardWasUp by remember { mutableStateOf(false) }
    var dismissed by remember { mutableStateOf(false) }
    LaunchedEffect(keyboardUp, focused) {
        if (keyboardUp) { keyboardWasUp = true; dismissed = false }
        else if (keyboardWasUp) { keyboardWasUp = false; dismissed = focused }
        if (!focused) dismissed = false
    }
    val composing = (focused && !dismissed) || text.isNotEmpty() || panel
    val composingChanged by androidx.compose.runtime.rememberUpdatedState(onComposing)
    LaunchedEffect(composing, text) { composingChanged(composing) }
    val panelChanged by androidx.compose.runtime.rememberUpdatedState(onPanel)
    val emptyChanged by androidx.compose.runtime.rememberUpdatedState(onEmpty)
    LaunchedEffect(text.isEmpty()) { emptyChanged(text.isEmpty()) }
    var suggestions by remember { mutableStateOf<List<SuggestionItem>>(emptyList()) }
    LaunchedEffect(text) { suggestions = model.suggest(text) }
    LaunchedEffect(text) { if (text.isNotBlank()) model.typing() }
    LaunchedEffect(editing?.key) {
        if (editing != null) setText((editing.body as? MessageBody.Text)?.text.orEmpty())
    }
    Column {
    SuggestionStrip(suggestions) { setText(it.draftAfter); suggestions = emptyList() }
    AttachmentTiles(staged, onUnstage, onToggleSpoiler)
    // One rounded filled field (attach inside it on the left, emoji on the right) with the send button 8 dp beside it;
    // the field's side margin follows the message row's columns (#761), and every colour on it is read against the
    // field's fill (the contrast rule, #266).
    val scheme = MaterialTheme.colorScheme
    val fill = ComposerColours.fill(scheme)
    val ink = ComposerColours.text(scheme)
    val hint = ComposerColours.hint(scheme)
    // The pill: a plus at its start, the text, the emoji button at its end. #761: the buttons are concentric with the
    // pill (R − r from its end and its bottom, view_model::concentric through ffi), and the pill's side margin and its
    // text's gap are the message row's columns: the attach button's centre is on the avatar column's centre
    // (16 dp + 20 dp = 36 dp) and the typed text starts on the message text's line (16 dp + 40 dp + 12 dp = 68 dp).
    // Moving the composer's edge or the avatar column moves both by the same arithmetic, never a hand-picked literal.
    val inset = remember { uniffi.morpheus_ffi.concentricEndCapInset(Radius.pill.value, Size.target.value).dp }
    val side = (Space.lg.value + Size.avatar.value / 2 - Size.target.value / 2 - inset.value).dp
    val textGap = (Space.lg.value + Size.avatar.value + Space.md.value - (side.value + inset.value + Size.target.value)).dp
    Row(
        // No padding at the top: the pill floats on the timeline, with its own fill the only thing behind it (#865).
        Modifier.fillMaxWidth().padding(horizontal = side).padding(bottom = Space.sm),
        verticalAlignment = Alignment.Bottom,
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        val emojiLabel = composerButton("emoji-button").label
        val sendLabel = composerButton("send").label
        val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
        val touches = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
        val touching by touches.collectIsPressedAsState()
        val doSend = {
            if (text.isNotBlank() || (staged.isNotEmpty() && editing == null)) {
                onSend(text.trim())
                setText("")
                model.stopTyping()
            }
        }
        // A touch on the box while the emoji panel stands in the keyboard's place brings the keyboard back and closes the panel (#484).
        LaunchedEffect(touching) { if (touching && panel) { panelChanged(false); keyboard?.show() } }
        ReceivesFiles(LocalContext.current, { onReceive(it.name, it.mime, it.bytes) }) {
        SurfaceRow(Modifier.weight(1f).heightIn(min = 56.dp, max = 160.dp).clip(RoundedCornerShape(Radius.pill)).onGloballyPositioned { onFieldTop(it.positionInRoot().y) }.testTag("composer-field"), color = fill, verticalAlignment = Alignment.CenterVertically, fill = false) {
        IconAction(dev.morpheus.app.R.drawable.ic_ms_add, composerButton("attach").label, "attach", onAttach, modifier = Modifier.padding(start = inset), tint = hint)
        val composerModifier = Modifier.weight(1f).heightIn(min = 56.dp, max = 160.dp).focusRequester(focus).onFocusChanged { focused = it.isFocused }
            .onGloballyPositioned { SwipeTouch.setTextFieldBounds(it.boundsInRoot()) }
            .tracksTextSelectionTouches().testTag("composer")
        BasicTextField(
            field,
            composerModifier,
            interactionSource = touches,
            textStyle = MaterialTheme.typography.bodyLarge.copy(color = ink),
            cursorBrush = SolidColor(scheme.primary),
            lineLimits = androidx.compose.foundation.text.input.TextFieldLineLimits.MultiLine(maxHeightInLines = 5),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Send),
            onKeyboardAction = androidx.compose.foundation.text.input.KeyboardActionHandler { doSend() },
            decorator = androidx.compose.foundation.text.input.TextFieldDecorator { innerTextField ->
                @OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
                TextFieldDefaults.DecorationBox(
                    value = text,
                    innerTextField = innerTextField,
                    enabled = true,
                    singleLine = false,
                    visualTransformation = VisualTransformation.None,
                    interactionSource = touches,
                    label = { ChatLabel(title, dm, encrypted, hint, room, server) },
                    shape = RoundedCornerShape(Radius.pill),
                    colors = TextFieldDefaults.colors(
                        focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent, disabledContainerColor = Color.Transparent,
                        focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent, disabledIndicatorColor = Color.Transparent,
                        focusedTextColor = ink, unfocusedTextColor = ink, cursorColor = scheme.primary,
                        focusedPlaceholderColor = hint, unfocusedPlaceholderColor = hint, focusedLabelColor = hint, unfocusedLabelColor = hint,
                        focusedLeadingIconColor = hint, unfocusedLeadingIconColor = hint, focusedTrailingIconColor = hint, unfocusedTrailingIconColor = hint,
                    ),
                    contentPadding = PaddingValues(start = textGap, end = Space.xs, top = 8.dp, bottom = 8.dp)
                )
            }
        )
        androidx.compose.material3.IconButton(
            // The panel takes the keyboard's place (the keyboard goes, the panel is as tall as it was); the box again brings the keyboard back.
            { if (panel) { onPanel(false); keyboard?.show() } else { onPanel(true); keyboard?.hide() } },
            Modifier.padding(end = inset).size(Size.target).semantics { contentDescription = emojiLabel }.testTag("emoji-button"),
        ) { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_mood, tint = hint) }
        }
        }
        // Send is there only when there is something to send, and comes and goes on the motion tokens (#484).
        androidx.compose.animation.AnimatedVisibility(
            text.isNotBlank() || (staged.isNotEmpty() && editing == null),
            enter = androidx.compose.animation.scaleIn(androidx.compose.animation.core.tween(Motion.Short4, easing = Motion.EmphasizedDecelerate)) + androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(Motion.Short4)) + androidx.compose.animation.expandHorizontally(androidx.compose.animation.core.tween(Motion.Short4, easing = Motion.EmphasizedDecelerate)),
            exit = androidx.compose.animation.scaleOut(androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.EmphasizedAccelerate)) + androidx.compose.animation.fadeOut(androidx.compose.animation.core.tween(Motion.Short3)) + androidx.compose.animation.shrinkHorizontally(androidx.compose.animation.core.tween(Motion.Short3, easing = Motion.EmphasizedAccelerate)),
        ) {
            androidx.compose.material3.FilledIconButton(
                doSend,
                // Level with a one-line field (56 dp tall): 4 dp up from its bottom.
                Modifier.padding(bottom = Space.xs).size(Size.target).semantics { contentDescription = sendLabel }.testTag("send"),
                colors = androidx.compose.material3.IconButtonDefaults.filledIconButtonColors(containerColor = scheme.primary, contentColor = scheme.onPrimary),
            ) { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_send, size = 24.dp) }
        }
    }
    if (panel) EmojiPanel(model, panelHeight, onBackspace = { deleteGraphemeBeforeCursor(field) }) { glyph -> insertAtCursor(field, glyph) }
    }
}

/**
 * The chat's name as the composer's label (#502, #692): a picture or server icon, the name, then a lock (or a crossed lock when
 * not encrypted, #859).
 */
@Composable
internal fun ChatLabel(title: String?, dm: Boolean, encrypted: Boolean, tint: Color, room: RoomItem, server: uniffi.morpheus_ffi.ScopeItem?) {
    // (A node of its own: a text field merges what it holds into itself, except the parts that merge their own, so the tests and a screen reader find the name.)
    Row(
        Modifier
            .semantics(mergeDescendants = true) { }
            .testTag(if (title != null) "room-title" else "composer-label"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.xs),
    ) {
        if (title != null) {
            // The picture (a DM), the server's squircle (a channel in a server), or a standalone room's icon (#819), then the name, then a lock or crossed lock; no #.
            val showRoomIcon = !dm && server == null && !room.isVoice && !room.inServer && (room.avatar != null || room.avatarKey != null)
            if (dm || server != null || showRoomIcon) {
                Box(if (showRoomIcon) Modifier.testTag("room-title-icon") else Modifier) {
                    Box(Modifier.clearAndSetSemantics { testTag = "room-title-leading" }) {
                        if (dm) Avatar(room.avatar, title, 16.dp, key = room.avatarKey)
                        else if (server != null) ServerIcon(server.avatar, server.title, 16.dp, key = server.avatarKey)
                        else Avatar(room.avatar, title, 16.dp, key = room.avatarKey)
                    }
                }
            }
        }
        Text(title ?: t("Message"),
            if (title != null) Modifier.weight(1f, fill = false).testTag("room-title-name") else Modifier,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            color = tint,
        )
        if (title != null) {
            // The lock's box is its ink (the 16 dp glyph has 2 to 3 dp of empty room each side), so the gap before it, from the name, is the same
            // Space.xs the picture has: one spacing token for both (#887).
            Box(
                Modifier.width(Space.md).height(16.dp).semantics(mergeDescendants = true) { }.testTag(if (encrypted) "room-title-lock" else "room-title-no-encryption"),
                contentAlignment = Alignment.Center,
            ) {
                GlyphIcon(
                    if (encrypted) dev.morpheus.app.R.drawable.ic_ms_lock else dev.morpheus.app.R.drawable.ic_ms_no_encryption,
                    Modifier.requiredSize(16.dp),
                    size = 16.dp,
                    tint = if (encrypted) tint else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

/**
 * The composer and the button row under it stand on the room's own background: neither the dock nor the row has a fill of
 * its own, and the room draws the page's colour solid behind them, from 8 dp above the field down (#534, #851, #913).
 */
@Composable
internal fun ComposerDock(content: @Composable () -> Unit) {
    Column(Modifier.fillMaxWidth()) { content() }
}

/** Call, Search, Pins and Info as a row of Material 3 assist chips under the composer (#502). Each chip is as wide as its own words, so no label is ever cut; when the four do not fit (a 320 dp phone) the row scrolls sideways to bring them in. It slides away on the motion tokens (emphasized, medium 2 in and short 4 out). */
@Composable
internal fun ChatActions(visible: Boolean, encrypted: Boolean, onCall: () -> Unit, onSearch: () -> Unit, onPins: () -> Unit, onInfo: () -> Unit) {
    // The chips, their ids, labels and icons come from the core (#963, #966): the Info chip carries the room's lock, closed when it is encrypted.
    val chips = remember(encrypted) { uniffi.morpheus_ffi.screenChatChips(encrypted).sections.first().items }
    // The row is drawn where it rests the very first time, never animated in: a chat composed as it slides in (a swipe from the list,
    // #852) must not grow its pills or take the timeline's room mid-swipe. Once there, a change still slides it away and back (#502).
    val shown = androidx.compose.runtime.remember { androidx.compose.animation.core.MutableTransitionState(visible) }
    shown.targetState = visible
    // The row scrolls sideways, so a drag that starts on it is the row's to scroll, never the chat's to swipe away (#870).
    DisposableEffect(Unit) { onDispose { SwipeTouch.setHorizontalScrollerBounds(null) } }
    androidx.compose.animation.AnimatedVisibility(
        shown,
        enter = androidx.compose.animation.slideInVertically(androidx.compose.animation.core.tween(Motion.Medium2, easing = Motion.EmphasizedDecelerate)) { it } +
            androidx.compose.animation.expandVertically(androidx.compose.animation.core.tween(Motion.Medium2, easing = Motion.EmphasizedDecelerate)),
        exit = androidx.compose.animation.slideOutVertically(androidx.compose.animation.core.tween(Motion.Short4, easing = Motion.EmphasizedAccelerate)) { it } +
            androidx.compose.animation.shrinkVertically(androidx.compose.animation.core.tween(Motion.Short4, easing = Motion.EmphasizedAccelerate)),
    ) {
        // The four chips are equal in width and fill the row between the composer pill's own edges (the same 8 dp margins), 8 dp apart, each
        // one's icon and label centred; only when an equal share cannot hold the widest chip's whole label are they as wide as their words
        // and the row scrolls sideways, so no label is ever cut (#888, #870).
        androidx.compose.foundation.layout.BoxWithConstraints {
        val available = constraints.maxWidth
        androidx.compose.ui.layout.Layout(
            {
                for (chip in chips) {
                    ChatAction(
                        when (chip.icon) {
                            uniffi.morpheus_ffi.ScreenIcon.PHONE -> dev.morpheus.app.R.drawable.ic_ms_call
                            uniffi.morpheus_ffi.ScreenIcon.SEARCH -> dev.morpheus.app.R.drawable.ic_ms_search
                            uniffi.morpheus_ffi.ScreenIcon.PIN -> dev.morpheus.app.R.drawable.ic_ms_keep
                            uniffi.morpheus_ffi.ScreenIcon.LOCK -> dev.morpheus.app.R.drawable.ic_ms_lock
                            uniffi.morpheus_ffi.ScreenIcon.LOCK_OPEN -> dev.morpheus.app.R.drawable.ic_ms_lock_open
                            else -> dev.morpheus.app.R.drawable.ic_ms_info
                        },
                        chip.label, chip.id,
                        when (chip.id) { "call-button" -> onCall; "search-button" -> onSearch; "pinned-button" -> onPins; else -> onInfo },
                    )
                }
            },
            Modifier.fillMaxWidth()
                .horizontalScroll(rememberScrollState())
                .onGloballyPositioned { SwipeTouch.setHorizontalScrollerBounds(it.boundsInRoot()) }
                .padding(bottom = Space.sm)
                .testTag("chat-actions"),
        ) { measurables, _ ->
            val gap = Space.sm.roundToPx()
            val edge = Space.sm.roundToPx()
            val height = Size.target.roundToPx()
            val natural = measurables.map { it.maxIntrinsicWidth(height) }
            val share = (available - 2 * edge - gap * (measurables.size - 1)) / measurables.size
            val fits = natural.max() <= share
            // (The leftover pixels go to the first chips, so the row ends exactly at the pill's right edge; the scrolling case keeps the roomier chip it always had.)
            val extra = if (fits) available - 2 * edge - gap * (measurables.size - 1) - share * measurables.size else 0
            val widths = if (fits) List(measurables.size) { share + if (it < extra) 1 else 0 } else natural.map { it + edge }
            val total = if (fits) available else edge * 2 + widths.sum() + gap * (measurables.size - 1)
            val placeables = measurables.mapIndexed { i, m -> m.measure(androidx.compose.ui.unit.Constraints.fixed(widths[i], height)) }
            layout(total, height) {
                var x = edge
                placeables.forEach { it.placeRelative(x, 0); x += it.width + gap }
            }
        }
        }
    }
}

/** One of the row's chips: a Material 3 tonal pill with its icon and label centred in it, a 48 dp tap target (#870). */
@Composable
private fun ChatAction(@androidx.annotation.DrawableRes icon: Int, label: String, tag: String, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        modifier = Modifier.testTag(tag),
        // The look the row had (#502): a filled tonal pill, its radius half its height (the concentric rule's end cap), no outline.
        shape = CircleShape,
        color = ComposerColours.fill(MaterialTheme.colorScheme),
        contentColor = ComposerColours.text(MaterialTheme.colorScheme),
    ) {
        Row(
            Modifier.padding(horizontal = Space.sm),
            horizontalArrangement = Arrangement.spacedBy(Space.sm, Alignment.CenterHorizontally),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            GlyphIcon(icon, Modifier.testTag("$tag-icon"), size = 20.dp)
            Text(label, Modifier.testTag("$tag-label"), maxLines = 1, style = MaterialTheme.typography.labelLarge)
        }
    }
}
/**
 * A room as the phone has it: the chat alone, and a swipe either way takes it back to its list (the DMs for a DM, Servers for a
 * channel), the chat following the finger off the screen (#469, #464). A thread has no swipe. Nothing opens the member list by swipe.
 */
@Composable
private fun RoomPages(app: AppModel, room: RoomItem, panes: Boolean, isDm: Boolean, chat: @Composable () -> Unit) {
    if (!panes) {
        chat()
        return
    }
    val view = androidx.compose.ui.platform.LocalView.current
    val drag = remember { SwipeDrag(view) }
    val dragScope = androidx.compose.runtime.rememberCoroutineScope()
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val scrollWatch = remember { VerticalScrollWatch() }
    // The chat's own inset reading, taken when the swipe begins: the composition's copy would be the one from when this
    // gesture handler was made (it does not restart with every keyboard frame), so the window is asked at the moment (#835).
    fun safeBottomNow(): Int {
        val insets = androidx.core.view.ViewCompat.getRootWindowInsets(view) ?: return 0
        val mask = androidx.core.view.WindowInsetsCompat.Type.systemBars() or
            androidx.core.view.WindowInsetsCompat.Type.displayCutout() or
            androidx.core.view.WindowInsetsCompat.Type.ime()
        return insets.getInsets(mask).bottom
    }
    fun barsBottomNow(): Int {
        val insets = androidx.core.view.ViewCompat.getRootWindowInsets(view) ?: return 0
        val mask = androidx.core.view.WindowInsetsCompat.Type.systemBars() or androidx.core.view.WindowInsetsCompat.Type.displayCutout()
        return insets.getInsets(mask).bottom
    }
    Box(Modifier.fillMaxSize().testTag("room-pager").onGloballyPositioned { SwipeTouch.setPaneOrigin(it.positionInRoot()) }.nestedScroll(scrollWatch).pointerInput(Unit) {
        detectSidewaysDrags(scrollWatch,
            onDragStart = {
                drag.start()
                app.slide.dragging = true
                // The keyboard goes as the swipe begins, not when it ends: the list coming in is laid out at its full height
                // before it shows, and the chat keeps that space (Root), so neither pane re-lays-out during the swipe (#835).
                app.slide.leavingInset = safeBottomNow()
                app.slide.leavingBase = barsBottomNow()
                app.slide.leaving = true
                // Only the keyboard goes: the box keeps the focus, or the label floats back inside it and the whole composer
                // (and the list above it) re-lays-out while the chat is on its way out (#835).
                keyboard?.hide()
                dev.morpheus.app.AppState.imeHiddenAt = android.os.SystemClock.uptimeMillis()
                dev.morpheus.app.AppState.imeHidden++
            },
            onDragEnd = {
                if (drag.commits(size.width.toFloat())) {
                    // (The keyboard went with the start of the swipe.)
                    app.selectTab(if (uniffi.morpheus_ffi.chatListIsDms(isDm)) dev.morpheus.app.Tab.Dms else dev.morpheus.app.Tab.Servers)
                } else {
                    app.slide.leaveSign = 0
                    // It came back: the chat is not leaving after all (#835).
                    app.slide.leaving = false
                }
                app.slide.dragging = false
            },
            onDragCancel = { drag.cancel(); app.slide.leaveSign = 0; app.slide.dragging = false; app.slide.leaving = false },
        ) { change, amount ->
            drag.move(change, amount)
            // The chat goes the way the finger goes, whichever that is.
            if (drag.total != 0f) app.slide.leaveSign = if (drag.total < 0f) -1 else 1
            dragScope.launch { app.slide.f.snapTo((1f - kotlin.math.abs(drag.total) / size.width).coerceIn(0f, 1f)) }
        }
    }.pointerInput(Unit) {
        // The finger leaving the chat: what the keyboard's lags are measured from (the debug bridge reports them, #379).
        awaitPointerEventScope {
            while (true) {
                val event = awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                if (event.changes.none { it.pressed }) dev.morpheus.app.AppState.imeLiftAt = android.os.SystemClock.uptimeMillis()
            }
        }
    }) { chat() }
}

/**
 * The NEW divider that leaves the rows (a send, a read) is kept for a moment, marked `leaving`, so it fades out where it was (#1029); the rows it is merged into are
 * the timeline's, in chronological order. It is a plain holder read while composing (the `tick` is the one state: it makes the list again when the divider is dropped).
 */
private class NewKeeper {
    val tick = androidx.compose.runtime.mutableIntStateOf(0)
    var leaving = false
        private set
    private var hadNew = false
    private var at = -1
    private var oldest: String? = null
    fun merge(rows: List<TimelineRow>): List<TimelineRow> {
        val real = rows.indexOfFirst { it is TimelineRow.New }
        val oldestNow = rows.firstOrNull()?.let { rowKey(it) }
        if (real >= 0) { leaving = false; hadNew = true; at = real; oldest = oldestNow; return rows }
        if (!leaving && hadNew && oldestNow == oldest) leaving = true
        hadNew = false
        oldest = oldestNow
        return if (leaving) rows.toMutableList().apply { add(at.coerceIn(0, size), TimelineRow.New) } else rows
    }
    fun drop() { if (leaving) { leaving = false; tick.intValue += 1 } }
}

/**
 * The animation spec of the timeline rows' moves (#1029): a tween while armed, a snap otherwise. It is armed for a change of the rows that is not older history
 * landing (the oldest row is the same) while the list rests at the newest end (never while it is scrolled away or moving), for the next 400 ms; the spec is chosen when a move starts, so the keyboard's room and a scroll (no change of rows) never glide.
 */
private class MoveGate : androidx.compose.animation.core.FiniteAnimationSpec<androidx.compose.ui.unit.IntOffset> {
    @Volatile var armed = false
    private var oldest: String? = null
    private var seen: List<TimelineRow>? = null
    private val glide = androidx.compose.animation.core.tween<androidx.compose.ui.unit.IntOffset>(Motion.Short4, easing = Motion.Standard)
    private val jump = androidx.compose.animation.core.snap<androidx.compose.ui.unit.IntOffset>()
    fun observe(oldestNow: String?, rows: List<TimelineRow>, atNewestEnd: Boolean) {
        if (seen === rows) return
        armed = seen != null && oldestNow == oldest && atNewestEnd
        oldest = oldestNow
        seen = rows
    }
    fun disarm() { armed = false }
    override fun <V : androidx.compose.animation.core.AnimationVector> vectorize(converter: androidx.compose.animation.core.TwoWayConverter<androidx.compose.ui.unit.IntOffset, V>) =
        (if (armed) glide else jump).vectorize(converter)
}

/**
 * Where each room's floating composer last rested, in px: the room's bottom edge less the top of the composer's pill (#908). A
 * room composed again (a peek after a tap, a swipe back in) is drawn from its first frame with the timeline already resting
 * where it will: the rest is measured in that room's first layout, which is one frame after the frame it has to be right in.
 */
private object ComposerRest {
    private val rests = HashMap<String, Float>()

    fun of(room: String): Float = rests[room] ?: 0f

    fun put(room: String, rest: Float) { rests[room] = rest }
}

/**
 * The messages a chat has drawn with their name header (#924, #922): a row drawn with a header keeps it, and a chat drawn again
 * (a peek under the finger, a swipe back in) draws the header it rested with, so the row keeps its height and nothing in the pane
 * moves as it comes in. Keyed by the message's event id, which is the same in every timeline the chat is opened in (the
 * timeline's own item id is a per-timeline counter, so the same event gets a new one on a re-open); a message still sending has
 * none, and its key is stable enough until the server's echo brings one. The oldest keys go once a long run has kept a few
 * thousand, so the map cannot grow without end.
 */
private object ArrivedRows { val done = HashSet<String>() }

private object DrawnHeaders {
    private const val KEEP = 4096
    private val keys = java.util.LinkedHashSet<String>()

    fun has(key: String): Boolean = keys.contains(key)

    fun add(key: String) {
        if (keys.add(key) && keys.size > KEEP) keys.remove(keys.iterator().next())
    }
}

/**
 * The text measure each message's body was last drawn with (#922): whether the read-receipt faces fit beside the last line is
 * decided from the text's width and its last line's width, which only a layout gives. A row drawn again (a chat a swipe brings
 * back is composed anew, and a timeline reopened gives every event a new item id) measured null on its first frame, so its faces
 * dropped to an overlay and the row under the finger changed height by 23 dp. The measure is kept for the run by the message's
 * event id (the same in every timeline) and the body it was measured from, so an edit is measured again.
 */
private object BodyLayouts {
    private const val KEEP = 4096

    private class Measured(val body: Any, val available: Float, val lastLine: Float)

    private val kept = object : java.util.LinkedHashMap<String, Measured>() {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Measured>): Boolean = size > KEEP
    }

    /** (the width the text had, the width of its last line) as it was last drawn, when it was the same body. */
    fun of(id: String, body: Any): Pair<Float, Float>? =
        kept[id]?.takeIf { it.body == body }?.let { it.available to it.lastLine }

    fun put(id: String, body: Any, measured: Pair<Float, Float>) {
        val old = kept[id]
        if (old != null && old.body == body && old.available == measured.first && old.lastLine == measured.second) return
        kept[id] = Measured(body, measured.first, measured.second)
    }
}

/** The unsent text of each chat and thread, with the cursor or selection it was left with (kept while the app runs). */
private object Drafts {
    private val kept = HashMap<String, androidx.compose.ui.text.input.TextFieldValue>()
    private var prefs: android.content.SharedPreferences? = null

    /** The drafts are kept on the disk too, so a process the system killed in the background comes back with what was typed (#581). */
    fun attach(context: android.content.Context) {
        if (prefs == null) prefs = context.applicationContext.getSharedPreferences("drafts", android.content.Context.MODE_PRIVATE)
    }

    fun get(key: String) = kept[key] ?: prefs?.getString(key, null)?.let { androidx.compose.ui.text.input.TextFieldValue(it, androidx.compose.ui.text.TextRange(it.length)) } ?: androidx.compose.ui.text.input.TextFieldValue("")

    fun put(key: String, value: androidx.compose.ui.text.input.TextFieldValue) {
        if (value.text.isEmpty()) kept.remove(key) else kept[key] = value
        prefs?.edit()?.apply { if (value.text.isEmpty()) remove(key) else putString(key, value.text) }?.apply()
    }
}

/** The bar over the message box that says what it is for (a reply, an edit): the screen's width, an icon, one line, a close button.
 *  The close is measured first and never moves; a caller's text takes the space left with `Modifier.weight(1f)` (#833). */
@Composable
internal fun ComposerBanner(@androidx.annotation.DrawableRes icon: Int, barTag: String, closeDescription: String, closeTag: String, onClose: () -> Unit, content: @Composable RowScope.() -> Unit) {
    val ink = MaterialTheme.colorScheme.onSurfaceVariant
    // Opaque, in the composer's own background — the chat page's surface, which the room draws behind the field and the chips
    // (#913) — so the banner, the field and the chips are one block with no darker band between them: messages scroll up to the
    // block's top edge and never show through it (#886, #851). It keeps the field's own 8 dp below it (#915), so the banner has
    // the same gap above it (to the background's top edge) as below it (to the field).
    SurfaceRow(
        Modifier.fadeInOnce().fillMaxWidth().padding(bottom = Space.sm).testTag(barTag),
        color = MaterialTheme.colorScheme.surface,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
        fill = false,
        contentModifier = Modifier.padding(start = Space.lg),
    ) {
        GlyphIcon(icon, Modifier.testTag("$barTag-icon"), size = 20.dp, tint = ink)
        content()
        IconAction(dev.morpheus.app.R.drawable.ic_ms_close, closeDescription, closeTag, onClose, tint = ink)
    }
}

/**
 * Who has read up to a message (#483): a row of small pictures at its bottom edge, overlapping, at the right, with "+N" past a few. Its description says "Seen by ..."
 * (what a screen reader and the tests read). A tap lists the names, one under the other; another tap folds it.
 */
@Composable
private fun ReadReceipts(readers: List<String>, modifier: Modifier = Modifier, inShieldColumn: Boolean = false) {
    val names by People.names.collectAsState()
    val avatars by People.avatars.collectAsState()
    val room = LocalProfileRoom.current
    readers.forEach { People.want(it, room) }
    var open by remember { mutableStateOf(false) }
    val seen = t("Seen by %{names}", "names" to readers.joinToString(", ") { People.nameOf(it, names) })
    val face = uniffi.morpheus_ffi.stateRowHeight().dp
    val faceScale = face.value / Size.avatarSm.value
    val countStyle = MaterialTheme.typography.labelSmall
    val shown = readers.take(MAX_FACES)
    // #1029: a face that was there when the row was drawn rests; one that comes while it is on screen fades in.
    val restingFaces = remember { readers.toSet() }
    // #869: one reader's face sits in the shield's column. The shield starts a row gap past the content and is 16 dp
    // wide, so the face (as wide as a state row) moves right by that gap, half the shield and half of itself.
    // With two or more faces (#893) the stack shifts the same way, so its rightmost face is where a single face is and the rest stack to its left.
    val shieldShift = if (inShieldColumn) shieldFaceShift(readers.size) else 0.dp
    // No height of its own: the faces end at the message's bottom edge.
    Box(modifier.fillMaxWidth().height(0.dp).wrapContentHeight(Alignment.Bottom, unbounded = true).offset(x = shieldShift), contentAlignment = Alignment.BottomEnd) {
        Row(
            Modifier.clip(CircleShape).pointerInput(readers) { detectTapGestures { open = !open } }.semantics { contentDescription = seen; onClick("Show who has seen it") { open = !open; true } }.testTag("read-by"),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(-(Space.xs * faceScale)),
        ) {
            // The overlap and ring scale with the faces.
            shown.forEach { id ->
                Avatar(avatars[id], People.nameOf(id, names), face, Modifier.fadeInUnless(id in restingFaces).border(1.dp * faceScale, MaterialTheme.colorScheme.background, CircleShape).testTag("read-face-$id"), key = null)
            }
            if (readers.size > shown.size) Text("+${readers.size - shown.size}", Modifier.padding(start = Space.xs * faceScale), color = MaterialTheme.colorScheme.onSurfaceVariant, style = countStyle.copy(fontSize = countStyle.fontSize * faceScale))
        }
        if (open) PeopleSheet("read-by-sheet", listOf(PeopleGroup("seen", "", readers)), room = room) { open = false }
    }
}

/** The faces on their own line under a message whose last line leaves no room (#821). */
@Composable
private fun ReadReceiptsBelow(readers: List<String>, modifier: Modifier = Modifier) {
    val names by People.names.collectAsState()
    val avatars by People.avatars.collectAsState()
    val room = LocalProfileRoom.current
    readers.forEach { People.want(it, room) }
    var open by remember { mutableStateOf(false) }
    val seen = t("Seen by %{names}", "names" to readers.joinToString(", ") { People.nameOf(it, names) })
    val face = uniffi.morpheus_ffi.stateRowHeight().dp
    val faceScale = face.value / Size.avatarSm.value
    val countStyle = MaterialTheme.typography.labelSmall
    val shown = readers.take(MAX_FACES)
    // #1029: a face that was there when the row was drawn rests; one that comes while it is on screen fades in.
    val restingFaces = remember { readers.toSet() }
    Box(modifier) {
        Row(
            Modifier.clip(CircleShape).pointerInput(readers) { detectTapGestures { open = !open } }.semantics { contentDescription = seen; onClick("Show who has seen it") { open = !open; true } }.testTag("read-by"),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(-(Space.xs * faceScale)),
        ) {
            shown.forEach { id ->
                Avatar(avatars[id], People.nameOf(id, names), face, Modifier.fadeInUnless(id in restingFaces).border(1.dp * faceScale, MaterialTheme.colorScheme.background, CircleShape).testTag("read-face-$id"), key = null)
            }
            if (readers.size > shown.size) Text("+${readers.size - shown.size}", Modifier.padding(start = Space.xs * faceScale), color = MaterialTheme.colorScheme.onSurfaceVariant, style = countStyle.copy(fontSize = countStyle.fontSize * faceScale))
        }
        if (open) PeopleSheet("read-by-sheet", listOf(PeopleGroup("seen", "", readers)), room = room) { open = false }
    }
}

/** How wide the faces are (their overlap and the "+N" included), for the space they must not take from the text. */
@Composable
private fun receiptsWidth(readers: List<String>): androidx.compose.ui.unit.Dp {
    if (readers.isEmpty()) return 0.dp
    val face = uniffi.morpheus_ffi.stateRowHeight().dp
    val faceScale = face.value / Size.avatarSm.value
    val shown = minOf(readers.size, MAX_FACES)
    var width = face + (-(face - Space.xs * faceScale)) * (shown - 1).toFloat()
    if (readers.size > shown) {
        val count = MaterialTheme.typography.labelSmall.fontSize.value * faceScale
        width += Space.xs * faceScale + (count * 2.5f).dp
    }
    return width
}

private const val MAX_FACES = 5

/** The tallest the keyboard has been in this run, in px above the navigation bar: what the emoji panel is as tall as. */
private object KeyboardHeight {
    var px = 0
}

/** Tracks the keyboard space kept as scrollable bottom padding when a scroll hides the keyboard (#849). */
// The room above the timeline's first message (#931): the most it may be, in px (-1: all of it), and where the first message was last seen.
private class TopRoomHolder {
    var capPx by androidx.compose.runtime.mutableIntStateOf(-1)
    var listTop = 0f
    var lastGap: Float? = null
}

private class KeyboardSpaceHolder {
    var keeping = false
    var anchorHeight = 0
    var anchorInsetPx = 0f
    var lastHeight = 0
    var lastInsetPx = 0f
    var extraBottomPx = 0
    var resetTick by androidx.compose.runtime.mutableIntStateOf(0)
    // How far the list has been scrolled towards older messages since the keyboard's space was kept, in px.
    var scrolledOlderPx = 0f
    // What scrolling has taken off the kept space so far (#906): it only grows until the space is gone.
    var takenPx = 0
    var sawGone = false
}


/** Children spread edge to edge across the row's width, never closer than `minGap`: with no room to spare they sit `minGap` apart, side by side. */
private class SpreadWithMinGap(private val minGap: androidx.compose.ui.unit.Dp) : Arrangement.Horizontal {
    // The row sizes itself to its children plus this much between them, so with no room to spare the chips are laid out side by side, a gap apart.
    override val spacing = minGap
    override fun androidx.compose.ui.unit.Density.arrange(totalSize: Int, sizes: IntArray, layoutDirection: androidx.compose.ui.unit.LayoutDirection, outPositions: IntArray) {
        val gaps = (sizes.size - 1).coerceAtLeast(1)
        val gap = maxOf(minGap.roundToPx().toFloat(), (totalSize - sizes.sum()).toFloat() / gaps)
        var x = 0f
        sizes.forEachIndexed { i, size -> outPositions[i] = Math.round(x); x += size + gap }
    }
}

/** The emoji panel's pick: exactly `glyph` in at the cursor (a selection is replaced), the caret right after it, and nothing else — no space before it or after it (#916). */
private fun insertAtCursor(field: androidx.compose.foundation.text.input.TextFieldState, glyph: String) {
    field.edit {
        val start = selection.min
        val end = selection.max
        replace(start, end, glyph)
        if (glyph.isNotEmpty()) placeCursorAfterCharAt(start + glyph.length - 1)
    }
}

/** Backspace in the composer: the selected range, or else the whole grapheme (an emoji with its skin tone, a ZWJ sequence, a flag) before the cursor (#890). */
private fun deleteGraphemeBeforeCursor(field: androidx.compose.foundation.text.input.TextFieldState) {
    field.edit {
        if (!selection.collapsed) {
            delete(selection.min, selection.max)
        } else if (selection.start > 0) {
            val breaks = android.icu.text.BreakIterator.getCharacterInstance()
            breaks.setText(toString())
            val start = breaks.preceding(selection.start).let { if (it == android.icu.text.BreakIterator.DONE) selection.start - 1 else it }
            delete(start, selection.start)
        }
    }
}

/**
 * How far the read-receipt faces move right into the message's shield column (#869, #893): the shield starts a row gap past the content and is
 * 16 dp wide, so the rightmost face (as wide as a state row) is centred there, whether it is alone or the top of a stack. A "+N" after
 * the stack (more than MAX_FACES readers) moves it further, so the last face, not the count, is the one in the column.
 */
@Composable
private fun shieldFaceShift(readers: Int): androidx.compose.ui.unit.Dp {
    val face = uniffi.morpheus_ffi.stateRowHeight().dp
    val faceScale = face.value / Size.avatarSm.value
    var shift = Space.md + Space.sm + face / 2f
    if (readers > MAX_FACES) {
        val count = MaterialTheme.typography.labelSmall.fontSize.value * faceScale
        shift += Space.xs * faceScale + (count * 2.5f).dp
    }
    return shift
}

/**
 * Scrolls `d` px further towards the older messages, asked for the list's next measure (so it can be called from a layout pass): the
 * rows come down by `d`. The first visible row's offset may grow past its own height; the rows' sizes are walked to the right index.
 */
private fun androidx.compose.foundation.lazy.LazyListState.takeBack(d: Int) {
    val visible = layoutInfo.visibleItemsInfo
    var index = firstVisibleItemIndex
    var offset = firstVisibleItemScrollOffset + d
    while (true) {
        val size = visible.firstOrNull { it.index == index }?.size ?: break
        if (offset < size || visible.none { it.index == index + 1 }) break
        offset -= size
        index++
    }
    requestScrollToItem(index, offset)
}

/** How much of a reply's quote strip's layout is given back above and below it (#950): the empty space of the text lines around it. */
private val QuoteTrimTop = 4.dp
private val QuoteTrimBottomInGroup = Space.xs - 2.dp
private val QuoteTrimTopInBubble = Space.xs - 1.dp
private val QuoteTrimBottom = Space.xs - 1.dp
