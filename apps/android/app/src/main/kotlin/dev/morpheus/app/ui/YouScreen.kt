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
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsTopHeight
import androidx.compose.foundation.layout.WindowInsets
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

/** You: who is signed in, how the connection is, and the things that are about the account. */
@Composable
fun ProfilePane(model: AppModel, state: Screen.SignedIn) {
    val names by People.names.collectAsState()
    LaunchedEffect(state.account.userId) { People.want(state.account.userId) }
    val own by model.ownProfile.collectAsState()
    val ownKey by model.ownAvatarKey.collectAsState()
    val name = own?.name ?: People.nameOf(state.account.userId, names)
    val status by model.ownStatus.collectAsState()
    LaunchedEffect(state.account.userId) { model.refreshStatus() }
    val sync by remember { model.morpheus.syncStates() }.collectAsState(initial = "")
    val online = sync == "running" || sync.isEmpty()
    val profileScroll = rememberScrollState()
    // Bottom-first like the lists (#611): the rows rest just above the bar, the most used lowest; a taller page starts at its end.
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.surface) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
    val page = maxHeight
    Column(Modifier.stretch(profileScroll).fillMaxSize().verticalScroll(profileScroll, reverseScrolling = true).testTag("profile-pane")) {
    Column(Modifier.fillMaxWidth().heightIn(min = page), verticalArrangement = Arrangement.Bottom) {
        // The account card (#628): a tap opens the accounts on this phone (taps by pointerInput: a clickable would merge the card's texts into one node).
        SurfaceColumn(
            Modifier.fillMaxWidth().pointerInput(Unit) { detectTapGestures(onTap = { model.openAccountSwitcher() }) }
                .semantics { onClick(t("Switch account")) { model.openAccountSwitcher(); true } }
                .testTag("account-card")
                .padding(Space.xl),
            color = MaterialTheme.colorScheme.background,
            horizontalAlignment = Alignment.CenterHorizontally,
            fill = false,
        ) {
            Avatar(own?.avatar, name, Size.avatarXl, key = ownKey)
            Text(name, Modifier.padding(top = Space.md).testTag("profile-name"), style = MaterialTheme.typography.titleLarge)
            Text(
                state.account.userId,
                Modifier.padding(top = Space.xs).testTag("account"),
                maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        // Presence and the status, then the things about the app, then the account: shared Material 3 groups like the Settings pages (#876).
        SettingsSections(Modifier.padding(bottom = Space.lg)) {
            SettingsGroup(null, "you-presence") {
                SettingsInfoRow(
                    if (online) t("Online") else t("Offline"), "profile-presence", headlineTag = "profile-status",
                    supporting = status.takeIf { it.isNotBlank() }, supportingTag = "profile-status-message",
                    leading = { Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) { Surface(Modifier.size(12.dp).clip(CircleShape), color = if (online) Identity.Green else MaterialTheme.colorScheme.onSurfaceVariant) {} } },
                )
                ListRow(t("Set status"), "status-button", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_mood) }) { model.openPage(dev.morpheus.app.PageRequest("status", "")) }
            }
            val offer by model.update.collectAsState()
            offer?.let { found ->
                val context = androidx.compose.ui.platform.LocalContext.current
                SettingsGroup(null, "you-update") {
                    ListRow(found.headline, "update-notice", supporting = found.detail, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_refresh) }) { context.openUpdate(found.link) }
                }
            }
            SettingsGroup(null, "you-app") {
                ListRow(t("Security"), "security-button", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_lock) }) { model.openSecurity() }
                ListRow(t("Settings"), "settings-button", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_settings) }) { model.openSettings() }
            }
            SettingsGroup(null, "you-account") {
                // The way to the accounts for TalkBack and a keyboard: a real row (one stop, a button), the card above taps through to the same sheet.
                ListRow(t("Switch account"), "account-switch", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_unfold_more) }) { model.openAccountSwitcher() }
                ListRow(t("Sign out"), "sign-out", danger = true, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_logout) }) { model.askSignOut() }
            }
        }
    }
    }
    }
    }
}


