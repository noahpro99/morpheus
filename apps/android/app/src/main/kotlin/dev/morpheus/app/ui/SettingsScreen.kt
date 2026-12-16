package dev.morpheus.app.ui

import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.semantics
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.material3.Surface
import androidx.compose.ui.text.style.TextOverflow
import dev.morpheus.app.People
import dev.morpheus.app.syncStates
import dev.morpheus.app.openLink
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.BorderStroke
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.morpheus.app.AppModel
import dev.morpheus.app.sentence
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.NotifyDefaults

/**
 * Settings, swiped like the lists and a chat (#613): on a page the finger takes the page away with Settings home drawn under it; on the home a swipe
 * left brings the page last opened in, which the list marks. The same shared swipe (SwipeBack) as You and the other pushed screens.
 */
@Composable
fun SettingsScreen(app: AppModel) {
    // Opened by a tap, Settings slides in from the right over You (shared axis X, #878); brought by a swipe, it is already in place, the finger having put it there.
    val slides = remember { dev.morpheus.app.AppState.settingsEnter }
    val slide = remember { androidx.compose.animation.core.Animatable(if (slides) 1f else 0f) }
    androidx.compose.runtime.LaunchedEffect(Unit) { if (slides) slide.animateTo(0f, Motion.slide()) }
    androidx.compose.foundation.layout.Box(
        Modifier.fillMaxSize()
            .layout { m, c -> val p = m.measure(c); layout(p.width, p.height) { p.place((slide.value * p.width).toInt(), 0) } }
            .onGloballyPositioned { dev.morpheus.app.AppState.slide(4, it.positionInWindow().x) },
    ) { SettingsContent(app, androidx.compose.foundation.lazy.rememberLazyListState()) }
}

@Composable
private fun SettingsContent(app: AppModel, groupList: androidx.compose.foundation.lazy.LazyListState) {
    BackHandler { app.closeSettings() }
    val page by app.settingsPage.collectAsState()
    val last by app.lastSettingsPage.collectAsState()
    if (page == null) {
        val remembered = last
        val searching by app.settingsSearchOpen.collectAsState()
        androidx.compose.foundation.layout.Box(Modifier.fillMaxSize()) {
            SwipeBack(
                Modifier.fillMaxSize(),
                // A swipe left follows the finger to the page last opened; with none yet it does nothing (it does not close Settings).
                leftGoes = remembered != null,
                next = remembered?.let { l -> { SettingsLayer(app, l, remembered, "settings-next", groupList) } },
                onNext = { remembered?.let { app.openSettingsPage(it) } },
            ) { SettingsLayer(app, null, remembered, "settings-screen", groupList) }
            // The Settings search is the quick switcher limited to settings (#631): over the list, swiped away like it, Back closes it.
            if (searching) SwipeBack(Modifier.fillMaxSize()) { QuickFind(app, settings = true) }
        }
    } else {
        SwipeBack(
            Modifier.fillMaxSize(),
            under = { androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.settingsUnderSeen = true }; SettingsLayer(app, null, page, "settings-under", groupList) },
            leftGoes = false,
        ) { SettingsLayer(app, page, last, "settings-screen", groupList) }
    }
}

/** One whole Settings screen: its bar and the list of groups (`page` null) or one group. `last` is the group the list marks. */
@Composable
private fun SettingsLayer(app: AppModel, page: String?, last: String?, tag: String, groupList: androidx.compose.foundation.lazy.LazyListState) {
    val language by app.language.collectAsState()
    val look by app.appearance.collectAsState()
    val t: (String) -> String = remember(language) { { app.t(it) } }
    var problem by remember { mutableStateOf<String?>(null) }

    fun attempt(block: () -> Unit) {
        try {
            problem = null
            block()
        } catch (e: Exception) {
            problem = e.sentence()
        }
    }

    // What went wrong is said in a toast.
    LaunchedEffect(problem) { problem?.let { Toasts.say(it, "settings-error", long = true) } }
    // A page rests at its end; one opened by a search hit shows its start, where the setting is (the page scrolls from the bottom, so the start is the far end).
    val pageScroll = remember(page) { androidx.compose.foundation.ScrollState(0) }
    val anchor by app.settingsAnchor.collectAsState()
    // Room above the first item (#612, #658): the page scrolls down until its top item is around halfway down the page; a search hit shows the start without that room.
    var reachPx by remember(page) { androidx.compose.runtime.mutableIntStateOf(0) }
    val anchorHolder = remember(page, anchor) { SettingsAnchor(anchor) }
    // (Only for an anchor no section claimed: a section that did brings itself into view instead.)
    LaunchedEffect(page, anchor, pageScroll.maxValue, reachPx) { if (anchor != null && pageScroll.maxValue > reachPx && !anchorHolder.claimed) pageScroll.scrollTo(pageScroll.maxValue - reachPx) }
    // No title bar on a settings page (#878): the page opens on its first section, whose header names it.
    // The section a search hit opened brings itself into view (#882): the page start is not where a setting is on a tall page.
    androidx.compose.runtime.CompositionLocalProvider(LocalSettingsAnchor provides anchorHolder) {
    ScreenScaffold(tag, {}) { inner ->
        if (page == null) SettingsGroups(app, t, Modifier.padding(inner), groupList, last) else androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize().padding(inner)) {
        val reach = maxHeight / 2
        reachPx = with(androidx.compose.ui.platform.LocalDensity.current) { reach.roundToPx() }
        // A page rests at the bottom, near the thumb (#482, #868): a short one sits low with room above, a long one starts scrolled to its
        // end; the room above the first item lets a search hit come to about halfway down.
        BottomFirst(
            "settings-page-body", state = pageScroll, reverse = true,
            contentPadding = androidx.compose.foundation.layout.PaddingValues(top = reach + Space.lg, bottom = Space.lg),
        ) {
            if (page == "Appearance") {
            // Ordered for the thumb (#902): Theme, the most fun and most used (and its Custom colour picker), is lowest,
            // at the bottom of the page; Language, Time format, Zoom and Layout are above it.
            SettingsGroup(t("Language"), "language") {
            for (choice in app.morpheus.languages()) {
                ChoiceRow(choice.name, app.morpheus.languageChoice() == choice.code, "language-${choice.code}") {
                    attempt { app.useLanguage(choice.code) }
                }
            }
            }

            SettingsGroup(t("Time format"), "time") {
            var clock24 by remember { mutableStateOf(app.morpheus.clock24Hour()) }
            ToggleRow(t("24-hour time"), clock24, "clock-24-hour") { _ ->
                attempt { app.morpheus.setClock24Hour(!clock24); clock24 = app.morpheus.clock24Hour(); dev.morpheus.app.ui.Words.changed() }
            }
            }

            LayoutSettings(app, t, ::attempt)

            ThemeSettings(app, t, look, ::attempt)
            }

            if (page == "Notifications") {
            // What notifications do on this device (#449). Ordered for the thumb (#902): the device's own switches are the
            // most used, at the bottom; above them what a notification shows, the link previews, and at the very top the
            // defaults for rooms and DMs. Those two need the homeserver (#914): they are a request, so they arrive a moment
            // after the page opens, and they sit at the bottom-first page's far end, where new rows go off-screen above the
            // viewport, behind grey rows of the choices' exact size from the first frame: no row already drawn ever moves.
            var previews by remember { mutableStateOf(app.morpheus.previewSettings()) }
            var defaults by remember { mutableStateOf<NotifyDefaults?>(null) }
            LaunchedEffect(Unit) {
                // Slow on purpose in a test, so the grey rows can be seen (#914).
                if (dev.morpheus.app.AppState.notifyDelayMs > 0) kotlinx.coroutines.delay(dev.morpheus.app.AppState.notifyDelayMs)
                try { defaults = app.morpheus.notifyDefaults() } catch (_: Exception) {}
            }
            val scope = androidx.compose.runtime.rememberCoroutineScope()

            val shown = defaults
            for ((dm, label) in listOf(false to "Group rooms", true to "Direct messages")) {
                val current = when {
                    shown == null -> null
                    dm -> shown.dms
                    else -> shown.rooms
                }
                SettingsGroup(t(label), if (dm) "notify-dms" else "notify-rooms") {
                    if (current == null) {
                        // The choices are not known yet: two rows of their exact size hold their place (#914).
                        for (i in 0 until 2) ChoiceSkeleton("notify-skeleton-${if (dm) "dms" else "rooms"}-$i")
                    } else {
                        for ((mode, words) in listOf("all" to "All messages", "mentions" to "Only mentions")) {
                            ChoiceRow(t(words), current == mode, "notify-${if (dm) "dms" else "rooms"}-$mode") {
                                scope.launch {
                                    try {
                                        app.morpheus.setNotifyDefault(dm, mode)
                                        defaults = app.morpheus.notifyDefaults()
                                    } catch (e: Exception) {
                                        problem = e.sentence()
                                    }
                                }
                            }
                        }
                    }
                }
            }

            SettingsGroup(t("Link previews"), "previews") {
            ToggleRow(t("Show a card under messages with a link"), previews.enabled, "previews-enabled") { _ ->
                attempt { app.morpheus.setPreviewSettings(!previews.enabled, previews.inEncrypted); previews = app.morpheus.previewSettings() }
            }
            ToggleRow(t("Also in encrypted rooms (the homeserver is told the link)"), previews.inEncrypted, "previews-encrypted") { _ ->
                attempt { app.morpheus.setPreviewSettings(previews.enabled, !previews.inEncrypted); previews = app.morpheus.previewSettings() }
            }
            }

            NotificationSettings(app, t, ::attempt)
            }

            if (page == "VoiceVideo") {
            VoicePage(app, t)
            }

            if (page == "Bridges") {
            SettingsGroup(t("Bridges"), "bridges") {
            ListRow(t("Connect a network"), "settings-bridges", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_link) }, trailing = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_chevron_right) }, onClick = { app.openBridges() })
            }
            }

            if (page == "Account") AccountPage(app, t) { text, tag -> Toasts.say(text, tag, long = tag == "settings-error") }
            if (page == "Security") SecurityPage(app, t)
            if (page == "Help") HelpPage(app, t)
            if (page == "StreamerMode") StreamerPage(app, t)
        }
        }
    }
    }
}

private fun argb(v: UInt) = opaqueColour(v)

/**
 * Appearance's layout rows, together so the first-run setup (#934) shows exactly what Settings > Appearance
 * shows (#894 chat bubbles, #542 zoom, #655 the rail): the same groups, rows and tags, no second implementation.
 */
@Composable
fun LayoutSettings(app: AppModel, t: (String) -> String, attempt: (() -> Unit) -> Unit, onboarding: Boolean = false) {
    val bubbles by app.chatBubbles.collectAsState()
    SettingsGroup(t("Chat bubbles"), "bubbles") {
        // Chat bubbles (#894): the shared setting, off by default; the timeline reads it as soon as it changes.
        ToggleRow(
            t("Chat bubbles"), bubbles, "chat-bubbles",
            supporting = t("Messages sit in bubbles, yours on the right and everyone else's on the left."),
        ) { on ->
            attempt { app.setChatBubbles(on) }
        }
    }
    val zoom by app.uiZoom.collectAsState()
    SettingsGroup(t("Zoom"), "zoom") {
        ListRow(zoom.label, "zoom-value", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_open_in_full) }, trailing = {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                IconAction(dev.morpheus.app.R.drawable.ic_ms_remove, t("Zoom out"), "zoom-out", { app.stepZoom(-1) })
                IconAction(dev.morpheus.app.R.drawable.ic_ms_add, t("Zoom in"), "zoom-in", { app.stepZoom(1) })
            }
        })
        ListRow(t("Reset"), "zoom-reset", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_refresh) }, onClick = { app.stepZoom(0) })
    }
    SettingsGroup(if (onboarding) null else t("Layout"), "layout") {
        val leftRail by app.leftRail.collectAsState()
        ToggleRow(t("Left rail and top-down lists"), leftRail, "left-rail") { _ ->
            attempt { app.setLeftRail(!leftRail) }
        }
    }
}

/**
 * Notifications' device rows, together so the first-run setup (#934) shows exactly the rows Settings > Notifications
 * shows (#449, #914): what a notification may show, and this device's own notifications and sounds.
 */
@Composable
fun NotificationSettings(app: AppModel, t: (String) -> String, attempt: (() -> Unit) -> Unit, onboarding: Boolean = false) {
    val context = androidx.compose.ui.platform.LocalContext.current
    var device by remember { mutableStateOf(app.morpheus.notifyDevice()) }
    SettingsGroup(t("What a notification shows"), "notify-content") {
        for (choice in remember { app.morpheus.notifyContentChoices() }) {
            ChoiceRow(choice.label, device.content == choice.key, "notify-content-${choice.key}") {
                attempt { app.morpheus.setNotifyContent(choice.key); device = app.morpheus.notifyDevice() }
            }
        }
    }
    SettingsGroup(if (onboarding) null else t("Notifications"), "notifications") {
        ToggleRow(t("Notifications on this device"), device.enabled, "notify-device") { _ ->
            attempt { app.morpheus.setNotifyEnabled(!device.enabled); device = app.morpheus.notifyDevice() }
        }
        ToggleRow(t("Message sounds"), device.sounds, "notify-sounds") { _ ->
            attempt { app.morpheus.setNotifySounds(!device.sounds); device = app.morpheus.notifyDevice() }
        }
        // The system's own page for this app's notification channels (their sound, importance and lock-screen look).
        ListRow(t("System notification settings"), "notify-system", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_settings) }, trailing = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_chevron_right) }, onClick = {
            context.startActivity(android.content.Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, context.packageName).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK))
        })
    }
}


/**
 * A choice row before its words are known (#914): a real [androidx.compose.material3.ListItem] in the group's colours, so it
 * is exactly the size of the [ChoiceRow] that replaces it — its radio's circle and one line of text, in grey. Drawn from the
 * first frame where the row will be, so nothing the page already shows moves when the words arrive.
 */
@Composable
private fun ChoiceSkeleton(tag: String) {
    androidx.compose.material3.ListItem(
        headlineContent = { SkeletonBar(120.dp, 16.dp) },
        leadingContent = { SkeletonBar(20.dp, 20.dp, round = true) },
        modifier = Modifier.fillMaxWidth().settingsRow().testTag(tag),
        colors = rowColours(false, false),
    )
}

/** What the phone has under each of the desktop's groups. */
private val supported = listOf("Account", "Security", "Help", "Notifications", "Appearance", "Bridges", "VoiceVideo", "StreamerMode")

/** The groups, each opening its page, with the search bar at the bottom: the quick switcher limited to settings (#631), as a list's bar opens it. */
@Composable
private fun SettingsGroups(app: AppModel, t: (String) -> String, modifier: Modifier, groupList: androidx.compose.foundation.lazy.LazyListState, last: String? = null) {
    val groups = remember { uniffi.morpheus_ffi.settingsGroups().filter { it.key in supported && it.key != "Account" } }
    Column(modifier.fillMaxWidth().testTag("settings-groups")) {
        // Bottom-up (#482): the first group is the lowest, just above the search bar, and the rest stack upward; the list rests at the bottom.
        androidx.compose.foundation.layout.BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
        // Room above the first group (#612, #658): scrolled down, the top group comes to around halfway down the page.
        BottomFirstList(
            "settings-groups-list", groupList, reverse = true, spacing = 0.dp,
            contentPadding = androidx.compose.foundation.layout.PaddingValues(top = maxHeight / 2),
        ) {
            // Ordered for the thumb (#902): in this reversed list the first item is the bottom row, so the profile row
            // (a tap edits the profile) is first, just above the search bar, with Switch account under it in the same
            // group (#911); then an update when there is one, then the pages from Appearance (the most used) up to Help
            // & Feedback, and at the top, far from the hand, Sign out in a group of its own (danger).
            item(key = "settings-home-profile") { HomeProfile(app, t) }
            item(key = "settings-home-update") {
                val offer by app.update.collectAsState()
                offer?.let { found ->
                    val context = androidx.compose.ui.platform.LocalContext.current
                    SettingsGroup(null, "home-update") {
                        ListRow(found.headline, "update-notice", supporting = found.detail, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_refresh) }) { context.openLink(found.link) }
                    }
                }
            }
            item(key = "settings-home-groups") {
                // One container of the group rows, like the phone's settings (#838); the list stays bottom-first (#482): the
                // pages are ordered by likely use (#902), Appearance lowest next to the hand, Help & Feedback highest.
                SettingsGroup(null, "home") {
                for (group in groups.asReversed()) {
                val icon = glyphDrawable(group.glyph)
                ListRow(
                    t(group.label), "settings-group-${group.key.lowercase()}",
                    modifier = Modifier.semantics { if (group.key == last) stateDescription = t("Last opened") },
                    selected = group.key == last,
                    leading = icon?.let { { GlyphIcon(it) } },
                    trailing = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_chevron_right) },
                ) { app.openSettingsPage(group.key) }
                }
                }
            }
            item(key = "settings-home-signout") {
                SettingsGroup(null, "home-signout") {
                    ListRow(t("Sign out"), "sign-out", danger = true, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_logout) }) { app.askSignOut() }
                }
            }
        }
        }
        ListSearchBar(app, t("Search settings"), onOpen = { app.openSettingsSearch() }, bell = false)
    }
}

/** The generated drawable for a desktop icon name (`user`, `bell`), if there is one. */
@Composable
private fun glyphDrawable(name: String): Int? {
    val context = androidx.compose.ui.platform.LocalContext.current
    return symbolDrawable(context, name)
}

/** The profile at the foot of Settings home (#878, #902): the picture, the name over the account, and the presence with the status message. A tap edits the profile (My Account: picture, name, status). Under it, in the same group, Switch account (#911). */
@Composable
private fun HomeProfile(app: AppModel, t: (String) -> String) {
    val account = app.morpheus.account()
    val userId = account?.userId.orEmpty()
    val names by People.names.collectAsState()
    androidx.compose.runtime.LaunchedEffect(userId) { People.want(userId); app.refreshStatus() }
    val own by app.ownProfile.collectAsState()
    val ownKey by app.ownAvatarKey.collectAsState()
    val name = own?.name ?: People.nameOf(userId, names)
    val status by app.ownStatus.collectAsState()
    val sync by remember { app.morpheus.syncStates() }.collectAsState(initial = "")
    val online = sync == "running" || sync.isEmpty()
    SettingsGroup(null, "home-profile") {
        SettingsInfoRow(
            name, "profile-row", headlineTag = "profile-name", lines = 1,
            supporting = userId, supportingTag = "account",
            leading = { Avatar(own?.avatar, name, Size.avatarLg, key = ownKey) },
            onClick = { app.openSettingsPage("Account", null) },
            trailing = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_chevron_right) },
            more = {
                Row(Modifier.testTag("profile-presence"), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                    Surface(Modifier.size(12.dp).clip(CircleShape), color = if (online) Identity.Green else MaterialTheme.colorScheme.onSurfaceVariant) {}
                    Text(if (online) t("Online") else t("Offline"), Modifier.testTag("profile-status"), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    if (status.isNotBlank()) {
                        Text("·", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        Text(status, Modifier.weight(1f, fill = false).testTag("profile-status-message"), maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            },
        )
        // #911: Switch account is the profile group's own last row, so the account you switch from stays at the bottom, by
        // the thumb, in the same Material 3 group as the profile.
        ListRow(t("Switch account"), "account-switch", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_unfold_more) }) { app.openAccountSwitcher() }
    }
}
