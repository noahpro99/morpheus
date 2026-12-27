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
import uniffi.morpheus_ffi.Appearance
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
                onNext = { remembered?.let { app.openSettingsPage(it, animate = false) } },
            ) { SettingsLayer(app, null, remembered, "settings-screen", groupList) }
            // The Settings search is the quick switcher limited to settings (#631): over the list, swiped away like it, Back closes it.
            if (searching) SwipeBack(Modifier.fillMaxSize()) { PushedIn { QuickFind(app, settings = true) } }
        }
    } else {
        // Opened by a tap, the page slides in from the right on the swipes' own spec (#1018); brought by a swipe left, it is already in place under the finger.
        val slides = remember { dev.morpheus.app.AppState.settingsPageEnter }
        SwipeBack(
            Modifier.fillMaxSize(),
            enter = slides,
            under = { androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.settingsUnderSeen = true }; SettingsLayer(app, null, page, "settings-under", groupList) },
            leftGoes = false,
        ) {
            androidx.compose.foundation.layout.Box(Modifier.fillMaxSize().onGloballyPositioned { dev.morpheus.app.AppState.slide(5, it.positionInWindow().x) }) {
                SettingsLayer(app, page, last, "settings-screen", groupList)
            }
        }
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
            // Each page is the core's definition of it (#963): its sections, their order, titles, rows, ids, labels and icons; this draws them in Material 3.
            when (page) {
                "Appearance" -> AppearancePage(app, t, look, ::attempt)
                "Notifications" -> NotificationsPage(app, t, ::attempt) { problem = it }
                "VoiceVideo" -> VoicePage(app, t)
                "Bridges" -> BridgesPage(app)
                "Account" -> AccountPage(app, t) { text, tag -> Toasts.say(text, tag, long = tag == "settings-error") }
                "Security" -> SecurityPage(app, t)
                "Help" -> HelpPage(app, t)
                "StreamerMode" -> StreamerPage(app, t)
            }
        }
        }
    }
    }
}

private fun argb(v: UInt) = opaqueColour(v)

/** Settings > Appearance, the core's sections from the top: the language, the time format, the chat bubbles, the zoom, the layout and, lowest by the thumb (#902), the theme. */
@Composable
private fun AppearancePage(app: AppModel, t: (String) -> String, look: Appearance, attempt: (() -> Unit) -> Unit) {
    val def = rememberScreen("settings:Appearance")
    for (section in def.topDown()) when (section.id) {
        "language" -> CoreGroup(section) {
            for (choice in app.morpheus.languages()) {
                ChoiceRow(choice.name, app.morpheus.languageChoice() == choice.code, "language-${choice.code}") {
                    attempt { app.useLanguage(choice.code) }
                }
            }
        }
        "time" -> CoreGroup(section) {
            var clock24 by remember { mutableStateOf(app.morpheus.clock24Hour()) }
            CoreToggle(section.row("clock-24-hour"), clock24) { _ ->
                attempt { app.morpheus.setClock24Hour(!clock24); clock24 = app.morpheus.clock24Hour(); dev.morpheus.app.ui.Words.changed() }
            }
        }
        "bubbles", "zoom", "layout" -> LayoutSection(app, section, attempt)
        "theme" -> ThemeSettings(app, t, look, attempt, section = section)
    }
}

/** Settings > Bridges: the one row that opens the bridges screen. */
@Composable
private fun BridgesPage(app: AppModel) {
    val def = rememberScreen("settings:Bridges")
    for (section in def.topDown()) CoreGroup(section) {
        CoreRow(section.row("settings-bridges")) { app.openBridges() }
    }
}

/** Settings > Notifications from the top: the defaults for group rooms and direct messages, the link previews, what a notification shows, and this device's switches. */
@Composable
private fun NotificationsPage(app: AppModel, t: (String) -> String, attempt: (() -> Unit) -> Unit, problem: (String) -> Unit) {
    // What notifications do on this device (#449). Ordered for the thumb (#902): the device's own switches are the
    // most used, at the bottom; above them what a notification shows, the link previews, and at the very top the
    // defaults for rooms and DMs. Those two need the homeserver (#914): they are a request, so they arrive a moment
    // after the page opens, and they sit at the bottom-first page's far end, where new rows go off-screen above the
    // viewport, behind grey rows of the choices' exact size from the first frame: no row already drawn ever moves.
    val def = rememberScreen("settings:Notifications")
    var previews by remember { mutableStateOf(app.morpheus.previewSettings()) }
    var defaults by remember { mutableStateOf<NotifyDefaults?>(null) }
    LaunchedEffect(Unit) {
        // Slow on purpose in a test, so the grey rows can be seen (#914).
        if (dev.morpheus.app.AppState.notifyDelayMs > 0) kotlinx.coroutines.delay(dev.morpheus.app.AppState.notifyDelayMs)
        try { defaults = app.morpheus.notifyDefaults() } catch (_: Exception) {}
    }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val shown = defaults
    for (section in def.topDown()) when (section.id) {
        "notify-rooms", "notify-dms" -> {
            val dm = section.id == "notify-dms"
            val current = when {
                shown == null -> null
                dm -> shown.dms
                else -> shown.rooms
            }
            CoreGroup(section) {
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
                                    problem(e.sentence())
                                }
                            }
                        }
                    }
                }
            }
        }
        "previews" -> CoreGroup(section) {
            CoreToggle(section.row("previews-enabled"), previews.enabled) { _ ->
                attempt { app.morpheus.setPreviewSettings(!previews.enabled, previews.inEncrypted); previews = app.morpheus.previewSettings() }
            }
            CoreToggle(section.row("previews-encrypted"), previews.inEncrypted) { _ ->
                attempt { app.morpheus.setPreviewSettings(previews.enabled, !previews.inEncrypted); previews = app.morpheus.previewSettings() }
            }
        }
        "notify-content", "notifications" -> DeviceNotifications(app, section, attempt)
    }
}

/**
 * Appearance's layout sections (the chat bubbles, the zoom and the layout), drawn from the core's definition of each, so the first-run setup (#934)
 * shows exactly what Settings > Appearance shows (#894 chat bubbles, #542 zoom, #655 the rail): the same groups, rows and tags, no second implementation.
 */
@Composable
private fun LayoutSection(app: AppModel, section: uniffi.morpheus_ffi.ScreenSection, attempt: (() -> Unit) -> Unit, onboarding: Boolean = false) {
    when (section.id) {
        "bubbles" -> {
            val bubbles by app.chatBubbles.collectAsState()
            CoreGroup(section) {
                // Chat bubbles (#894): the shared setting, off by default; the timeline reads it as soon as it changes.
                CoreToggle(section.row("chat-bubbles"), bubbles) { on -> attempt { app.setChatBubbles(on) } }
            }
        }
        "zoom" -> {
            val zoom by app.uiZoom.collectAsState()
            val value = section.row("zoom-value")
            CoreGroup(section) {
                ListRow(zoom.label, value.id, leading = leadingOf(value), trailing = {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                        IconAction(dev.morpheus.app.R.drawable.ic_ms_remove, app.t("Zoom out"), "zoom-out", { app.stepZoom(-1) })
                        IconAction(dev.morpheus.app.R.drawable.ic_ms_add, app.t("Zoom in"), "zoom-in", { app.stepZoom(1) })
                    }
                })
                CoreRow(section.row("zoom-reset")) { app.stepZoom(0) }
            }
        }
        "layout" -> CoreGroup(section, title = !onboarding) {
            val leftRail by app.leftRail.collectAsState()
            CoreToggle(section.row("left-rail"), leftRail) { _ -> attempt { app.setLeftRail(!leftRail) } }
        }
    }
}

/** The first-run setup's layout step (#934): the core's bubbles, zoom and layout sections, the layout one without its title. */
@Composable
fun LayoutSettings(app: AppModel, t: (String) -> String, attempt: (() -> Unit) -> Unit, onboarding: Boolean = false) {
    val def = rememberScreen("settings:Appearance")
    for (section in def.topDown().filter { it.id in listOf("bubbles", "zoom", "layout") }) LayoutSection(app, section, attempt, onboarding)
}

/**
 * Notifications' device sections, drawn from the core's definition, together so the first-run setup (#934) shows exactly the rows Settings >
 * Notifications shows (#449, #914): what a notification may show, and this device's own notifications and sounds.
 */
@Composable
fun NotificationSettings(app: AppModel, t: (String) -> String, attempt: (() -> Unit) -> Unit, onboarding: Boolean = false) {
    val def = rememberScreen("settings:Notifications")
    for (section in def.topDown().filter { it.id == "notify-content" || it.id == "notifications" }) DeviceNotifications(app, section, attempt, onboarding)
}

@Composable
private fun DeviceNotifications(app: AppModel, section: uniffi.morpheus_ffi.ScreenSection, attempt: (() -> Unit) -> Unit, onboarding: Boolean = false) {
    val context = androidx.compose.ui.platform.LocalContext.current
    var device by remember { mutableStateOf(app.morpheus.notifyDevice()) }
    if (section.id == "notify-content") {
        CoreGroup(section) {
            for (choice in remember { app.morpheus.notifyContentChoices() }) {
                ChoiceRow(choice.label, device.content == choice.key, "notify-content-${choice.key}") {
                    attempt { app.morpheus.setNotifyContent(choice.key); device = app.morpheus.notifyDevice() }
                }
            }
        }
    } else {
        CoreGroup(section, title = !onboarding) {
            CoreToggle(section.row("notify-device"), device.enabled) { _ ->
                attempt { app.morpheus.setNotifyEnabled(!device.enabled); device = app.morpheus.notifyDevice() }
            }
            CoreToggle(section.row("notify-sounds"), device.sounds) { _ ->
                attempt { app.morpheus.setNotifySounds(!device.sounds); device = app.morpheus.notifyDevice() }
            }
            // The system's own page for this app's notification channels (their sound, importance and lock-screen look).
            CoreRow(section.row("notify-system")) {
                context.startActivity(android.content.Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, context.packageName).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK))
            }
        }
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

/** The groups, each opening its page, with the search bar at the bottom: the quick switcher limited to settings (#631), as a list's bar opens it. */
@Composable
private fun SettingsGroups(app: AppModel, t: (String) -> String, modifier: Modifier, groupList: androidx.compose.foundation.lazy.LazyListState, last: String? = null) {
    // The page is the core's definition (#963): the sections, their rows and the order, the ids, labels and icons; the update notice is its flag.
    val offer by app.update.collectAsState()
    val home = rememberScreen("settings", *(if (offer != null) arrayOf("update") else emptyArray()))
    Column(modifier.fillMaxWidth().testTag("settings-groups")) {
        // Bottom-up (#482): the core lists the first row as the lowest, just above the search bar, and the rest stack upward; the list rests at the bottom.
        androidx.compose.foundation.layout.BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
        // Room above the first group (#612, #658): scrolled down, the top group comes to around halfway down the page.
        BottomFirstList(
            "settings-groups-list", groupList, reverse = true, spacing = 0.dp,
            contentPadding = androidx.compose.foundation.layout.PaddingValues(top = maxHeight / 2),
        ) {
            // Ordered for the thumb (#902), by the core: the profile row (a tap edits the profile) just above the search bar with Switch account
            // under it in the same group (#911), then an update when there is one, then the pages from Appearance (the most used) up to Help & Feedback,
            // and at the top, far from the hand, Sign out in a group of its own (danger).
            for (section in home.sections) {
                item(key = "settings-${section.id}") {
                    when (section.id) {
                        "home-profile" -> HomeProfile(app, section, t)
                        "home-update" -> {
                            val found = offer
                            if (found != null) {
                                val context = androidx.compose.ui.platform.LocalContext.current
                                CoreGroup(section) {
                                    CoreRow(section.row("update-notice"), label = found.headline, supporting = found.detail) { context.openLink(found.link) }
                                }
                            }
                        }
                        else -> CoreGroup(section) {
                            // One container of the page rows, like the phone's settings (#838); the list stays bottom-first (#482).
                            for (row in section.topDown()) {
                                val key = (row.action as? uniffi.morpheus_ffi.ScreenAction.Page)?.screen?.let(::settingsPageKey)
                                CoreRow(
                                    row,
                                    modifier = Modifier.semantics { if (key != null && key == last) stateDescription = t("Last opened") },
                                    selected = key != null && key == last,
                                ) {
                                    when (val action = row.action) {
                                        is uniffi.morpheus_ffi.ScreenAction.Page -> app.openSettingsPage(settingsPageKey(action.screen))
                                        is uniffi.morpheus_ffi.ScreenAction.ConfirmCommand -> if (action.name == "sign-out") app.askSignOut()
                                        else -> {}
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        }
        ListSearchBar(app, t("Search settings"), onOpen = { app.openSettingsSearch() }, bell = false)
    }
}

/** The profile at the foot of Settings home (#878, #902): the picture, the name over the account, and the presence with the status message. A tap edits the profile (My Account: picture, name, status). Under it, in the same group, Switch account (#911). */
@Composable
private fun HomeProfile(app: AppModel, section: uniffi.morpheus_ffi.ScreenSection, t: (String) -> String) {
    val profile = section.row("profile-row")
    val switch = section.row("account-switch")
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
    CoreGroup(section) {
        SettingsInfoRow(
            name, profile.id, headlineTag = "profile-name", lines = 1,
            supporting = userId, supportingTag = "account",
            leading = { Avatar(own?.avatar, name, Size.avatarLg, key = ownKey) },
            onClick = { (profile.action as? uniffi.morpheus_ffi.ScreenAction.Page)?.let { app.openSettingsPage(settingsPageKey(it.screen), null) } },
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
        CoreRow(switch) { app.openAccountSwitcher() }
    }
}
