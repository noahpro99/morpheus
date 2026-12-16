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
    var diagnostics by remember { mutableStateOf("") }
    LaunchedEffect(Unit) { diagnostics = try { app.morpheus.diagnosticsText(osName, deviceName) } catch (_: Exception) { "" } }
    // The update notice, a release's page and a bug report are plain links (#883): opening the update manager here sent all three to
    // ObtainX's download page instead, so "Report a bug" never reached the report.
    fun openPage(url: String) { context.openLink(url)?.let { Toasts.say(it, "settings-error", long = true) } }
    fun open(url: String) = openPage(url)

    var showNotes by remember { mutableStateOf(false) }
    var notes by remember { mutableStateOf<uniffi.morpheus_ffi.WhatsNew?>(null) }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    // Ordered for the thumb (#902): the version, what's new and the bug report (the ways to get help, the most used) are
    // at the bottom; the community link and then the diagnostics to copy are above them.
    SettingsGroup(t("Diagnostics"), "diagnostics") {
        SettingsInfoRow(diagnostics, "help-diagnostics-row", headlineTag = "help-diagnostics", small = true, lines = 30)
        ListRow(t("Copy all"), "help-diag-copy", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_content_copy) }, onClick = { clipboard.setText(AnnotatedString(diagnostics)) })
    }
    // The Morpheus community space, opened in the app as any matrix.to link is (#795).
    SettingsGroup(null, "help-community") {
        ListRow(t("Get help"), "help-get-help", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_forum) }, trailing = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_chevron_right) }, onClick = { app.openMatrixLink(info.spaceLink) })
    }
    SettingsGroup(t("Help & Feedback"), "help") {
    SettingsInfoRow(info.versionLine, "help-version-row", headlineTag = "help-version", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_info) })
    update?.let { offer ->
        ListRow(offer.headline, "update-notice", supporting = offer.detail, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_refresh) }) { open(offer.link) }
    }
    ListRow(
        t("What's new"),
        "help-whats-new",
        supporting = t("See what changed in this version"),
        leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_star) },
    ) {
        scope.launch {
            try {
                notes = app.morpheus.patchNotes(null)
                showNotes = true
            } catch (_: Exception) {
                open(info.releasePage)
            }
        }
    }
    ListRow(t("Set up your app again"), "help-onboarding", supporting = t("Theme, layout, profile and notifications, as when you first signed in"), leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_palette) }) {
        app.openOnboarding()
    }
    ListRow(t("Report a bug"), "help-report-bug", supporting = t("Opens a report with the diagnostics below filled in"), leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_bug_report) }) {
        app.reportBug(osName, deviceName) { openPage(it) }
    }
    }
    if (showNotes && notes != null) {
        WhatsNewSheet(notes!!, onDismiss = { showNotes = false })
    }
}
