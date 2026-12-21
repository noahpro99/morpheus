package dev.morpheus.app.ui

import androidx.compose.ui.graphics.Color
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.morpheus.app.AppModel
import dev.morpheus.app.People
import androidx.compose.runtime.collectAsState
import dev.morpheus.app.RoomModel
import dev.morpheus.app.sentence
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.MemberRow
import uniffi.morpheus_ffi.ProfileCard
import uniffi.morpheus_ffi.RoomItem

/**
 * A room's details, in Material 3 and bottom-first (#891): one scrolling list of grouped sections, resting at the thumb — from the
 * bottom up: the members (most used; a tap opens their card), notifications, privacy & encryption, files, Leave (least used, and
 * dangerous, in the error colour) and, directly above it as the list's first content, the room's header (its picture, name and
 * topic). Nothing is pinned above the scroll: no title bar, and the header scrolls with the rest. The system back closes it (#896).
 */
@Composable
fun RoomInfo(app: AppModel, model: RoomModel, room: RoomItem, title: String, onClose: () -> Unit) {
    BackHandler { onClose() }
    var members by remember { mutableStateOf<List<MemberRow>?>(null) }
    val mode by model.notifyMode.collectAsState()
    var problem by remember { mutableStateOf<String?>(null) }
    var sure by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val nicknames by app.nicknameVersion.collectAsState()
    val def = rememberScreen("room-info", *(if (room.isEncrypted) arrayOf("encrypted") else emptyArray()))
    LaunchedEffect(nicknames) {
        try {
            members = model.members()
        } catch (e: Exception) {
            problem = e.sentence()
        }
    }
    LaunchedEffect(Unit) { model.loadNotifyMode() }

    Box(Modifier.fillMaxSize().testTag("room-info")) {
        LaunchedEffect(problem) { problem?.let { Toasts.say(it, "info-error", long = true) } }
        // The page is its scrolling content, bottom-first like Settings (#891): nothing is pinned above it, not even the room's header.
        ScreenScaffold("room-info-screen", {}) { inner ->
            Column(Modifier.fillMaxSize().padding(inner)) {
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                    val infoList = androidx.compose.foundation.lazy.rememberLazyListState()
                    BottomFirstList(
                        "room-info-list", infoList, reverse = true, spacing = 0.dp,
                        contentPadding = androidx.compose.foundation.layout.PaddingValues(top = maxHeight / 2, bottom = Space.sm),
                    ) {
                        // A reversed list is laid out from its bottom: the first item is the lowest. So, from the thumb up, the page is
                        // the reverse of what it was (#951): the room's header (its picture, name, topic) at the bottom where the page rests,
                        // Leave, files, privacy & encryption, notifications, and at the very top the people, so a long member list extends
                        // upward and is scrolled up through. Each group of people is one rounded group, each row with its role at the far right.
                        // The sections, their rows and their order are the core's definition (#963); the first is the lowest.
                        for (section in def.sections) when (section.id) {
                            // The room itself is the page's first content, directly above Leave at the very top of the list (the least-used
                            // and dangerous action sits just under it): no title bar, and nothing pinned above the scroll (#891, #896).
                            "info-header" -> item {
                                CoreGroup(section) {
                                    for (row in section.topDown()) when (row.id) {
                                        "info-header-row" -> SettingsInfoRow(
                                            title, row.id,
                                            headlineTag = "info-name",
                                            supporting = room.topic,
                                            supportingTag = "info-topic",
                                            large = true,
                                            leading = { Avatar(room.avatar, title, Size.avatarLg) },
                                        )
                                        // A real lock (or crossed lock) icon before the line; the icon and text take the on-surface variant colour.
                                        "info-encryption-row" -> SettingsInfoRow(
                                            row.label, row.id,
                                            headlineTag = "info-encryption",
                                            leading = {
                                                GlyphIcon(iconRes(row.icon) ?: dev.morpheus.app.R.drawable.ic_ms_lock, Modifier.testTag("info-lock"), size = 16.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                                            },
                                        )
                                    }
                                }
                            }
                            // Leave sits at the top of the list, away from the thumb: the least-used and most dangerous action (#891).
                            "info-leave" -> item {
                                CoreGroup(section) {
                                    val leave = section.row("leave-room")
                                    CoreRow(leave, label = if (sure) leave.confirm.orEmpty() else leave.label) {
                                        if (!sure) {
                                            sure = true
                                        } else {
                                            scope.launch {
                                                try {
                                                    app.morpheus.leaveRoom(room.id)
                                                    app.closeRoom()
                                                } catch (e: Exception) {
                                                    problem = e.sentence()
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            "info-files" -> item {
                                CoreGroup(section) {
                                    val files = section.row("info-files-row")
                                    SettingsInfoRow(files.label, files.id, leading = leadingOf(files))
                                }
                            }
                            "info-privacy" -> item {
                                CoreGroup(section) {
                                    CoreRow(section.row("info-privacy-row")) { app.openPage(dev.morpheus.app.PageRequest("privacy", room.id)) }
                                }
                            }
                            "info-notify" -> item {
                                CoreGroup(section) {
                                    for (row in section.topDown()) {
                                        val key = row.id.removePrefix("room-notify-")
                                        ChoiceRow(row.label, mode == key, row.id) { model.setNotifyMode(key) }
                                    }
                                }
                            }
                        }
                        // The people: one rounded group per kind (Admins, Moderators, Members, ...), the first kind at the top of the page, so
                        // the groups are emitted from the last to the first. Until they are known, a group of skeleton rows holds the place (#694).
                        val list = members
                        if (list == null) {
                            if (problem == null) item { CoreGroup(def.part("info-members")) { SkeletonRows(3) } }
                        } else {
                            val sections = mutableListOf<Pair<String, MutableList<uniffi.morpheus_ffi.MemberItem>>>()
                            for (row in list) {
                                when (row) {
                                    is MemberRow.Heading -> sections.add(row.title to mutableListOf())
                                    is MemberRow.Member -> {
                                        if (sections.isEmpty()) sections.add(t("Members") to mutableListOf())
                                        sections.last().second.add(row.member)
                                    }
                                }
                            }
                            for ((at, section) in sections.withIndex().reversed()) {
                                item(key = "members-$at") {
                                    SettingsGroup(section.first, "info-members-$at") {
                                        for (member in section.second) {
                                            ListRow(
                                                dev.morpheus.app.Streamer.name(member.name), "member-${member.name}",
                                                leading = { Avatar(member.avatar, member.name, 36.dp) },
                                                // The role on the far right (#951): Admin, Mod or Member, in the quiet ink.
                                                trailing = { Text(roleWord(member.role), Modifier.testTag("member-role-${member.name}"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelLarge) },
                                                // The desktop's member menu, as the members pane had it before the pane went (#469).
                                                onLongClick = {
                                                app.openSheet(member.name, onOutcome = { o -> if (o is uniffi.morpheus_ffi.MenuOutcome.OpenRoom) app.openRoomWhenKnown(o.roomId) }) { app.morpheus.memberMenuRows(model.room.id, member.userId) }
                                                },
                                            ) {
                                                app.openProfile(member.userId, member.name, member.avatar, model.room.id)
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * Someone's profile sheet (#431): opens at once with the name and picture already known, skeletons for what still loads (the
 * card's status, role, mutual rooms and actions) and fills in as the card arrives (#488, #489). No network before it shows.
 */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
internal fun ProfileSheet(app: AppModel, request: dev.morpheus.app.ProfileRequest, onClose: () -> Unit) {
    val userId = request.userId
    var loaded by remember(request) { mutableStateOf<ProfileCard?>(null) }
    var problem by remember(request) { mutableStateOf<String?>(null) }
    LaunchedEffect(request) {
        try {
            if (dev.morpheus.app.AppState.profileDelayMs > 0) kotlinx.coroutines.delay(dev.morpheus.app.AppState.profileDelayMs)
            loaded = app.morpheus.profileCard(request.roomId, userId)
        } catch (e: Exception) {
            problem = e.sentence()
        }
    }
    val card = loaded
    var friend by remember(request, card?.isFriend) { mutableStateOf(card?.isFriend ?: false) }
    val ignored by People.ignored.collectAsState()
    val scope = rememberCoroutineScope()
    // A note only I can see: loaded, then kept a moment after the last key (and when the card goes away).
    var note by remember(userId) { mutableStateOf("") }
    var kept by remember(userId) { mutableStateOf<String?>(null) }
    val latestNote by androidx.compose.runtime.rememberUpdatedState(note)
    val latestKept by androidx.compose.runtime.rememberUpdatedState(kept)
    val mine = card?.isMe == true
    // The card's structure is the core's (#963): its sections, ids, words and icons for what is known now (yourself or another, from a room, a friend, ignored, the note).
    val def = rememberScreen(
        "profile-card",
        *listOfNotNull(
            "me".takeIf { mine }, "room".takeIf { request.roomId != null }, "friend".takeIf { friend },
            "ignored".takeIf { card != null && card.userId in ignored }, "note".takeIf { kept != null },
        ).toTypedArray(),
    )
    // A tap on the name or the id copies it (#810).
    val clipboard = androidx.compose.ui.platform.LocalClipboardManager.current
    fun copy(text: String) { clipboard.setText(androidx.compose.ui.text.AnnotatedString(text)); Toasts.say(t("Copied"), "profile-copied") }
    LaunchedEffect(userId, card != null) {
        if (card != null && !mine) try { app.morpheus.noteOf(userId).let { note = it; kept = it } } catch (_: Exception) {}
    }
    LaunchedEffect(note) {
        if (kept != null && note != kept) {
            kotlinx.coroutines.delay(600)
            app.saveNote(userId, note)
            kept = note
        }
    }
    androidx.compose.runtime.DisposableEffect(userId) {
        onDispose { latestKept?.let { if (latestNote != it) app.saveNote(userId, latestNote) } }
    }
    // A page opened from the card's menu covers it: the card goes.
    val page by app.page.collectAsState()
    LaunchedEffect(page) { if (page != null) onClose() }
    ModalBottomSheet(
        onDismissRequest = onClose,
        modifier = Modifier.testTag(def.id),
        sheetState = androidx.compose.material3.rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Column(
            Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 16.dp).tapHaptics(),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Avatar(card?.avatar ?: request.avatar, card?.name ?: request.name, 56.dp, Modifier.testTag(def.card("card-avatar").id))
                Column {
                    Surface(onClick = { copy(card?.name ?: request.name) }, modifier = Modifier.testTag(def.card("card-name").id), color = Color.Transparent) {
                        Text(dev.morpheus.app.Streamer.name(card?.name ?: request.name), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                    }
                    Surface(onClick = { copy(userId) }, modifier = Modifier.testTag(def.card("card-id").id), color = Color.Transparent) {
                        Text(dev.morpheus.app.Streamer.id(userId), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    }
                }
            }
            if (card == null) {
                // What is still on its way: grey placeholders in the shapes of what will be there.
                if (problem == null) {
                    Skeleton(Modifier.fillMaxWidth(0.5f).height(16.dp))
                    Skeleton(Modifier.fillMaxWidth(0.35f).height(12.dp))
                    Skeleton(Modifier.fillMaxWidth(0.8f).height(16.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Skeleton(Modifier.width(96.dp).height(40.dp), CircleShape)
                        Skeleton(Modifier.width(112.dp).height(40.dp), CircleShape)
                    }
                }
            } else {
                if (card.isMe) OwnProfileEdit(app, def, card, request, onClose) { loaded = it }
                if (!card.isMe) IconAction(requireNotNull(iconRes(def.card("card-more").icon)), def.card("card-more").label, def.card("card-more").id, { app.openSheet(card.name) { app.morpheus.profileMoreRows(card.userId) } }, Modifier.align(Alignment.End))
                card.role?.let { Text(it, Modifier.testTag(def.card("card-role").id), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyMedium) }
                card.status?.let { Text(it, Modifier.testTag(def.card("card-status").id), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge) }
                Text(card.mutualHeading, Modifier.testTag(def.card("card-mutual").id), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                Text(card.mutualRooms.joinToString(", "), Modifier.testTag(def.card("card-mutual-rooms").id), maxLines = 3, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium)
                if (!card.isMe) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button({
                            scope.launch {
                                try {
                                    app.openNewRoom(app.morpheus.startDm(card.userId))
                                    // The card that offered Message goes with it (it stayed over the DM, and the first Back only closed it).
                                    onClose()
                                } catch (e: Exception) {
                                    problem = e.sentence()
                                }
                            }
                        }, Modifier.testTag(def.card("card-message").id)) { Text(def.card("card-message").label) }
                        TextButton({
                            scope.launch {
                                try {
                                    app.morpheus.setFriend(card.userId, !friend)
                                    friend = !friend
                                } catch (e: Exception) {
                                    problem = e.sentence()
                                }
                            }
                        }, Modifier.testTag(def.card("card-friend").id)) { Text(def.card("card-friend").label) }
                        TextButton({ app.setIgnored(card.userId, card.userId !in ignored) }, Modifier.testTag(def.card("card-ignore").id)) {
                            Text(def.card("card-ignore").label)
                        }
                    }
                }
                if (!card.isMe && request.roomId != null) {
                    TextButton({ app.openPage(dev.morpheus.app.PageRequest("mod-view", card.userId)) }, Modifier.testTag(def.card("card-mod-view").id)) { Text(def.card("card-mod-view").label) }
                }
                if (!card.isMe && kept != null) {
                    androidx.compose.material3.OutlinedTextField(
                        note, { note = it }, Modifier.fillMaxWidth().testTag(def.card("card-note").id),
                        label = { Text(def.card("card-note").label) }, placeholder = { Text(def.card("card-note").supporting.orEmpty()) },
                    )
                }
            }
            problem?.let { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
        }
    }
}

/** A grey placeholder where something is still loading (#489), tagged so a test sees that the sheet was drawn before the card. */
@Composable
fun Skeleton(modifier: Modifier = Modifier, shape: androidx.compose.ui.graphics.Shape = RoundedCornerShape(Radius.chip)) {
    Surface(modifier.clip(shape).testTag("profile-skeleton"), color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.12f)) {}
}

/** My own profile, opened in full (#808): the name to change in place, the picture to change, and the way to the account's settings. Others' profiles have none of it. */
@Composable
private fun OwnProfileEdit(app: AppModel, def: uniffi.morpheus_ffi.ScreenDef, card: ProfileCard, request: dev.morpheus.app.ProfileRequest, onClose: () -> Unit, reloaded: (ProfileCard) -> Unit) {
    val scope = rememberCoroutineScope()
    var name by remember(card.userId) { mutableStateOf(card.name) }
    var busy by remember { mutableStateOf(false) }
    fun run(done: String, call: suspend () -> Unit) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                call()
                app.refreshOwnProfile()
                reloaded(app.morpheus.profileCard(request.roomId, card.userId))
                Toasts.say(done, "profile-saved")
            } catch (e: Exception) { Toasts.say(e.sentence(), "profile-error", long = true) }
            busy = false
        }
    }
    val picker = rememberPicturePicker { square -> run(t("Picture updated.")) { app.morpheus.setOwnPicture("picture.png", square) } }
    // One Column (the card's own 8 dp spacing), so the function emits from one source (compose-rules).
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            androidx.compose.material3.OutlinedTextField(name, { name = it }, Modifier.weight(1f).testTag(def.card("card-own-name").id), singleLine = true, label = { Text(def.card("card-own-name").label) })
            Button({ run(t("Saved.")) { app.morpheus.setOwnName(name) } }, Modifier.testTag(def.card("card-own-name-save").id), enabled = !busy && name.isNotBlank() && name != card.name) { Text(def.card("card-own-name-save").label) }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            androidx.compose.material3.OutlinedButton({ picker.pick() }, Modifier.testTag(def.card("card-own-picture").id)) { Text(def.card("card-own-picture").label) }
            androidx.compose.material3.OutlinedButton({ onClose(); app.closeRoom(); app.openSettings(); app.openSettingsPage("Account") }, Modifier.testTag(def.card("card-manage-account").id)) { Text(def.card("card-manage-account").label) }
        }
        picker.Show()
    }
}

/** A member's role as the right-hand label of their row (#951): Admin, Mod or Member. */
private fun roleWord(role: String): String = when (role) {
    "Moderator" -> t("Mod")
    else -> t(role)
}

/** An item of the profile card's definition by its id (also its test tag). */
private fun uniffi.morpheus_ffi.ScreenDef.card(id: String): uniffi.morpheus_ffi.ScreenItem = sections.flatMap { it.items }.first { it.id == id }
