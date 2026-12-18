package dev.morpheus.app.ui

import androidx.compose.material3.MaterialTheme
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import dev.morpheus.app.RoomHooks
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import dev.morpheus.app.Biometrics
import dev.morpheus.app.PageRequest
import dev.morpheus.app.sentence
import dev.morpheus.app.People
import dev.morpheus.app.read
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.MessageBody
import uniffi.morpheus_ffi.PrivacyInfo
import uniffi.morpheus_ffi.RoomDetails

/** The page a sheet item opened, over whatever is on screen. */
@Composable
@Suppress("ModifierMissing") // a host: it draws whatever page is asked for over the screen, with no layout of its own
fun RoomPageHost(app: AppModel) {
    val request by app.page.collectAsState()
    val page = request ?: return
    BackHandler { app.closePage() }
    androidx.compose.runtime.key(page) {
        SwipeBack(Modifier.fillMaxSize()) {
        when (page.kind) {
            "invite" -> InvitePage(app, page)
            "create" -> CreatePage(app, page)
            "edit" -> EditPage(app, page)
            "privacy" -> PrivacyPage(app, page)
            "reactions" -> ReactionsPage(app, page)
            "pinned" -> PinnedPage(app, page)
            "full-message" -> FullMessagePage(app, page)
            "select-text" -> SelectTextPage(app, page)
            "report" -> ReportPage(app, page)
            "rename-folder" -> RenameFolderPage(app, page)
            "unlock" -> UnlockPage(app, page)
            "lock-set" -> LockSetPage(app, page)
            "lock-remove" -> LockRemovePage(app, page)
            "leave" -> LeavePage(app, page)
            "category" -> CategoryPage(app, page)
            "create-server" -> CreateServerPage(app)
            "status" -> StatusPage(app)
            "nickname" -> NicknamePage(app, page)
            "profile" -> ProfilePage(app, page)
            "full-profile" -> FullProfilePage(app, page)
            "mod-view" -> ModViewPage(app, page)
            "channel-order" -> ChannelOrderPage(app, page)
            "permissions" -> PageFrame(app, "Permissions", "page-permissions") { PermissionsSection(app, page.roomId) }
            "emoji" -> PageFrame(app, "Custom emoji", "page-emoji") { EmojiSection(app, page.roomId) }
            "link-preview" -> LinkPreviewPage(app, page)
            "report-user" -> ReportUserPage(app, page)
        }
        }
    }
}

@Composable
@Suppress("UNUSED_PARAMETER") // the title is the name the page was opened by (its sheet item); a page has no title bar (#896)
internal fun PageFrame(app: AppModel, title: String, tag: String, content: @Composable () -> Unit) {
    // No title bar (#896): the page opens on its content, the sheet item that opened it having named it (the Settings pages' way).
    ScreenScaffold(tag, {}) { inner ->
        // Every page rests its content at the bottom, near the thumb (#868, from the settings page #612 and the short form #697):
        // a short page sits low with room above it, and a long one scrolls from its end. The 16 dp gutter is the sections' (#927):
        // a `SettingsGroup` takes it itself, so the frame only keeps the page's room above and below its content.
        BottomFirst("page-list", Modifier.padding(inner).padding(vertical = Space.lg)) { content() }
    }
}

/** What a form says after it ran: a note that it worked, or why it did not. */
@Composable
internal fun Note(ok: String?, error: String?) {
    // Said in a toast: that it worked, or why it did not.
    LaunchedEffect(ok) { ok?.let { Toasts.say(it, "page-note") } }
    LaunchedEffect(error) { error?.let { Toasts.say(it, "page-error", long = true) } }
}

/**
 * Invite people (#425, #927): the people the shared ranking suggests (friends first, then DM contacts) and the room's link as
 * settings rows, and a full Matrix ID taken in the dialog its row opens (#881), the row at the foot near the thumb (#902).
 */
@Composable
private fun InvitePage(app: AppModel, page: PageRequest) {
    var typed by remember { mutableStateOf("") }
    var typing by remember { mutableStateOf(false) }
    var ok by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    var suggestions by remember { mutableStateOf<List<uniffi.morpheus_ffi.FriendItem>?>(null) }
    var invited by remember { mutableStateOf(setOf<String>()) }
    var copied by remember { mutableStateOf(false) }
    val clipboard = androidx.compose.ui.platform.LocalClipboardManager.current
    val link = remember(page.roomId) { try { app.morpheus.roomInviteLink(page.roomId) } catch (_: Exception) { "" } }
    LaunchedEffect(typed) {
        // A new query starts from nothing: the skeleton stands where the people will be, so the list neither flashes empty nor
        // jumps when they land (#868).
        suggestions = null
        if (dev.morpheus.app.AppState.peopleDelayMs > 0) kotlinx.coroutines.delay(dev.morpheus.app.AppState.peopleDelayMs)
        suggestions = try { app.morpheus.peopleSuggestions(typed) } catch (_: Exception) { emptyList() }
    }
    fun invite(who: String) {
        scope.launch {
            try { ok = app.morpheus.invitePeople(page.roomId, who); error = null; typed = "" } catch (e: Exception) { error = e.message; ok = null }
        }
    }
    PageFrame(app, "Invite people", "page-invite") {
        // Suggestions (friends first, then DM contacts) ranked and filtered by the shared view-model helper. Until they are ready the
        // page shows skeleton rows in the real rows' shape, so nothing flashes empty and nothing jumps when they arrive (#868).
        val pick = suggestions
        if (pick == null) {
            androidx.compose.foundation.layout.Box(Modifier.fillMaxWidth().padding(horizontal = Space.lg).testTag("invite-skeleton")) { SkeletonRows(6) }
        } else if (pick.isNotEmpty()) {
            SettingsGroup(t("People"), "invite-people") {
                for (friend in pick) {
                    ListRow(
                        friend.name,
                        "invite-friend-${friend.name}",
                        supporting = friend.subtitle.ifBlank { null },
                        leading = { Avatar(friend.avatar, friend.name, Size.avatar) },
                        trailing = if (friend.userId in invited) ({
                            Text(t("Invited"), Modifier.testTag("invite-done-${friend.name}"), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }) else null,
                        enabled = friend.userId !in invited,
                        onClick = if (friend.userId in invited) null else ({
                            scope.launch {
                                try { ok = app.morpheus.invitePeople(page.roomId, friend.userId); error = null; invited = invited + friend.userId } catch (e: Exception) { error = e.message; ok = null }
                            }
                        }),
                    )
                }
            }
        }
        if (pick != null && pick.isEmpty() && typed.isBlank()) {
            SettingsNote(t("No friends yet. Type a full Matrix ID like @name:server."), tag = "invite-no-friends")
        }
        if (link.isNotEmpty()) {
            SettingsGroup(t("Invite link"), "invite-link") {
                SettingsInfoRow(link, "invite-link-row", headlineTag = "invite-link", monospace = true, small = true, lines = 1)
                ListRow(
                    t("Copy link"), "copy-invite-link",
                    supporting = if (copied) t("Copied") else null,
                    leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_content_copy) },
                    onClick = {
                        clipboard.setText(androidx.compose.ui.text.AnnotatedString(link))
                        dev.morpheus.app.AppState.lastCopy = link
                        copied = true
                    },
                )
            }
        }
        SettingsGroup(t("Invite by Matrix ID"), "invite-id") {
            ListRow(
                t("Invite by Matrix ID"), "invite-id-row",
                supporting = typed.ifBlank { t("Enter a full Matrix ID like @name:server") },
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_person_add) },
                trailing = { SettingsChevron() },
                onClick = { typing = true },
            )
        }
        // The ID is typed in the dialog its row opens (#881); its Invite sends it.
        if (typing) SettingsTextDialog(
            title = t("Invite by Matrix ID"), value = typed, onChange = { typed = it },
            label = t("Enter a full Matrix ID like @name:server"), fieldTag = "invite-input",
            placeholder = "@name:server", confirm = t("Invite"), confirmTag = "invite-send",
            confirmEnabled = typed.isNotBlank(),
            onConfirm = { val who = typed; typing = false; invite(who) },
            onDismiss = { typing = false },
        )
        Note(ok, error)
    }
}

/**
 * Create room (#424, #927): the name and the topic as settings rows (a row opens the dialog the value is typed in, #881), and the
 * page's action as the last row, at the foot of the page near the thumb (#868).
 */
@Composable
private fun CreatePage(app: AppModel, page: PageRequest) {
    var name by remember { mutableStateOf("") }
    var topic by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    PageFrame(app, "Create room", "page-create") {
        SettingsGroup(t("Create room"), "create") {
            ListRow(t("Name"), "create-name-row", supporting = name.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { editing = "name" })
            ListRow(t("Topic"), "create-topic-row", supporting = topic.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_tag) }, onClick = { editing = "topic" })
        }
        SettingsGroup(null, "create-submit") {
            ListRow(
                t("Create room"), "create-submit",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_add) },
                enabled = name.isNotBlank(),
                onClick = {
                    scope.launch {
                        try {
                            val id = app.morpheus.createChannelIn(name, topic, page.roomId.ifEmpty { null })
                            app.closePage()
                            app.openRoomWhenKnown(id)
                        } catch (e: Exception) { error = e.message }
                    }
                },
            )
        }
        editing?.let { which ->
            val onName = which == "name"
            SettingsTextDialog(
                title = t(if (onName) "Name" else "Topic"),
                value = if (onName) name else topic,
                onChange = { if (onName) name = it else topic = it },
                label = t(if (onName) "Name" else "Topic"),
                fieldTag = if (onName) "create-name" else "create-topic",
                confirm = t("Done"), confirmTag = if (onName) "create-name-save" else "create-topic-save",
                onConfirm = { editing = null },
                onDismiss = { editing = null },
            )
        }
        Note(null, error)
    }
}

/**
 * Edit room (#422, #927): the room's picture, name and topic as list rows (the name and the topic are typed in the dialog their row
 * opens, #881), and the room's other settings (Permissions, Custom emoji) as rows that open their pages — the Settings blocks' way.
 */
@Composable
private fun EditPage(app: AppModel, page: PageRequest) {
    var details by remember { mutableStateOf<RoomDetails?>(null) }
    var name by remember { mutableStateOf("") }
    var topic by remember { mutableStateOf("") }
    var editing by remember { mutableStateOf<String?>(null) }
    var ok by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val picker = rememberPicturePicker { square ->
        scope.launch {
            try {
                app.morpheus.setRoomPicture(page.roomId, "picture.png", square)
                ok = t("Picture changed."); error = null
            } catch (e: Exception) { error = e.message }
        }
    }
    fun save() {
        scope.launch {
            try { app.morpheus.editRoom(page.roomId, name, topic); ok = t("Saved."); error = null } catch (e: Exception) { error = e.message; ok = null }
        }
    }
    LaunchedEffect(Unit) {
        try { details = app.morpheus.roomDetails(page.roomId).also { name = it.name; topic = it.topic } } catch (e: Exception) { error = e.message }
    }
    PageFrame(app, if (details?.isSpace == true) "Server settings" else "Edit room", "page-edit") {
        picker.Show()
        val d = details
        SettingsGroup(t("Edit room"), "edit") {
            ListRow(
                t("Choose a picture…"), "edit-picture",
                supporting = d?.name,
                leading = { if (d != null) Avatar(d.avatar, d.name, Size.avatar) else GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_image) },
                onClick = { picker.pick() },
            )
            ListRow(t("Name"), "edit-name-row", supporting = name.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { editing = "name" })
            ListRow(t("Topic"), "edit-topic-row", supporting = topic.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_tag) }, onClick = { editing = "topic" })
        }
        SettingsGroup(null, "edit-more") {
            ListRow(t("Permissions"), "edit-permissions", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_shield) }, trailing = { SettingsChevron() }, onClick = { app.openPage(PageRequest("permissions", page.roomId)) })
            ListRow(t("Custom emoji"), "edit-emoji", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_mood) }, trailing = { SettingsChevron() }, onClick = { app.openPage(PageRequest("emoji", page.roomId)) })
        }
        // The page's action, its last row at the foot near the thumb (#902): the name and the topic are kept together.
        SettingsGroup(null, "edit-save") {
            ListRow(t("Save"), "edit-save", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check) }, onClick = { save() })
        }
        editing?.let { which ->
            val onName = which == "name"
            SettingsTextDialog(
                title = t(if (onName) "Name" else "Topic"),
                value = if (onName) name else topic,
                onChange = { if (onName) name = it else topic = it },
                label = t(if (onName) "Name" else "Topic"),
                fieldTag = if (onName) "edit-name" else "edit-topic",
                confirm = t("Done"), confirmTag = if (onName) "edit-name-save" else "edit-topic-save",
                onConfirm = { editing = null },
                onDismiss = { editing = null },
            )
        }
        Note(ok, error)
    }
}

/**
 * Privacy & encryption (#422, #927): who may join and what new members see as two groups of choice rows, the Save action as a row,
 * and the encryption section under them — the Settings blocks' sections, bottom-first.
 */
@Composable
private fun PrivacyPage(app: AppModel, page: PageRequest) {
    var info by remember { mutableStateOf<PrivacyInfo?>(null) }
    var join by remember { mutableStateOf("public") }
    var history by remember { mutableStateOf("shared") }
    var confirming by remember { mutableStateOf(false) }
    var reload by remember { mutableIntStateOf(0) }
    var ok by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(reload) {
        try { info = app.morpheus.privacyInfo(page.roomId).also { join = if (it.public) "public" else "invite"; history = it.history } } catch (e: Exception) { error = e.message }
    }
    PageFrame(app, "Privacy & encryption", "page-privacy") {
        info?.let { i ->
            if (i.hasJoinAndHistory) {
                SettingsGroup(t("Who can join"), "privacy-join") {
                    for (c in i.joinChoices) ChoiceRow(c.label, join == c.key, "privacy-join-${c.key}") { join = c.key }
                }
                SettingsGroup(t("History for new members"), "privacy-history") {
                    for (c in i.historyChoices) ChoiceRow(c.label, history == c.key, "privacy-history-${c.key}") { history = c.key }
                }
            }
            if (i.hasEncryption) {
                SettingsGroup(t("Encryption"), "privacy-encryption-group") {
                    when (i.encrypted) {
                        null -> SettingsInfoRow("…", "privacy-encryption-row", headlineTag = "privacy-encryption")
                        true -> SettingsInfoRow(i.encryptionNote, "privacy-encryption-row", headlineTag = "privacy-encryption", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_lock) })
                        false -> {
                            SettingsInfoRow(i.encryptionNote, "privacy-encryption-row", headlineTag = "privacy-encryption", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_no_encryption) })
                            // Turning it on cannot be undone: a dialog says so first.
                            ListRow(t("Turn on encryption"), "privacy-encrypt", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_lock) }, onClick = { confirming = true })
                        }
                    }
                }
                if (confirming && i.encrypted == false) ConfirmDialog(
                    title = t("Turn on encryption"), text = i.encryptionWarning, textTag = "privacy-warning",
                    confirm = t("Turn on encryption"), confirmTag = "privacy-encrypt-confirm", danger = true,
                    onDismiss = { confirming = false },
                    onConfirm = {
                        scope.launch {
                            try { app.morpheus.turnOnEncryption(page.roomId); confirming = false; reload++ } catch (e: Exception) { error = e.message; confirming = false }
                        }
                    },
                )
            }
            // The page's action, its last row at the foot near the thumb (#902).
            if (i.hasJoinAndHistory) {
                SettingsGroup(null, "privacy-save") {
                    ListRow(
                        t("Save"), "privacy-save",
                        leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check) },
                        onClick = {
                            scope.launch {
                                try { app.morpheus.setPrivacy(page.roomId, join, history); ok = t("Saved."); error = null; reload++ } catch (e: Exception) { error = e.message; ok = null }
                            }
                        },
                    )
                }
            }
        }
        Note(ok, error)
    }
}

/** Who reacted (#336, #927): one settings row per reaction, the emoji and its count over who reacted. */
@Composable
private fun ReactionsPage(app: AppModel, page: PageRequest) {
    val names by People.names.collectAsState()
    val message = page.message
    LaunchedEffect(message?.key) { message?.reactions?.flatMap { it.senders }?.forEach { People.want(it) } }
    PageFrame(app, "View reactions", "page-reactions") {
        SettingsGroup(null, "reactions") {
            for (reaction in message?.reactions.orEmpty()) {
                SettingsInfoRow(
                    "${reaction.key}  ${reaction.count}", "reaction-${reaction.key}",
                    supporting = reaction.senders.joinToString(", ") { People.nameOf(it, names) },
                    supportingTag = "reaction-people-${reaction.key}",
                )
            }
        }
    }
}

/**
 * A room's pinned messages (#413), redesigned in Material 3 and bottom-first (#891): each pin is a list row in the page's group —
 * the sender's picture (or the picture itself), who sent it, when, and the message — with a button that unpins it. Nothing pinned
 * shows the shared empty state ("All caught up"), and the rows fill upward from the bottom near the thumb. No title bar (#896).
 */
@Composable
private fun PinnedPage(app: AppModel, page: PageRequest) {
    // The group, the empty state and the unpin button are the core's definition (#963); the pins are its slot.
    val def = rememberScreen("pins")
    val empty = def.part("pinned-empty").row("pinned-empty")
    val unpin = def.part("pinned-group").row("unpin")
    var pins by remember { mutableStateOf<List<uniffi.morpheus_ffi.PinnedItem>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    // Read again while the page is open: a pin made from another device shows too.
    LaunchedEffect(page.roomId) {
        while (true) {
            try { pins = app.morpheus.pinnedMessages(page.roomId) } catch (e: Exception) { error = e.sentence() }
            kotlinx.coroutines.delay(2000)
        }
    }
    LaunchedEffect(error) { error?.let { Toasts.say(it, "page-error", long = true) } }
    // No title bar: the page opens on its pins, and the system back closes it (#891, #896).
    ScreenScaffold("page-pinned", {}) { inner ->
        BoxWithConstraints(Modifier.fillMaxSize().padding(inner)) {
            val list = pins
            when {
                // The pins are still coming: rows of their own shape and place, resting where they will be (#694).
                list == null -> Column(Modifier.fillMaxSize().fillMaxWidth(), verticalArrangement = Arrangement.Bottom) { SkeletonRows(4) }
                list.isEmpty() -> EmptyState(
                    iconRes(empty.icon) ?: dev.morpheus.app.R.drawable.ic_ms_keep,
                    empty.label,
                    empty.supporting.orEmpty(),
                    tag = empty.id,
                )
                else -> {
                    val state = androidx.compose.foundation.lazy.rememberLazyListState()
                    BottomFirstList(
                        "pinned-list", state, reverse = true, spacing = 0.dp,
                        contentPadding = androidx.compose.foundation.layout.PaddingValues(top = maxHeight / 2, bottom = Space.sm),
                    ) {
                        item {
                            CoreGroup(def.part("pinned-group")) {
                                // A reversed list is laid out from its bottom: the newest pin (the first of the list) sits at its foot.
                                for (pin in list.asReversed()) {
                                    SettingsInfoRow(
                                        pin.body, "pinned-item",
                                        headlineTag = "pinned-body",
                                        supporting = pin.sender.orEmpty().ifEmpty { null },
                                        supportingTag = "pinned-sender",
                                        leading = { PinnedThumb(pin) },
                                        more = {
                                            pin.`when`?.let {
                                                Text(it, Modifier.testTag("pinned-when"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                                            }
                                        },
                                        trailing = {
                                            IconAction(iconRes(unpin.icon) ?: dev.morpheus.app.R.drawable.ic_ms_keep_off, unpin.label, "unpin-${pin.eventId}", {
                                                scope.launch {
                                                    try {
                                                        app.morpheus.unpinMessage(page.roomId, pin.eventId)
                                                        pins = app.morpheus.pinnedMessages(page.roomId)
                                                    } catch (e: Exception) {
                                                        error = e.sentence()
                                                    }
                                                }
                                            })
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
}

/** A pin's picture: an image's thumbnail when it has one, else the sender's picture (or the pin glyph). Its size is the avatar's. */
@Composable
private fun PinnedThumb(pin: uniffi.morpheus_ffi.PinnedItem) {
    val media = pin.image
    if (media == null) {
        Avatar(null, pin.sender.orEmpty(), Size.avatar)
        return
    }
    val bitmap by androidx.compose.runtime.produceState<androidx.compose.ui.graphics.ImageBitmap?>(null, media.key()) {
        value = Images.load(media, 96, 96)
    }
    androidx.compose.material3.Surface(
        Modifier.size(Size.avatar).clip(androidx.compose.foundation.shape.RoundedCornerShape(Radius.chip)).testTag("pinned-thumb"),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        bitmap?.let {
            androidx.compose.foundation.Image(it, pin.body, Modifier.fillMaxSize(), contentScale = androidx.compose.ui.layout.ContentScale.Crop)
        }
    }
}

/** A long message in full (#408): the page the "Show more" bar opens. */
@Composable
private fun FullMessagePage(app: AppModel, page: PageRequest) {
    val message = page.message
    PageFrame(app, message?.senderName ?: "Message", "page-full-message") {
        message?.body?.let {
            val color = if (it is MessageBody.Notice) MaterialTheme.colorScheme.onSurfaceVariant else androidx.compose.ui.graphics.Color.Unspecified
            val italic = it is MessageBody.Emote
            // The page's gutter (#927): the frame keeps only the room above and below, so the message takes its own 16 dp.
            Column(Modifier.fillMaxWidth().padding(horizontal = Space.lg)) { LinkedText(it, message.edited, sending = false, lines = message.lines, color = color, italic = italic) }
        }
    }
}

/**
 * Report a message (#368, #927): why, typed in the dialog its row opens (#881), and the report itself as the page's last row.
 */
@Composable
private fun ReportPage(app: AppModel, page: PageRequest) {
    var reason by remember { mutableStateOf("") }
    var ok by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var typing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    PageFrame(app, "Report message", "page-report") {
        SettingsNote(t("Tell the admins of the server what is wrong with this message."))
        SettingsGroup(t("Report message"), "report") {
            ListRow(t("Reason"), "report-reason-row", supporting = reason.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { typing = true })
            ListRow(
                t("Report"), "report-send",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_flag) },
                onClick = {
                    scope.launch {
                        try { app.morpheus.reportMessage(page.roomId, page.extra, reason); ok = t("Reported."); error = null } catch (e: Exception) { error = e.message; ok = null }
                    }
                },
            )
        }
        if (typing) SettingsTextDialog(
            title = t("Reason"), value = reason, onChange = { reason = it }, label = t("Reason"),
            fieldTag = "report-reason", confirm = t("Done"), confirmTag = "report-reason-save",
            onConfirm = { typing = false }, onDismiss = { typing = false },
        )
        Note(ok, error)
    }
}

/** Rename a rail folder (#559 follow-up, #927): the name as a row, typed in its dialog, then Save at the foot of the page. */
@Composable
private fun RenameFolderPage(app: AppModel, page: PageRequest) {
    var name by remember { mutableStateOf(page.extra) }
    var typing by remember { mutableStateOf(false) }
    PageFrame(app, "Rename folder", "page-rename-folder") {
        SettingsGroup(t("Name"), "rename") {
            ListRow(t("Name"), "rename-input-row", supporting = name.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { typing = true })
            ListRow(t("Save"), "rename-save", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check) }, enabled = name.isNotBlank(), onClick = { app.renameFolder(page.roomId, name); app.closePage() })
        }
        if (typing) SettingsTextDialog(
            title = t("Name"), value = name, onChange = { name = it }, label = t("Name"),
            fieldTag = "rename-input", confirm = t("Done"), confirmTag = "rename-input-save",
            onConfirm = { typing = false }, onDismiss = { typing = false },
        )
    }
}

/**
 * Leaving a server (#927): what it means and the action, as a settings group's rows — the description an information row, the leave
 * itself the danger row at the foot of the page (danger takes its ink from the theme's error pair, #4).
 */
@Composable
private fun LeavePage(app: AppModel, page: PageRequest) {
    val info = remember { app.morpheus.leaveServerInfo(page.roomId) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    PageFrame(app, "Leave server", "page-leave") {
        SettingsGroup(t("Leave server"), "leave") {
            SettingsInfoRow(info.title, "leave-title-row", headlineTag = "leave-title")
            SettingsInfoRow(info.body, "leave-body-row", headlineTag = "leave-body")
            ListRow(
                t("Leave server"), "leave-server",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_logout) },
                danger = true,
                onClick = {
                    scope.launch {
                        try { app.morpheus.leaveServer(page.roomId); app.closePage(); app.selectTab(dev.morpheus.app.Tab.Servers) } catch (e: Exception) { error = e.message }
                    }
                },
            )
        }
        Note(null, error)
    }
}

/**
 * Create category (#424, #927): the category's name as a row (typed in the dialog it opens, #881) and the action as the last row.
 */
@Composable
private fun CategoryPage(app: AppModel, page: PageRequest) {
    var name by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var typing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    PageFrame(app, "Create category", "page-category") {
        SettingsNote(app.morpheus.createCategoryBlurb())
        SettingsGroup(t("Create category"), "category") {
            ListRow(t("Name"), "category-name-row", supporting = name.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { typing = true })
            ListRow(
                t("Create category"), "category-submit",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_create_new_folder) },
                enabled = name.isNotBlank(),
                onClick = {
                    scope.launch { try { app.morpheus.createCategory(page.roomId, name); app.closePage() } catch (e: Exception) { error = e.message } }
                },
            )
        }
        if (typing) SettingsTextDialog(
            title = t("Name"), value = name, onChange = { name = it }, label = t("Name"),
            fieldTag = "category-name", confirm = t("Done"), confirmTag = "category-name-save",
            onConfirm = { typing = false }, onDismiss = { typing = false },
        )
        Note(null, error)
    }
}

/**
 * Create server (#487, #927): the server's name as a row (typed in its dialog, #881), with the page's action under it and the
 * explanation above, so a short form rests at the bottom near the thumb (#868).
 */
@Composable
private fun CreateServerPage(app: AppModel) {
    var name by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var typing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    PageFrame(app, "Create server", "page-create-server") {
        SettingsNote(app.morpheus.createServerBlurb())
        SettingsGroup(t("Create server"), "create-server") {
            ListRow(t("Name"), "server-name-row", supporting = name.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { typing = true })
            ListRow(
                t("Create server"), "server-submit",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_add) },
                enabled = name.isNotBlank() && !busy,
                onClick = {
                    busy = true
                    scope.launch { try { app.morpheus.createServer(name); app.closePage() } catch (e: Exception) { error = e.sentence(); busy = false } }
                },
            )
        }
        if (typing) SettingsTextDialog(
            title = t("Name"), value = name, onChange = { name = it }, label = t("Name"),
            fieldTag = "server-name", confirm = t("Done"), confirmTag = "server-name-save",
            onConfirm = { typing = false }, onDismiss = { typing = false },
        )
        Note(null, error)
    }
}

/**
 * Set status (#697, #927): the status as a row (typed in its dialog, #881), with Clear under it when there is one, and Save as the
 * page's last row — the whole page rests at the bottom near the thumb (#868).
 */
@Composable
private fun StatusPage(app: AppModel) {
    var text by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var typing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(Unit) { try { text = app.morpheus.ownStatus() } catch (_: Exception) {} }
    fun save(to: String) {
        busy = true
        scope.launch { try { app.morpheus.setStatus(to); app.refreshStatus(); app.closePage() } catch (e: Exception) { error = e.sentence(); busy = false } }
    }
    PageFrame(app, "Set status", "page-status") {
        SettingsGroup(t("Set status"), "status") {
            ListRow(t("What are you up to?"), "status-row", supporting = text.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_mood) }, onClick = { typing = true })
            if (text.isNotBlank()) ListRow(t("Clear status"), "status-clear", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_close) }, enabled = !busy, onClick = { save("") })
            ListRow(t("Save"), "status-save", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check) }, enabled = !busy && text.isNotBlank(), onClick = { save(text) })
        }
        if (typing) SettingsTextDialog(
            title = t("Set status"), value = text, onChange = { text = it }, label = t("What are you up to?"),
            fieldTag = "status-input", confirm = t("Done"), confirmTag = "status-input-save",
            onConfirm = { typing = false }, onDismiss = { typing = false },
        )
        Note(null, error)
    }
}

/**
 * A nickname in this room (#454, #927): the note about who sees it, the nickname as a row (typed in its dialog, #881) and Save.
 */
@Composable
private fun NicknamePage(app: AppModel, page: PageRequest) {
    var text by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var typing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(page.roomId) { try { text = app.morpheus.nicknameOf(page.roomId) } catch (_: Exception) {} }
    PageFrame(app, "Set nickname", "page-nickname") {
        SettingsNote(app.morpheus.nicknameBlurb(page.extra), tag = "nickname-blurb")
        SettingsGroup(t("Nickname"), "nickname") {
            ListRow(t("Nickname"), "nickname-row", supporting = text.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { typing = true })
            ListRow(
                t("Save"), "nickname-save",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check) },
                enabled = !busy,
                onClick = {
                    busy = true
                    scope.launch { try { app.morpheus.setNickname(page.roomId, text); app.nicknamesChanged(); app.closePage() } catch (e: Exception) { error = e.sentence(); busy = false } }
                },
            )
        }
        if (typing) SettingsTextDialog(
            title = t("Nickname"), value = text, onChange = { text = it }, label = t("Nickname"),
            fieldTag = "nickname-input", confirm = t("Done"), confirmTag = "nickname-input-save",
            onConfirm = { typing = false }, onDismiss = { typing = false },
        )
        Note(null, error)
    }
}

/**
 * A person's whole profile (#456, #927): who they are, their status, and the servers you share with them — settings rows, with the
 * Message action as the last row of the page, at the foot near the thumb (#868).
 */
@Composable
private fun FullProfilePage(app: AppModel, page: PageRequest) {
    var found by remember { mutableStateOf<uniffi.morpheus_ffi.FullProfile?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(page.roomId) { try { found = app.morpheus.fullProfile(page.roomId) } catch (e: Exception) { error = e.sentence() } }
    PageFrame(app, "Profile", "page-full-profile") {
        val profile = found
        if (profile != null) {
            SettingsGroup(null, "full-profile") {
                SettingsInfoRow(
                    profile.name, "full-profile-row",
                    headlineTag = "full-profile-name",
                    supporting = profile.userId, supportingTag = "full-profile-id",
                    leading = { Avatar(profile.avatar, profile.name, Size.avatar) },
                    large = true,
                )
                profile.status?.let { SettingsInfoRow(it, "full-profile-status-row", headlineTag = "full-profile-status") }
                if (profile.isMe) SettingsInfoRow(t("This is you"), "full-profile-me-row", headlineTag = "full-profile-me")
            }
            if (!profile.isMe) {
                SettingsGroup(profile.mutualHeading, "full-profile-mutual") {
                    for (server in profile.servers) SettingsInfoRow(server, "full-profile-server-row-$server", headlineTag = "full-profile-server-$server")
                    ListRow(
                        t("Message"), "full-profile-message",
                        leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_chat_bubble) },
                        onClick = {
                            scope.launch { try { app.closePage(); app.openNewRoom(app.morpheus.startDm(profile.userId)) } catch (e: Exception) { error = e.sentence() } }
                        },
                    )
                }
            }
        }
        Note(null, error)
    }
}

/**
 * Report a person's profile (#927): why, typed in the dialog its row opens (#881), and the report as the page's last row.
 */
@Composable
private fun ReportUserPage(app: AppModel, page: PageRequest) {
    var reason by remember { mutableStateOf("") }
    var ok by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var typing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    PageFrame(app, "Report user profile", "page-report-user") {
        SettingsNote(t("Tell the admins of the server what is wrong with this person's profile."))
        SettingsGroup(t("Report user profile"), "report-user") {
            ListRow(t("Reason"), "report-user-reason-row", supporting = reason.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { typing = true })
            ListRow(
                t("Report"), "report-user-send",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_flag) },
                onClick = {
                    scope.launch { try { ok = app.morpheus.reportUser(page.roomId, reason); error = null } catch (e: Exception) { error = e.sentence(); ok = null } }
                },
            )
        }
        if (typing) SettingsTextDialog(
            title = t("Reason"), value = reason, onChange = { reason = it }, label = t("Reason"),
            fieldTag = "report-user-reason", confirm = t("Done"), confirmTag = "report-user-reason-save",
            onConfirm = { typing = false }, onDismiss = { typing = false },
        )
        Note(ok, error)
    }
}

/**
 * A per-server profile (#451, #927): the name typed in the dialog its row opens (#881), the picture row, and Save as the last row.
 */
@Composable
private fun ProfilePage(app: AppModel, page: PageRequest) {
    var blurb by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }
    var square by remember { mutableStateOf<ByteArray?>(null) }
    var ok by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var typing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val picker = rememberPicturePicker { bytes -> square = bytes }
    LaunchedEffect(Unit) {
        try { app.morpheus.serverProfile(page.roomId).let { blurb = it.blurb; name = it.name } } catch (e: Exception) { error = e.message }
    }
    PageFrame(app, "Edit per-server profile", "page-profile") {
        SettingsNote(blurb, tag = "profile-blurb")
        SettingsGroup(t("Profile"), "profile") {
            ListRow(t("Name"), "profile-name-row", supporting = name.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { typing = true })
            ListRow(t("Change picture"), "profile-picture", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_image) }, trailing = { SettingsChevron() }, onClick = { picker.pick() })
            ListRow(
                t("Save"), "profile-save",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check) },
                onClick = {
                    scope.launch {
                        try { app.morpheus.saveServerProfile(page.roomId, name, "picture.png", square ?: ByteArray(0)); ok = t("Saved for this server."); error = null } catch (e: Exception) { error = e.message; ok = null }
                    }
                },
            )
        }
        picker.Show()
        if (typing) SettingsTextDialog(
            title = t("Name"), value = name, onChange = { name = it }, label = t("Name"),
            fieldTag = "profile-name", confirm = t("Done"), confirmTag = "profile-name-save",
            onConfirm = { typing = false }, onDismiss = { typing = false },
        )
        Note(ok, error)
    }
}

/**
 * The lock's unlock screen (#542, #935): the phone's own screen lock (fingerprint or device credential), not an app password.
 * The page carries no chat content and no field; a failure or dismiss keeps the chat locked, and Unlock (the page's last row)
 * or coming back to the app opens the phone's prompt again.
 */
@Composable
private fun UnlockPage(app: AppModel, page: PageRequest) {
    val context = LocalContext.current
    val activity = remember(context) { Biometrics.activityOf(context) }
    val foreground by dev.morpheus.app.AppState.foregroundFlow.collectAsState()
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val words = remember { app.morpheus.lockWords() }
    // The phone's own prompt opens over this blank lock screen (no chat content, no app password); a dismiss or
    // failure keeps the chat locked, and the button (or coming back to the app) opens the prompt again.
    fun attempt() {
        if (busy || activity == null) return
        busy = true
        Biometrics.authenticate(activity, t("Unlock this chat"), t("Use your fingerprint or screen lock")) { ok ->
            if (!ok) {
                busy = false
                return@authenticate
            }
            scope.launch {
                try {
                    app.morpheus.unlockRoomBiometric(page.roomId)
                    app.locksChanged()
                    val room = app.sidebar.value?.scopes?.flatMap { it.sections }?.flatMap { it.rooms }?.firstOrNull { it.id == page.roomId }
                    if (app.page.value === page) {
                        app.closePage()
                        room?.let { app.openUnlocked(it) }
                    }
                } catch (_: Exception) {
                } finally {
                    busy = false
                }
            }
        }
    }
    LaunchedEffect(foreground) { if (foreground) attempt() }
    PageFrame(app, page.extra.ifEmpty { t("Locked") }, "page-unlock") {
        SettingsGroup(words.lockedTitle, "unlock") {
            ListRow(
                t("Unlock"), "unlock-submit",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_lock_open) },
                enabled = !busy,
                onClick = { attempt() },
            )
        }
    }
}

/**
 * Lock a room with the phone's own screen lock (#542, #935, #927): a settings note and the action as the page's last row,
 * near the thumb (#902). A phone with no screen lock is told one is needed and offered Android's security settings there.
 */
@Composable
private fun LockSetPage(app: AppModel, page: PageRequest) {
    val context = LocalContext.current
    val foreground by dev.morpheus.app.AppState.foregroundFlow.collectAsState()
    var error by remember { mutableStateOf<String?>(null) }
    var available by remember { mutableStateOf(Biometrics.available(context)) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(foreground) { available = Biometrics.available(context) }
    PageFrame(app, t("Lock with fingerprint…"), "page-lock-set") {
        if (!available) {
            SettingsNote(
                t("To lock a chat, set a screen lock (PIN, pattern, password or biometrics) on this phone first."),
                tag = "lock-needs-screen-lock",
            )
            SettingsGroup(t("Lock with fingerprint…"), "lock-set") {
                ListRow(
                    t("Open phone security settings"), "lock-open-security-settings",
                    leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_lock) },
                    trailing = { SettingsChevron() },
                    onClick = {
                        val intent = android.content.Intent(android.provider.Settings.ACTION_SECURITY_SETTINGS).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
                        try { context.startActivity(intent) } catch (_: Exception) {}
                    },
                )
            }
        } else {
            SettingsNote(t("This chat will open only with your fingerprint or screen lock, on this device: its messages are hidden from the list, notifications, the inbox and search while it is locked. Locks hide this chat in Morpheus on this device; they don't encrypt it further, and other devices are not affected."))
            SettingsGroup(t("Lock with fingerprint…"), "lock-set") {
                ListRow(
                    t("Lock with fingerprint…"), "lock-set-submit",
                    leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_lock) },
                    onClick = {
                        scope.launch {
                            try {
                                app.morpheus.setLockBiometric(page.roomId)
                                app.locksChanged()
                                app.lockIfOpen(page.roomId)
                                app.closePage()
                            } catch (e: Exception) {
                                error = e.message
                            }
                        }
                    },
                )
            }
        }
        Note(null, error)
    }
}

/**
 * Take a lock away (#542, #935, #927): what removing the lock means and the action as a settings row, asking the phone's own
 * screen lock first.
 */
@Composable
private fun LockRemovePage(app: AppModel, page: PageRequest) {
    val context = LocalContext.current
    val activity = remember(context) { Biometrics.activityOf(context) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    fun remove() {
        if (busy || activity == null) return
        busy = true
        Biometrics.authenticate(activity, t("Remove lock"), t("Use your fingerprint or screen lock")) { ok ->
            if (!ok) {
                busy = false
                return@authenticate
            }
            scope.launch {
                try {
                    app.morpheus.removeLockBiometric(page.roomId)
                    app.locksChanged()
                    app.closePage()
                } catch (e: Exception) {
                    error = e.message
                } finally {
                    busy = false
                }
            }
        }
    }
    PageFrame(app, t("Remove lock…"), "page-lock-remove") {
        SettingsNote(t("Remove the lock from this chat? Its messages will show again without the phone's screen lock."))
        SettingsGroup(t("Remove lock…"), "lock-remove") {
            ListRow(
                t("Remove lock…"), "lock-remove-submit",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_lock_open) },
                danger = true,
                enabled = !busy,
                onClick = { remove() },
            )
        }
        Note(null, error)
    }
}
