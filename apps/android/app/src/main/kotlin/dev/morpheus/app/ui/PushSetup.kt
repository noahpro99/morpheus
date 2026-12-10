package dev.morpheus.app.ui

import androidx.compose.material3.Surface
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import dev.morpheus.app.openLink

// ---------------------------------------------------------------------------------------------
// Push setup onboarding (#685): on Android, background notifications need a push companion app. Nobody should need to know that word: the screen offers one lightweight
// companion app, Sunup, one tap to add it to Obtainium / ObtainX, F-Droid and direct-APK
// options, other push apps, and "I'll do this later". The warning banner shows while signed in
// with no distributor installed and is not dismissed.
// ---------------------------------------------------------------------------------------------

/** The companion app recommended first: a tiny, private push companion; no account needed. */
const val SUNUP_NAME = "Sunup"

/** Sunup's source repository. */
const val SUNUP_REPO_URL = "https://codeberg.org/Sunup/android"

/** One tap in Obtainium / ObtainX to add Sunup (it then keeps Sunup updated). */
const val SUNUP_OBTAINIUM_URI = "obtainium://add/https://codeberg.org/Sunup/android"

/** Sunup on F-Droid. */
const val SUNUP_FDROID_PACKAGE = "org.unifiedpush.distributor.sunup"
const val SUNUP_FDROID_URI = "fdroid.app:org.unifiedpush.distributor.sunup"
const val SUNUP_FDROID_URL = "https://f-droid.org/packages/org.unifiedpush.distributor.sunup/"

/** Sunup's latest release APK, downloaded directly. */
const val SUNUP_APK_URL = "https://codeberg.org/Sunup/android/releases/latest"

/** Where to go when nothing is installed that can add Sunup (no Obtainium / ObtainX). */
const val SUNUP_RELEASES_URL = "https://codeberg.org/Sunup/android/releases"

/** ntfy: another push app people may already use; offered under "Other Push Providers". */
const val NTFY_NAME = "ntfy"
const val NTFY_OBTAINIUM_URI = "obtainium://add/https://github.com/binwiederhier/ntfy-android"
const val NTFY_FDROID_URL = "https://f-droid.org/packages/io.heckel.ntfy/"

/** A push companion app the setup screen can point at. */
data class PushProvider(
    val id: String,
    val name: String,
    /** The English line under the name; passed through `t` when shown. */
    val summaryKey: String,
    /** A one-tap add link for Obtainium / ObtainX, when the app has a source repository. */
    val obtainiumUri: String? = null,
    /** An F-Droid app link, when the app is on F-Droid. */
    val fdroidUri: String? = null,
    /** The F-Droid web page, when the app is on F-Droid. */
    val fdroidUrl: String? = null,
    /** A direct APK download, when one is published. */
    val apkUrl: String? = null,
    /** The first, highlighted pick. */
    val recommended: Boolean = false,
)

/** Sunup (#685): the default recommendation. */
val SUNUP = PushProvider(
    id = "sunup",
    name = SUNUP_NAME,
    summaryKey = "Sunup is a tiny, private push app. It needs no account and uses no battery in the background.",
    obtainiumUri = SUNUP_OBTAINIUM_URI,
    fdroidUri = SUNUP_FDROID_URI,
    fdroidUrl = SUNUP_FDROID_URL,
    apkUrl = SUNUP_APK_URL,
    recommended = true,
)

/** ntfy (#685): offered under Other Push Providers for anyone who already uses it. */
val NTFY = PushProvider(
    id = "ntfy",
    name = NTFY_NAME,
    summaryKey = "ntfy is a popular push app; its free public server works without an account.",
    obtainiumUri = NTFY_OBTAINIUM_URI,
    fdroidUrl = NTFY_FDROID_URL,
)

/** The default recommendation (#685). */
val RECOMMENDED = SUNUP

/** Push apps offered, the recommended one first. */
fun pushProviders(): List<PushProvider> = listOf(RECOMMENDED, NTFY)

/**
 * The warning rule (#685): warn when signed in and no push distributor app is installed.
 * The setup banner stays visible until a distributor is configured, regardless of dismissal.
 */
fun shouldShowPushSetup(signedIn: Boolean, hasDistributor: Boolean, dismissed: Boolean = false): Boolean =
    signedIn && !hasDistributor

/**
 * Open `uri` (an `obtainium://`, `fdroid.app:` or `https:` link) with an app-store app or the phone's browser;
 * when nothing can handle it, open `fallbackUrl` on the web. Returns null on success, the message on failure.
 */
fun Context.openPushApp(uri: String, fallbackUrl: String? = null): String? {
    dev.morpheus.app.AppState.lastPushLink = uri
    val intent = Intent(Intent.ACTION_VIEW, Uri.parse(uri)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    return try {
        startActivity(intent)
        null
    } catch (_: android.content.ActivityNotFoundException) {
        // Nothing is installed that can take it (no Obtainium / ObtainX / F-Droid): open the web fallback.
        openLink(fallbackUrl ?: uri)
    } catch (_: Exception) {
        openLink(fallbackUrl ?: uri)
    }
}

/**
 * One click (#685): add the app at `repoUrl` to Obtainium / ObtainX with `obtainium://app/<repo>`;
 * when no app-store app is installed to take it, open `fallbackUrl` (default: the repo's releases page).
 */
fun Context.addToObtainium(uri: String, fallbackUrl: String): String? = openPushApp(uri, fallbackUrl)

/** The full setup screen as a bottom sheet (#685); opened from the warning banner or notification settings. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PushSetupSheet(model: AppModel, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = false)
    var showOthers by remember { mutableStateOf(false) }
    // Someone came back from installing a push app: stop warning once one is installed.
    LaunchedEffect(Unit) { model.refreshPushSetup() }
    LaunchedEffect(showOthers) { if (showOthers) sheetState.expand() }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = modifier,
    ) {
        val scroll = rememberScrollState()
        Column(
            Modifier
                .stretch(scroll)
                .fillMaxWidth()
                .verticalScroll(scroll)
                .padding(horizontal = Space.lg)
                .padding(bottom = Space.lg)
                .testTag("push-setup-sheet"),
            verticalArrangement = Arrangement.spacedBy(Space.md),
        ) {
            // Header.
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                Text(
                    t("Enable Background Notifications"),
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.testTag("push-setup-title"),
                )
                IconAction(dev.morpheus.app.R.drawable.ic_ms_close, t("Close"), "push-setup-close", onDismiss)
            }
            Text(
                t("To receive message and call alerts when Morpheus is closed, install a lightweight push companion. This keeps notifications instant without draining battery."),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.testTag("push-setup-explanation"),
            )
            // Sunup, the recommended companion app.
            SunupCard(context)
            // Other push apps.
            OutlinedButton(
                onClick = { showOthers = !showOthers },
                modifier = Modifier.fillMaxWidth().testTag("push-other-providers"),
            ) { Text(t("Other Push Providers")) }
            if (showOthers) {
                for (provider in pushProviders().filter { it.id != RECOMMENDED.id }) {
                    ProviderCard(context, provider)
                }
            }
            // Not now.
            TextButton(
                onClick = { model.dismissPushSetup(); onDismiss() },
                modifier = Modifier.fillMaxWidth().testTag("push-setup-dismiss"),
            ) { Text(t("I'll do this later")) }
        }
    }
}

/** The recommended app, highlighted, with the one-click add and its quieter ways to install. */
@Composable
private fun SunupCard(context: Context) {
    Card(
        Modifier.fillMaxWidth().testTag("push-sunup-card"),
        shape = RoundedCornerShape(Radius.lg),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHighest),
    ) {
        Column(Modifier.padding(Space.lg), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                Text(RECOMMENDED.name, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, modifier = Modifier.testTag("push-sunup-name"))
                Surface(color = MaterialTheme.colorScheme.primary, shape = RoundedCornerShape(Radius.sm)) {
                    Text(
                        t("Recommended"),
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.Bold,
                        color = MaterialTheme.colorScheme.onPrimary,
                        modifier = Modifier.padding(horizontal = Space.sm, vertical = Space.xs).testTag("push-sunup-recommended"),
                    )
                }
            }
            Text(t(RECOMMENDED.summaryKey), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            // The one button: add Sunup to Obtainium / ObtainX.
            RECOMMENDED.obtainiumUri?.let { uri ->
                Button(
                    onClick = { context.addToObtainium(uri, SUNUP_RELEASES_URL) },
                    modifier = Modifier.fillMaxWidth().testTag("push-add-sunup-obtainium"),
                ) { Text(t("Add Sunup to Obtainium / ObtainX")) }
            }
            // Quieter ways to get it.
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                RECOMMENDED.fdroidUrl?.let { url ->
                    OutlinedButton(
                        onClick = { context.openPushApp(RECOMMENDED.fdroidUri ?: url, url) },
                        modifier = Modifier.weight(1f).testTag("push-add-sunup-fdroid"),
                    ) { Text(t("Install via F-Droid")) }
                }
                RECOMMENDED.apkUrl?.let { url ->
                    OutlinedButton(
                        onClick = { context.openLink(url) },
                        modifier = Modifier.weight(1f).testTag("push-add-sunup-apk"),
                    ) { Text(t("Direct APK (Codeberg)")) }
                }
            }
            Spacer(Modifier.height(Space.xs))
        }
    }
}

/** One other push app: name, why, and the quickest way to add it. */
@Composable
private fun ProviderCard(context: Context, provider: PushProvider) {
    Card(
        Modifier.fillMaxWidth().testTag("push-provider-${provider.id}"),
        shape = RoundedCornerShape(Radius.lg),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
    ) {
        Column(Modifier.padding(Space.lg), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
            Text(provider.name, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            Text(t(provider.summaryKey), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            provider.obtainiumUri?.let { uri ->
                OutlinedButton(
                    onClick = { context.addToObtainium(uri, provider.fdroidUrl ?: provider.apkUrl ?: uri) },
                    modifier = Modifier.fillMaxWidth().testTag("push-add-${provider.id}-obtainium"),
                ) { Text(t("Add to Obtainium / ObtainX")) }
            }
            provider.fdroidUrl?.let { url ->
                OutlinedButton(
                    onClick = { context.openLink(url) },
                    modifier = Modifier.fillMaxWidth().testTag("push-add-${provider.id}-fdroid"),
                ) { Text(t("Install via F-Droid")) }
            }
        }
    }
}
