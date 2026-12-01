package dev.morpheus.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.morpheus.app.AppModel
import dev.morpheus.app.PageRequest
import dev.morpheus.app.sentence
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.DirectoryItem
import uniffi.morpheus_ffi.FriendItem

private enum class Tab(val label: String) {
    Message("Message"), Join("Join"), Create("Create"), Browse("Browse"), Friends("Friends"),
}

/** Ways into a room: message someone, join by address, make a room, browse the directory, friends. */
@Composable
fun NewScreen(app: AppModel) {
    BackHandler { app.closeNew() }
    var tab by remember { mutableStateOf(Tab.Message) }
    var problem by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    /** Runs `block`; a room id it returns is opened; a failure is said in words. */
    fun go(block: suspend () -> String?) {
        if (busy) return
        busy = true
        problem = null
        scope.launch {
            try {
                block()?.let { app.openNewRoom(it) }
            } catch (e: Exception) {
                problem = e.sentence()
            } finally {
                busy = false
            }
        }
    }

    LaunchedEffect(problem) { problem?.let { Toasts.say(it, "new-error", long = true) } }
    ScreenScaffold("new-screen", { TopBar(t("New")) }) { inner ->
      Column(Modifier.fillMaxSize().padding(inner)) {
        // Material 3 tabs that scroll, so every label is whole.
        androidx.compose.material3.ScrollableTabRow(
            selectedTabIndex = Tab.entries.indexOf(tab), edgePadding = Space.sm,
            containerColor = Color.Transparent, contentColor = MaterialTheme.colorScheme.primary,
        ) {
            for (t in Tab.entries) {
                androidx.compose.material3.Tab(
                    selected = t == tab,
                    onClick = { tab = t; problem = null },
                    text = { Text(t.label, maxLines = 1) },
                    modifier = Modifier.testTag("tab-${t.label}"),
                    selectedContentColor = MaterialTheme.colorScheme.primary, unselectedContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            when (tab) {
                Tab.Message -> OneField(
                    "Message someone by their username, or their full Matrix ID for someone on another server.",
                    "Username or @name:server", "Message", busy,
                ) { typed -> go { app.morpheus.startDm(typed) } }
                Tab.Join -> OneField(
                    "A room's alias, its room ID, or a matrix.to or matrix: link.",
                    "#room:server", "Join", busy,
                ) { typed ->
                    // The room is looked at first, as the desktop's Join by address shows it: its preview, with Join (or Ask to join) on it.
                    // What is not an address (or a link) is said here, and the screen stays.
                    go { app.morpheus.addressLink(typed).let { link -> app.closeNew(); app.openMatrixLink(link) }; null }
                }
                Tab.Create -> CreateRoom(app, busy, { name, topic, space, voice -> go { app.morpheus.createChannel(name, topic, space, voice) } }, Modifier.weight(1f))
                Tab.Browse -> Browse(app, busy) { id, via -> go { app.morpheus.joinPublic(id, via); id } }
                Tab.Friends -> Friends(app) { user -> go { app.morpheus.startDm(user) } }
            }
            // (a server is a page of its own, as the desktop's dialog is)
            if (tab == Tab.Create) TextButton({ app.closeNew(); app.openPage(PageRequest("create-server", "", "")) }, Modifier.testTag("create-server-button")) { Text(t("Create a server instead")) }
        }
      }
    }
}

@Composable
private fun OneField(hint: String, placeholder: String, button: String, busy: Boolean, onSubmit: (String) -> Unit) {
    var text by remember { mutableStateOf("") }
    Text(hint, color = Palette.Muted, style = MaterialTheme.typography.bodyMedium)
    OutlinedTextField(
        text, { text = it },
        Modifier.fillMaxWidth().testTag("new-input"),
        placeholder = { Text(placeholder) },
        singleLine = true,
    )
    Button({ onSubmit(text.trim()) }, Modifier.testTag("new-submit"), enabled = text.isNotBlank() && !busy) {
        Text(if (busy) "…" else button)
    }
}

/** Discover (#427): the public rooms and spaces of several servers' directories at once, merged; each directory switched on or off, more typed in, more loaded a page at a time. */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun Browse(app: AppModel, busy: Boolean, onJoin: (String, String?) -> Unit) {
    val discover = remember { app.morpheus.discoverSession() }
    var term by remember { mutableStateOf("") }
    var view by remember { mutableStateOf<uniffi.morpheus_ffi.DiscoverView?>(null) }
    var directories by remember { mutableStateOf(discover.directories()) }
    var typedServer by remember { mutableStateOf("") }
    var serverError by remember { mutableStateOf<String?>(null) }
    var round by remember { mutableIntStateOf(0) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(term, round) {
        kotlinx.coroutines.delay(300)
        val start = discover.beginSearch(term.trim())
        view = discover.current()
        kotlinx.coroutines.coroutineScope { for (server in start.servers) launch { view = discover.askDirectory(start.generation, server) } }
    }
    SearchField(term, { term = it }, t("Search public rooms and spaces"), "directory-search")
    androidx.compose.foundation.layout.FlowRow(Modifier.testTag("directory-servers"), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (choice in directories) {
            androidx.compose.material3.FilterChip(choice.on, { discover.toggleDirectory(choice.server); directories = discover.directories(); round++ }, { Text(choice.server) }, Modifier.testTag("directory-server-${choice.server}"))
        }
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(typedServer, { typedServer = it }, Modifier.weight(1f).testTag("discover-server"), placeholder = { Text(t("Add a server, e.g. matrix.org")) }, singleLine = true)
        TextButton({
            try { discover.addDirectory(typedServer); typedServer = ""; serverError = null; directories = discover.directories(); round++ } catch (e: Exception) { serverError = e.sentence() }
        }, Modifier.testTag("discover-server-add"), enabled = typedServer.isNotBlank()) { Text(t("Add")) }
    }
    serverError?.let { Text(it, Modifier.testTag("discover-server-error"), color = Palette.Danger, style = MaterialTheme.typography.bodyMedium) }
    val shown = view
    shown?.errors?.forEach { Text(it, Modifier.testTag("discover-error"), color = Palette.Muted, style = MaterialTheme.typography.bodySmall) }
    if (shown != null && shown.entries.isEmpty() && !shown.loading) Text(t("No public rooms found."), color = Palette.Muted, style = MaterialTheme.typography.bodyLarge)
    val directoryList = androidx.compose.foundation.lazy.rememberLazyListState()
    LazyColumn(Modifier.stretch(directoryList).testTag("directory"), state = directoryList) {
        items(shown?.entries.orEmpty(), key = { it.id }) { room ->
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                androidx.compose.material3.ListItem(
                    headlineContent = { Text(room.name, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.testTag("directory-name")) },
                    modifier = Modifier.weight(1f),
                    supportingContent = { Text(listOfNotNull(if (room.isSpace) t("Server") else null, room.members, room.topic, room.servers).joinToString(" · "), maxLines = 2, overflow = TextOverflow.Ellipsis) },
                    colors = androidx.compose.material3.ListItemDefaults.colors(containerColor = Color.Transparent),
                )
                TextButton({ onJoin(room.id, room.via.ifBlank { null }) }, Modifier.testTag("join-${room.name}"), enabled = !busy) { Text(t("Join")) }
            }
        }
        if (shown?.hasMore == true && !shown.loading) item(key = "more") {
            TextButton({
                scope.launch {
                    val start = discover.beginMore()
                    kotlinx.coroutines.coroutineScope { for (server in start.servers) launch { view = discover.askDirectory(start.generation, server) } }
                }
            }, Modifier.testTag("discover-more")) { Text(t("Load more")) }
        }
    }
}

@Composable
private fun Friends(app: AppModel, onMessage: (String) -> Unit) {
    var friends by remember { mutableStateOf<List<FriendItem>?>(null) }
    var typed by remember { mutableStateOf("") }
    var failure by remember { mutableStateOf<String?>(null) }
    var round by remember { mutableIntStateOf(0) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(round) {
        try {
            friends = app.morpheus.friends()
        } catch (e: Exception) {
            failure = e.sentence()
        }
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            typed, { typed = it },
            Modifier.weight(1f).testTag("friend-input"),
            placeholder = { Text(t("Add a friend: username or @name:server")) },
            singleLine = true,
        )
        Button({
            scope.launch {
                try {
                    app.morpheus.setFriend(typed.trim(), true)
                    typed = ""
                    failure = null
                    round++
                } catch (e: Exception) {
                    failure = e.sentence()
                }
            }
        }, Modifier.testTag("friend-add"), enabled = typed.isNotBlank()) { Text(t("Add")) }
    }
    // Your own link, for someone to add you (the desktop's "Copy link to your profile"): the phone's share sheet.
    val context = androidx.compose.ui.platform.LocalContext.current
    TextButton({
        val link = "https://matrix.to/#/${dev.morpheus.app.LeftCalls.me}"
        dev.morpheus.app.AppState.lastShare = link
        val send = android.content.Intent(android.content.Intent.ACTION_SEND).setType("text/plain").putExtra(android.content.Intent.EXTRA_TEXT, link)
        context.startActivity(android.content.Intent.createChooser(send, t("Share my profile link")).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK))
    }, Modifier.testTag("share-profile-link")) {
        GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_forward, size = 20.dp)
        Text(t("Share my profile link"), Modifier.padding(start = 8.dp))
    }
    LaunchedEffect(failure) { failure?.let { Toasts.say(it, "friend-error", long = true) } }
    val list = friends
    if (list != null && list.isEmpty()) Text(t("No friends yet"), Modifier.testTag("no-friends"), color = Palette.Muted, style = MaterialTheme.typography.bodyLarge)
    if (list != null && list.isNotEmpty()) Text(t("All friends — %{count}", "count" to list.size.toString()), color = Palette.Muted, style = MaterialTheme.typography.bodySmall)
    val friendsList = androidx.compose.foundation.lazy.rememberLazyListState()
    LazyColumn(Modifier.stretch(friendsList).testTag("friends"), state = friendsList) {
        items(list.orEmpty(), key = { it.userId }) { friend ->
            Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Avatar(friend.avatar, friend.name, 36.dp)
                androidx.compose.material3.ListItem(
                    headlineContent = { Text(friend.name, fontWeight = FontWeight.Bold, maxLines = 1) },
                    modifier = Modifier.weight(1f).clickable { onMessage(friend.userId) }.testTag("friend-${friend.name}"),
                    supportingContent = { Text(friend.subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    colors = androidx.compose.material3.ListItemDefaults.colors(containerColor = Color.Transparent),
                )
                TextButton({
                    scope.launch {
                        try {
                            app.morpheus.setFriend(friend.userId, false)
                            round++
                        } catch (e: Exception) {
                            failure = e.sentence()
                        }
                    }
                }, Modifier.testTag("unfriend-${friend.name}")) { Text(t("Remove")) }
            }
        }
    }
}

/**
 * Create room, as the desktop's dialog has it (#584): the channel type (Text or Voice, each with its words), the name, an optional topic, and the
 * server the room goes in (the open one to start with, or none), with the line that says where it will be.
 */
@Composable
private fun CreateRoom(app: AppModel, busy: Boolean, onCreate: (String, String, String?, Boolean) -> Unit, modifier: Modifier = Modifier) {
    var voice by remember { mutableStateOf(false) }
    var name by remember { mutableStateOf("") }
    var topic by remember { mutableStateOf("") }
    val bar by app.sidebar.collectAsState()
    val servers = bar?.scopes?.filter { it.kind == uniffi.morpheus_ffi.ScopeKind.SERVER }.orEmpty()
    val open = app.scopeKey.collectAsState().value
    var chosen by remember { mutableStateOf<String?>(servers.firstOrNull { it.key == open }?.key) }
    val server = servers.firstOrNull { it.key == chosen }
    val formScroll = androidx.compose.foundation.rememberScrollState()
    Column(modifier.stretch(formScroll).verticalScroll(formScroll), verticalArrangement = Arrangement.spacedBy(12.dp)) {
    Text(t("CHANNEL TYPE"), color = Palette.Muted, style = MaterialTheme.typography.labelMedium)
    ChoiceRow(t("Text"), !voice, "create-type-text", supporting = t("Send messages, pictures and files")) { voice = false }
    ChoiceRow(t("Voice"), voice, "create-type-voice", supporting = t("Hang out with voice, video and screen share")) { voice = true }
    OutlinedTextField(name, { name = it }, Modifier.fillMaxWidth().testTag("new-input"), label = { Text(t("Name")) }, singleLine = true)
    OutlinedTextField(topic, { topic = it }, Modifier.fillMaxWidth().testTag("new-topic"), label = { Text(t("Topic (optional)")) }, singleLine = true)
    Text(
        if (server != null) t("In the %{space} space.", "space" to server.title) else t("Not in any space."),
        Modifier.testTag("create-scope"), color = Palette.Muted, style = MaterialTheme.typography.bodyMedium,
    )
    if (servers.isNotEmpty()) {
        ChoiceRow(t("Not in any space."), server == null, "create-in-none") { chosen = null }
        for (s in servers) ChoiceRow(s.title, chosen == s.key, "create-in-${s.title}") { chosen = s.key }
    }
    Button({ onCreate(name.trim(), topic.trim(), server?.key?.removePrefix("space:"), voice) }, Modifier.testTag("new-submit"), enabled = name.isNotBlank() && !busy) {
        Text(if (busy) "…" else t("Create"))
    }
    }
}
