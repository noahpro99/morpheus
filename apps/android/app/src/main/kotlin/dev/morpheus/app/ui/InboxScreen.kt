package dev.morpheus.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import uniffi.morpheus_ffi.InviteItem
import uniffi.morpheus_ffi.MentionItem
import uniffi.morpheus_ffi.RoomItem

// The Inbox the bell opens (#880): Material 3 list items in the same titled, rounded groups as Settings, on the one page colour
// a Settings page has — the groups are the page's only containers and nothing sits on top of it (#896, #907). From the bottom,
// where the thumb is: the invitations waiting for an answer, the messages that mentioned you, the rooms with news; each group's
// newest row at its foot, its title above it. "Mark read" rests at the bottom. The rows are the shared ones (ListRow,
// SettingsGroup, SettingsButton), the colours the theme's roles, the type its typography.

/**
 * The inbox: invitations (answered here with Accept and Decline), the mentions since the app started (a tap opens the message's chat)
 * and the rooms with unread messages. Skeleton rows while the lists load, the shared empty state when there is nothing.
 */
@Composable
fun InboxScreen(model: AppModel, modifier: Modifier = Modifier) {
    BackHandler { model.closeInbox() }
    val bar by model.sidebar.collectAsState()
    val mentions by model.mentions.collectAsState()
    val known = bar?.scopes?.flatMap { it.sections }?.flatMap { it.rooms }?.distinctBy { it.id }.orEmpty()
    val rooms = known.filter { !it.muted && (it.unread > 0UL || it.highlights > 0UL) }.sortedByDescending { it.highlights }
    val invites = bar?.invites.orEmpty()
    // No title bar, and no surface of its own: the one page colour a Settings page has (#896, #907).
    ScreenScaffold("inbox-screen", {}, modifier) { inner ->
        Column(Modifier.padding(inner).fillMaxSize()) {
            val nothing = rooms.isEmpty() && invites.isEmpty() && mentions.isEmpty()
            if (nothing && bar?.loaded != true) {
                // The lists are still coming: rows' worth of grey, resting at the bottom like the rows will.
                Column(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.Bottom) { SkeletonRows(5) }
            } else if (nothing) {
                EmptyState(dev.morpheus.app.R.drawable.ic_ms_inbox, t("All caught up"), t("Mentions and unread rooms show here."))
            } else {
                InboxList(
                    invites, mentions, rooms, known, modifier = Modifier.weight(1f).fillMaxWidth(),
                    onInvite = model::answerInvite, onMention = model::openMention, onRoom = { model.closeInbox(); model.open(it) },
                )
                Row(Modifier.fillMaxWidth().padding(vertical = Space.sm), horizontalArrangement = Arrangement.Start) {
                    SettingsButton(t("Mark read"), "mark-read", { model.markRoomsRead(rooms.map { it.id }) }, kind = SettingsButtonKind.Outlined)
                }
            }
        }
    }
}

/** A message that mentioned you: the sender's picture, who, in which room (a direct message has none), and what they said. */
@Composable
private fun InboxMention(mention: MentionItem, index: Int, known: List<RoomItem>, open: (MentionItem) -> Unit) {
    val room = known.firstOrNull { it.id == mention.roomId }
    val direct = if (room != null) room.isDm else mention.headline == mention.sender
    ListRow(
        mention.sender, "inbox-mention-$index",
        overline = if (direct) null else (room?.name ?: mention.roomName),
        supporting = mention.body,
        supportingLines = 3,
        leading = {
            if (room != null && room.isDm) Avatar(room.avatar, mention.sender, Size.avatar, key = room.avatarKey)
            else Avatar(null, mention.sender, Size.avatar)
        },
    ) { open(mention) }
}

/** A room with news: its picture (a channel's glyph), its name and how many mentions or unread messages, the count as a badge. */
@Composable
private fun InboxRoom(room: RoomItem, open: (RoomItem) -> Unit) {
    ListRow(
        room.name, "inbox-room-${room.name}",
        supporting = if (room.highlights > 0UL) (if (room.highlights == 1UL) t("1 mention") else t("%{count} mentions", "count" to room.highlights.toString())) else t("%{count} unread", "count" to room.unread.toString()),
        leading = { if (room.isDm) Avatar(room.avatar, room.name, Size.avatar, key = room.avatarKey) else GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_tag) },
        trailing = { LockMark(room.id, "locked-inbox-${room.name}") },
    ) { open(room) }
}

/** An invitation: the room's picture and name, who asked, and the two answers under it: Accept (tonal) and Decline (text). */
@Composable
private fun InboxInvite(invite: InviteItem, answer: (String, Boolean) -> Unit) {
    ListRow(
        invite.name, "invite-${invite.name}",
        supporting = invite.line,
        leading = { Avatar(invite.avatar, invite.name, Size.avatar) },
        below = {
            Row(Modifier.padding(top = Space.sm), horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                SettingsButton(t("Accept"), "invite-accept-${invite.name}", { answer(invite.id, true) }, kind = SettingsButtonKind.Filled, gutter = false)
                SettingsButton(t("Decline"), "invite-decline-${invite.name}", { answer(invite.id, false) }, kind = SettingsButtonKind.Text, gutter = false)
            }
        },
    )
}

/** The inbox's groups, bottom-first, as a list that knows nothing of the app (so the screenshot test draws it as it is). */
@Composable
fun InboxList(
    invites: List<InviteItem>, mentions: List<MentionItem>, rooms: List<RoomItem>, known: List<RoomItem>,
    onInvite: (String, Boolean) -> Unit, onMention: (MentionItem) -> Unit, onRoom: (RoomItem) -> Unit,
    modifier: Modifier = Modifier,
) {
    val state = rememberLazyListState()
    BoxWithConstraints(modifier) {
        BottomFirstList(
            "inbox-list", state, reverse = true, spacing = 0.dp,
            contentPadding = PaddingValues(top = maxHeight / 2, bottom = Space.sm),
        ) {
            // The list is laid out from the bottom: the first item is the lowest, and a group's rows are given newest-last
            // so its newest sits at its foot.
            if (invites.isNotEmpty()) item(key = "invites") {
                Box(Modifier.animateItem()) { SettingsGroup(t("Invitations"), "inbox-invites") { for (invite in invites.asReversed()) InboxInvite(invite, onInvite) }
                }
            }
            if (mentions.isNotEmpty()) item(key = "mentions") {
                Box(Modifier.animateItem()) { SettingsGroup(t("Mentions"), "inbox-mentions") {
                    for (index in mentions.indices.reversed()) InboxMention(mentions[index], index, known, onMention)
                } }
            }
            if (rooms.isNotEmpty()) item(key = "rooms") {
                Box(Modifier.animateItem()) { SettingsGroup(t("Unread"), "inbox-rooms") { for (room in rooms.asReversed()) InboxRoom(room, onRoom) }
                }
            }
        }
    }
}
