package dev.morpheus.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import dev.morpheus.app.AppModel
import dev.morpheus.app.AppState
import dev.morpheus.app.openLink
import dev.morpheus.app.sentence
import kotlinx.coroutines.launch

/** Settings > My Account: who is signed in, the display name and picture to change, and the link to the account's own page when the homeserver has one (#451, #453). */
@Composable
fun AccountPage(app: AppModel, t: (String) -> String, say: (String, String) -> Unit) {
    val own by app.ownProfile.collectAsState()
    val ownKey by app.ownAvatarKey.collectAsState()
    val account = app.morpheus.account()
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var name by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var manage by remember { mutableStateOf<String?>(null) }
    var showQrScanner by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        app.refreshOwnProfile()
        manage = AppState.manageUrl ?: try { app.morpheus.ownManageUrl() } catch (_: Exception) { null }
    }
    // The name is edited in a dialog (#878), not in a box on the page: the field starts with the name the account has.
    var editingName by remember { mutableStateOf(false) }

    fun run(done: String, call: suspend () -> Unit) {
        if (busy) return
        busy = true
        scope.launch {
            try { call(); app.refreshOwnProfile(); say(done, "settings-note") } catch (e: Exception) { say(e.sentence(), "settings-error") }
            busy = false
        }
    }
    val picker = rememberPicturePicker { square -> run(t("Picture updated.")) { app.morpheus.setOwnPicture("picture.png", square) } }

    SettingsGroup(t("Account"), "account") {
        SettingsInfoRow(
            account?.userId.orEmpty(), "settings-account-row", headlineTag = "settings-account",
            supporting = account?.deviceId?.takeIf { it.isNotBlank() }?.let { t("This device: %{id}").replace("%{id}", it) }, supportingTag = "settings-device",
            leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_person) },
        )
        ListRow(t("Scan Desktop QR Code"), "scan-desktop-qr", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_login) }, onClick = { showQrScanner = true })
    }

    SettingsGroup(t("Edit profile"), "profile") {
        ListRow(t("Choose a picture…"), "own-picture", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_image) }, onClick = { picker.pick() })
        ListRow(t("Display name"), "own-name-row", supporting = own?.name.orEmpty().ifBlank { account?.userId.orEmpty() }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { name = own?.name.orEmpty(); editingName = true })
        ListRow(t("Set status"), "own-status-row", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_mood) }, onClick = { app.openPage(dev.morpheus.app.PageRequest("status", "")) })
        if (own?.avatar != null || ownKey != null) ListRow(t("Remove picture"), "own-picture-remove", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_delete) }, enabled = !busy, onClick = { run(t("Picture removed.")) { app.morpheus.removeOwnPicture() } })
    }
    Column(Modifier.padding(horizontal = Space.lg)) { picker.Show() }
    if (editingName) {
        ConfirmDialog(
            t("Display name"), confirm = t("Save"), confirmTag = "own-name-save", confirmEnabled = !busy,
            onConfirm = { editingName = false; run(t("Saved.")) { app.morpheus.setOwnName(name) } },
            onDismiss = { editingName = false },
            content = { SettingsTextField(name, { name = it }, t("Display name"), "own-name", Modifier.padding(top = Space.md), gutter = false) },
        )
    }

    SettingsGroup(null, "session") {
        manage?.let { url ->
            ListRow(t("Manage account"), "manage-account", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_manage_accounts) }, onClick = { context.openLink(url)?.let { say(it, "settings-error") } })
        }
        ListRow(t("Switch account"), "settings-switch-account", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_group) }, onClick = { app.openAccountSwitcher() })
        ListRow(t("Sign out"), "settings-sign-out", danger = true, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_logout) }, onClick = { app.askSignOut() })
    }
    if (showQrScanner) {
        QrLoginSheet(app) { showQrScanner = false }
    }
}
