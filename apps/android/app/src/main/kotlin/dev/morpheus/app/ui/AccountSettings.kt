package dev.morpheus.app.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import dev.morpheus.app.AppModel
import dev.morpheus.app.AppState
import dev.morpheus.app.openLink
import dev.morpheus.app.sentence
import kotlinx.coroutines.launch

/** Settings > My Account: who is signed in, the display name and picture to change, and the link to the account's own page when the homeserver has one (#451, #453). */
@Composable
fun AccountPage(app: AppModel, t: (String) -> String, say: (String, String) -> Unit) {
    val account = app.morpheus.account()
    val context = LocalContext.current
    var manage by remember { mutableStateOf<String?>(null) }
    var showQrScanner by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        manage = AppState.manageUrl ?: try { app.morpheus.ownManageUrl() } catch (_: Exception) { null }
    }

    val def = rememberScreen("settings:Account", *(if (manage != null) arrayOf("manage-url") else emptyArray()))
    // The first-run setup (#934) shows the profile group for its profile step.
    for (section in def.topDown()) when (section.id) {
        "profile" -> ProfileSettings(app, t, say)
        "account" -> CoreGroup(section) {
            for (row in section.topDown()) when (row.id) {
                "settings-account-row" -> SettingsInfoRow(
                    account?.userId.orEmpty(), row.id, headlineTag = "settings-account",
                    supporting = account?.deviceId?.takeIf { it.isNotBlank() }?.let { t("This device: %{id}").replace("%{id}", it) }, supportingTag = "settings-device",
                    leading = leadingOf(row),
                )
                "scan-desktop-qr" -> CoreRow(row) { showQrScanner = true }
                "manage-account" -> manage?.let { url -> CoreRow(row) { context.openLink(url)?.let { say(it, "settings-error") } } }
            }
        }
    }

    if (showQrScanner) {
        QrLoginSheet(app) { showQrScanner = false }
    }
}

/**
 * "Edit profile" (#808): the picture and the display name, the same group Settings > My Account shows and the
 * first-run setup (#934) reuses for its profile step. No second implementation.
 */
@Composable
fun ProfileSettings(app: AppModel, t: (String) -> String, say: (String, String) -> Unit, onboarding: Boolean = false) {
    val own by app.ownProfile.collectAsState()
    val ownKey by app.ownAvatarKey.collectAsState()
    val account = app.morpheus.account()
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var editingName by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { app.refreshOwnProfile() }

    fun run(done: String, call: suspend () -> Unit) {
        if (busy) return
        busy = true
        scope.launch {
            try { call(); app.refreshOwnProfile(); say(done, "settings-note") } catch (e: Exception) { say(e.sentence(), "settings-error") }
            busy = false
        }
    }
    val picker = rememberPicturePicker { square -> run(t("Picture updated.")) { app.morpheus.setOwnPicture("picture.png", square) } }

    // (The picker draws nothing until it is used; first, so it leaves no gap after the last group.)
    Column(Modifier.padding(horizontal = Space.lg)) { picker.Show() }

    val section = rememberScreen("settings:Account", *(if (own?.avatar != null || ownKey != null) arrayOf("has-picture") else emptyArray())).part("profile")
    CoreGroup(section, title = !onboarding) {
        for (row in section.topDown()) when (row.id) {
            "own-picture" -> CoreRow(row) { picker.pick() }
            "own-picture-remove" -> CoreRow(row, enabled = !busy) { run(t("Picture removed.")) { app.morpheus.removeOwnPicture() } }
            "own-name-row" -> CoreRow(row, supporting = own?.name.orEmpty().ifBlank { account?.userId.orEmpty() }) { name = own?.name.orEmpty(); editingName = true }
            "own-status-row" -> CoreRow(row) { app.openPage(dev.morpheus.app.PageRequest("status", "")) }
        }
    }
    if (editingName) {
        ConfirmDialog(
            t("Display name"), confirm = t("Save"), confirmTag = "own-name-save", confirmEnabled = !busy,
            onConfirm = { editingName = false; run(t("Saved.")) { app.morpheus.setOwnName(name) } },
            onDismiss = { editingName = false },
            content = { SettingsTextField(name, { name = it }, t("Display name"), "own-name", Modifier.padding(top = Space.md), gutter = false) },
        )
    }
}
