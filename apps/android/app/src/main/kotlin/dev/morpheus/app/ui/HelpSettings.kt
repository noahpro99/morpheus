package dev.morpheus.app.ui

import dev.morpheus.app.sentence
import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.AnnotatedString
import dev.morpheus.app.AppModel
import dev.morpheus.app.openLink
import dev.morpheus.app.openUpdate

/** The phone as the diagnostics name it. */
private val osName = "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})"
private val deviceName = "${Build.MANUFACTURER} ${Build.MODEL}"

/** Settings > Help & Feedback (#445): the version, what is new in it, a bug report with the diagnostics filled in, and the diagnostics to copy. */
@Composable
fun HelpPage(app: AppModel, t: (String) -> String) {
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val info = remember { uniffi.morpheus_ffi.helpInfo() }
    val update by app.update.collectAsState()
    var diagnostics by remember { mutableStateOf("") }
    LaunchedEffect(Unit) { diagnostics = try { app.morpheus.diagnosticsText(osName, deviceName) } catch (_: Exception) { "" } }
    fun open(url: String) { context.openUpdate(url)?.let { Toasts.say(it, "settings-error", long = true) } }

    SmallHeading(t("Help & Feedback"), Modifier.padding(horizontal = Space.lg))
    Text(info.versionLine, Modifier.padding(horizontal = Space.lg).testTag("help-version"), style = MaterialTheme.typography.titleMedium)
    update?.let { offer ->
        ListRow(offer.headline, "update-notice", supporting = offer.detail, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_refresh) }) { open(offer.link) }
    }
    // The patch notes of this version, inline: loading, loaded or failed, with the link to the release (#585).
    SmallHeading(t("Patch notes"), Modifier.padding(horizontal = Space.lg))
    var notes by remember { mutableStateOf<Notes>(Notes.Loading) }
    var attempt by remember { androidx.compose.runtime.mutableIntStateOf(0) }
    // Asked again by Retry: GitHub turns an anonymous caller away after 60 requests an hour, and the page says so rather than waiting.
    LaunchedEffect(attempt) {
        notes = Notes.Loading
        notes = try { Notes.Ready(app.morpheus.patchNotes(null)) } catch (e: Exception) { Notes.Failed(e.sentence()) }
    }
    Column(Modifier.padding(horizontal = Space.lg).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
        when (val shown = notes) {
            Notes.Loading -> Text(t("Loading the patch notes…"), Modifier.testTag("help-notes-loading"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            is Notes.Failed -> {
                Text(t("Couldn't load the patch notes."), Modifier.testTag("help-notes-failed"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                Text(shown.reason, Modifier.testTag("help-notes-error"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                OutlinedButton({ attempt++ }, Modifier.testTag("help-notes-retry")) { Text(t("Try again")) }
            }
            is Notes.Ready -> Text(shown.notes.text, Modifier.testTag("help-notes"), style = MaterialTheme.typography.bodyMedium)
        }
        OutlinedButton({ open((notes as? Notes.Ready)?.notes?.link ?: info.releasePage) }, Modifier.testTag("help-whats-new")) { Text(t("View release on GitHub")) }
    }
    ListRow(t("Report a bug"), "help-report-bug", supporting = t("Opens a report with the diagnostics below filled in"), leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_bug_report) }) {
        app.reportBug(osName, deviceName) { open(it) }
    }
    SmallHeading(t("Diagnostics"), Modifier.padding(horizontal = Space.lg))
    Column(Modifier.padding(horizontal = Space.lg).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
        Text(diagnostics, Modifier.testTag("help-diagnostics"), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        OutlinedButton({ clipboard.setText(AnnotatedString(diagnostics)) }, Modifier.testTag("help-diag-copy")) { Text(t("Copy all")) }
    }
}

/** The patch notes on the Help page: being fetched, here, or not to be had. */
private sealed interface Notes {
    data object Loading : Notes
    data class Failed(val reason: String) : Notes
    data class Ready(val notes: uniffi.morpheus_ffi.WhatsNew) : Notes
}
