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
import kotlinx.coroutines.launch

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
    val def = rememberScreen("settings:Help", *(if (update != null) arrayOf("update") else emptyArray()))
    var diagnostics by remember { mutableStateOf("") }
    LaunchedEffect(Unit) { diagnostics = try { app.morpheus.diagnosticsText(osName, deviceName) } catch (_: Exception) { "" } }
    // The update notice, a release's page and a bug report are plain links (#883): opening the update manager here sent all three to
    // ObtainX's download page instead, so "Report a bug" never reached the report.
    fun openPage(url: String) { context.openLink(url)?.let { Toasts.say(it, "settings-error", long = true) } }
    fun open(url: String) = openPage(url)

    var showNotes by remember { mutableStateOf(false) }
    var notes by remember { mutableStateOf<uniffi.morpheus_ffi.WhatsNew?>(null) }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    // Ordered for the thumb (#902) by the core: the version, what's new and the bug report (the ways to get help, the most used) are
    // at the bottom; the community link and then the diagnostics to copy are above them.
    for (section in def.topDown()) when (section.id) {
        "diagnostics" -> CoreGroup(section) {
            SettingsInfoRow(diagnostics, "help-diagnostics-row", headlineTag = "help-diagnostics", small = true, lines = 30)
            CoreRow(section.row("help-diag-copy")) { clipboard.setText(AnnotatedString(diagnostics)) }
        }
        // The Morpheus community space, opened in the app as any matrix.to link is (#795).
        "help-community" -> CoreGroup(section) {
            CoreRow(section.row("help-get-help")) { app.openMatrixLink(info.spaceLink) }
        }
        "help" -> CoreGroup(section) {
            for (row in section.topDown()) when (row.id) {
                "help-version-row" -> SettingsInfoRow(info.versionLine, row.id, headlineTag = "help-version", leading = leadingOf(row))
                "update-notice" -> update?.let { offer -> CoreRow(row, label = offer.headline, supporting = offer.detail) { open(offer.link) } }
                "help-whats-new" -> CoreRow(row) {
                    scope.launch {
                        try {
                            notes = app.morpheus.patchNotes(null)
                            showNotes = true
                        } catch (_: Exception) {
                            open(info.releasePage)
                        }
                    }
                }
                "help-onboarding" -> CoreRow(row) { app.openOnboarding() }
                "help-report-bug" -> CoreRow(row) { app.reportBug(osName, deviceName) { openPage(it) } }
            }
        }
    }
    if (showNotes && notes != null) {
        WhatsNewSheet(notes!!, onDismiss = { showNotes = false })
    }
}
