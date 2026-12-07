package dev.morpheus.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.morpheus_ffi.SwitcherKind

/**
 * The quick switcher (#500, #455): the desktop's Ctrl+K over every room, DM, server and command, as the bottom search bar of a list opens it. The
 * input stays at the bottom, right above the keyboard, and the results stand above it with the best one at the bottom, next to the thumb. The
 * matching and the order are the core's (`switcher_search`, view-model `switcher`).
 */
@Composable
fun QuickFind(model: AppModel, modifier: Modifier = Modifier, settings: Boolean = false, share: Boolean = false) {
    var query by remember { mutableStateOf("") }
    val sidebar by model.sidebar.collectAsState()
    var hits by remember { mutableStateOf(emptyList<uniffi.morpheus_ffi.SwitcherHit>()) }
    LaunchedEffect(query, sidebar) { hits = withContext(Dispatchers.Default) { if (settings) model.settingsSearch(query) else if (share) model.switcherSearch(query).filter { it.kind == SwitcherKind.CHANNEL || it.kind == SwitcherKind.DM } else model.switcherSearch(query) } }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) {
        delay(50)
        runCatching { focus.requestFocus() }
        keyboard?.show()
    }
    BackHandler { if (share) dev.morpheus.app.ShareInbox.cancel() else if (settings) model.closeSettingsSearch() else model.closeSwitcher() }
    // Whatever it opened, the keyboard goes with the switcher (opening a chat never raises it, #480).
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { keyboard?.hide() } }
    // The best result stays at the bottom, in view, as the query changes.
    val list = rememberLazyListState()
    LaunchedEffect(query, hits.map { it.id + it.label }) { list.scrollToItem(0) }
    // The results may be scrolled until the last one is about half way down the screen, where a thumb reaches (#511): half the list's height of room above it.
    var half by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    Column(modifier.fillMaxSize().background(MaterialTheme.colorScheme.background).imePadding().testTag("switcher")) {
        LazyColumn(
            Modifier.stretch(list).weight(1f).fillMaxWidth().onSizeChanged { half = it.height / 2f }.testTag("switcher-results"), state = list, reverseLayout = true,
            contentPadding = PaddingValues(top = with(androidx.compose.ui.platform.LocalDensity.current) { half.toDp() }),
        ) {
            if (hits.isEmpty() && query.isNotBlank()) item(key = "nothing") {
                Text(t("Nothing matches"), Modifier.fillMaxWidth().padding(Space.lg).testTag("switcher-empty"), color = Palette.Muted, style = MaterialTheme.typography.bodyLarge)
            }
            itemsIndexed(hits, key = { _, it -> it.kind.name + it.id + it.label }) { index, hit ->
                ListRow(
                    hit.label, "switcher-hit-${hit.label}",
                    // The best match, at the bottom, is the one the keyboard's action opens (#514).
                    selected = index == 0,
                    modifier = Modifier.semantics { if (index == 0) stateDescription = t("Best match") },
                    supporting = hit.detail.takeIf { it.isNotEmpty() },
                    leading = { Leading(hit) },
                ) { if (share) dev.morpheus.app.ShareInbox.pick(model, hit.id) else if (settings) model.pickSettingsHit(hit) else model.pickSwitcherHit(hit) }
            }
        }
        SearchField(query, { query = it }, t(if (settings) "Search settings" else if (share) "Search rooms and people" else "Search everything"), "switcher-input", Modifier.padding(horizontal = Space.md, vertical = Space.sm), focus = focus, onSearch = { hits.firstOrNull()?.let { if (share) dev.morpheus.app.ShareInbox.pick(model, it.id) else if (settings) model.pickSettingsHit(it) else model.pickSwitcherHit(it) } })
    }
}

@Composable
private fun Leading(hit: uniffi.morpheus_ffi.SwitcherHit) {
    when (hit.kind) {
        SwitcherKind.SERVER -> ServerIcon(hit.avatar, hit.label, 40.dp, key = hit.avatarKey)
        SwitcherKind.DM -> Avatar(hit.avatar, hit.label, 40.dp, key = hit.avatarKey)
        SwitcherKind.CHANNEL -> GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_tag)
        SwitcherKind.ACTION, SwitcherKind.SETTING -> GlyphIcon(
            when (hit.icon) {
                "plus" -> dev.morpheus.app.R.drawable.ic_ms_add
                "compass" -> dev.morpheus.app.R.drawable.ic_ms_explore
                "message-circle" -> dev.morpheus.app.R.drawable.ic_ms_chat_bubble
                "log-in" -> dev.morpheus.app.R.drawable.ic_ms_login
                "inbox" -> dev.morpheus.app.R.drawable.ic_ms_inbox
                "settings" -> dev.morpheus.app.R.drawable.ic_ms_settings
                else -> if (hit.kind == SwitcherKind.SETTING) dev.morpheus.app.R.drawable.ic_ms_settings else dev.morpheus.app.R.drawable.ic_ms_search
            },
        )
    }
}

/**
 * The inbox the bell opens: invitations waiting, then the rooms with news (mentions first), a tap goes to the room. "Mark read" clears them all.
 * Laid out bottom-first with clear / mark-all-read buttons at the bottom.
 * (Recent mentions beyond what the lists know are #448.)
 */
@Composable
fun InboxScreen(model: AppModel, modifier: Modifier = Modifier) {
    BackHandler { model.closeInbox() }
    val bar by model.sidebar.collectAsState()
    val rooms = bar?.scopes?.flatMap { it.sections }?.flatMap { it.rooms }?.distinctBy { it.id }.orEmpty()
        .filter { !it.muted && (it.unread > 0UL || it.highlights > 0UL) }
        .sortedByDescending { it.highlights }
    ScreenScaffold("inbox-screen", { TopBar(t("Inbox"), onTitle = { model.closeInbox() }) }, modifier) { inner ->
        Column(Modifier.padding(inner).background(MaterialTheme.colorScheme.background).fillMaxSize()) {
            val invites = bar?.invites.orEmpty()
            val mentions by model.mentions.collectAsState()
            if (rooms.isEmpty() && invites.isEmpty() && mentions.isEmpty()) {
                EmptyState(dev.morpheus.app.R.drawable.ic_ms_inbox, t("All caught up"), t("Mentions and unread rooms show here."))
            } else {
                val inboxList = androidx.compose.foundation.lazy.rememberLazyListState()
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                    LazyColumn(
                        Modifier.stretch(inboxList).fillMaxSize().testTag("inbox-list"),
                        state = inboxList,
                        reverseLayout = true,
                        contentPadding = PaddingValues(top = maxHeight / 2),
                    ) {
                        items(invites, key = { "invite-${it.id}" }) { invite ->
                            InviteCard(invite, model)
                        }
                        if (mentions.isNotEmpty()) item(key = "mentions-header") { SectionHeader(t("Mentions")) }
                        items(mentions.size, key = { "mention-${mentions[it].eventId}" }) { index ->
                            val mention = mentions[index]
                            ListRow(mention.headline, "inbox-mention-$index", supporting = mention.body, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_alternate_email) }) { model.openMention(mention) }
                        }
                        items(rooms, key = { it.id }) { room ->
                            ListRow(
                                room.name, "inbox-room-${room.name}",
                                supporting = if (room.highlights > 0UL) t("%{count} mentions", "count" to room.highlights.toString()) else t("%{count} unread", "count" to room.unread.toString()),
                                leading = { if (room.isDm) Avatar(room.avatar, room.name, 40.dp, key = room.avatarKey) else GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_tag) },
                            ) { model.closeInbox(); model.open(room) }
                        }
                    }
                }
                // Bottom actions bar: Mark read button at the bottom
                if (rooms.isNotEmpty() || mentions.isNotEmpty() || invites.isNotEmpty()) {
                    Row(Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.sm), horizontalArrangement = Arrangement.Start) {
                        androidx.compose.material3.FilledTonalButton(
                            onClick = { model.markRoomsRead(rooms.map { it.id }) },
                            modifier = Modifier.testTag("mark-read"),
                        ) {
                            Text(
                                t("Mark read"),
                                style = MaterialTheme.typography.labelLarge,
                            )
                        }
                    }
                }
            }
        }
    }
}
