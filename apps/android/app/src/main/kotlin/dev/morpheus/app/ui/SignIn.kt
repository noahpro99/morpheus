@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)

package dev.morpheus.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.background
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Surface
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import kotlinx.coroutines.launch
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import dev.morpheus.app.BuildConfig

/** Homeserver, username, password. The page scrolls when the keyboard leaves too little room. */
@Composable
fun SignInScreen(model: AppModel) {
    val signingIn by model.signingIn.collectAsState()
    val error by model.error.collectAsState()
    var homeserver by rememberSaveable { mutableStateOf(BuildConfig.DEFAULT_HOMESERVER) }
    var username by rememberSaveable { mutableStateOf("") }
    var password by rememberSaveable { mutableStateOf("") }
    val submit = { model.signIn(homeserver, username, password) }
    // The "Use username and password" row is open (#768); it matters only when the server also offers single sign-on.
    var passwordOpen by rememberSaveable { mutableStateOf(false) }
    // A single sign-on the server turned out not to support: say so (it is the error) and open the fields.
    androidx.compose.runtime.LaunchedEffect(error) {
        if (error?.let { uniffi.morpheus_ffi.signInIsSsoUnsupported(it) } == true) passwordOpen = true
    }
    // What the homeserver offers, asked once the address has stopped changing: single sign-on gets its button.
    var flows by remember { mutableStateOf<uniffi.morpheus_ffi.SignInFlows?>(null) }
    androidx.compose.runtime.LaunchedEffect(homeserver) {
        // Unknown until the server answers: the screen shows the single sign-on layout meanwhile, never the password fields (#812).
        flows = null
        if (homeserver.isBlank()) return@LaunchedEffect
        kotlinx.coroutines.delay(600)
        flows = try { model.morpheus.loginFlows(homeserver.trim()) } catch (_: Exception) { uniffi.morpheus_ffi.SignInFlows(password = true, sso = false) }
    }

    // The QR code for signing in from a device that is signed in (#818): restarted when the server changes, stopped when the screen goes.
    androidx.compose.runtime.LaunchedEffect(homeserver) {
        model.startQrSignIn("")
        if (homeserver.isBlank()) return@LaunchedEffect
        kotlinx.coroutines.delay(600)
        model.startQrSignIn(homeserver)
    }
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { model.stopQrSignIn() } }

    // The provider's own picture on the single sign-on button, and each server pill's favicon, when they have one (#818); the glyphs until then.
    var ssoPicture by remember { mutableStateOf<androidx.compose.ui.graphics.ImageBitmap?>(null) }
    androidx.compose.runtime.LaunchedEffect(homeserver, flows?.sso) {
        ssoPicture = null
        if (flows?.sso == true) ssoPicture = pictureOf { model.morpheus.signInProviderIcon(homeserver.trim()) }
    }
    val favicons = remember { androidx.compose.runtime.mutableStateMapOf<String, androidx.compose.ui.graphics.ImageBitmap>() }
    androidx.compose.runtime.LaunchedEffect(Unit) {
        for (server in uniffi.morpheus_ffi.signInServers()) launch { pictureOf { model.morpheus.serverFavicon(server) }?.let { favicons[server] = it } }
    }

    val formScroll = rememberScrollState()
    Column(
        Modifier
            .stretch(formScroll)
            .fillMaxWidth()
            .verticalScroll(formScroll)
            .systemBarsPadding()
            .imePadding()
            .padding(24.dp)
            .testTag("sign-in"),
        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        // The Morpheus mark, the app's own logo (#768).
        GlyphIcon(dev.morpheus.app.R.drawable.ic_morpheus_logo, Modifier.testTag("sign-in-logo"), size = 72.dp, tint = MaterialTheme.colorScheme.primary)
        Text(t("Morpheus"), style = MaterialTheme.typography.headlineMedium)
        Text(t("Sign in with your Matrix account"), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(bottom = Space.md))
        val field = Modifier.fillMaxWidth().widthIn(max = 480.dp)
        OutlinedTextField(
            homeserver, { homeserver = it },
            field.testTag("homeserver"),
            label = { Text(t("Homeserver")) },
            singleLine = true,
            leadingIcon = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_language, Modifier.testTag("homeserver-icon"), size = 20.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant) },
            shape = RoundedCornerShape(Radius.md),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next),
        )
        // Common servers (#768): the one that is typed is selected; tapping one fills the input.
        val picked = uniffi.morpheus_ffi.signInSelectedServer(homeserver)?.toInt()
        androidx.compose.foundation.layout.FlowRow(field.testTag("server-pills"), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            uniffi.morpheus_ffi.signInServers().forEachIndexed { index, server ->
                androidx.compose.material3.FilterChip(
                    picked == index,
                    { homeserver = uniffi.morpheus_ffi.signInPillClicked(homeserver, server); passwordOpen = false },
                    { Text(server, style = MaterialTheme.typography.labelMedium) },
                    Modifier.testTag("server-pill-$server").semantics { stateDescription = if (picked == index) "selected" else "not selected" },
                    leadingIcon = { ProviderPicture(favicons[server], dev.morpheus.app.R.drawable.ic_ms_language, "server-pill-icon-$server", 16.dp) },
                )
            }
        }
        val shown = uniffi.morpheus_ffi.signInLayout(homeserver, flows, passwordOpen)
        // Single sign-on is the one primary button when the server offers it; the password row and fields follow it.
        if (shown.ssoButton) {
            Button(
                { model.signInSso(homeserver) },
                field.height(52.dp).testTag("sign-in-sso"),
                shape = RoundedCornerShape(Radius.md),
                enabled = !signingIn && !shown.ssoLoading,
            ) {
                ProviderPicture(ssoPicture, dev.morpheus.app.R.drawable.ic_ms_key, "sign-in-sso-icon", 20.dp)
                androidx.compose.foundation.layout.Spacer(Modifier.size(8.dp))
                Text(t(if (shown.ssoLoading) "Checking sign-in options…" else "Single sign-on"))
            }
        }
        if (shown.passwordToggle) {
            androidx.compose.material3.TextButton(
                { passwordOpen = !passwordOpen },
                field.testTag("password-toggle").semantics { stateDescription = if (passwordOpen) "expanded" else "collapsed" },
                colors = androidx.compose.material3.ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.onSurfaceVariant),
            ) {
                GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_person, Modifier.testTag("password-toggle-icon"), size = 20.dp)
                androidx.compose.foundation.layout.Spacer(Modifier.size(8.dp))
                Text(t("Use username and password"))
                GlyphIcon(if (passwordOpen) dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_up else dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_down, size = 20.dp)
            }
        }
        if (shown.passwordFields) OutlinedTextField(
            username, { username = it },
            field.testTag("username"),
            label = { Text(t("Username")) },
            leadingIcon = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_person, Modifier.testTag("username-icon"), size = 20.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant) },
            singleLine = true,
            shape = RoundedCornerShape(Radius.md),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
        )
        if (shown.passwordFields) OutlinedTextField(
            password, { password = it },
            field.testTag("password"),
            label = { Text(t("Password")) },
            leadingIcon = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_lock, Modifier.testTag("password-icon"), size = 20.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant) },
            singleLine = true,
            shape = RoundedCornerShape(Radius.md),
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { submit() }),
        )
        QrSignInSection(model, field)
        error?.let {
            Text(t(it), color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("sign-in-error"), style = MaterialTheme.typography.bodyLarge)
        }
        if (shown.passwordFields) {
            val ready = !signingIn && username.isNotBlank() && password.isNotEmpty()
            val label = if (signingIn) "Signing in…" else "Sign in"
            // Primary only when single sign-on is not offered: it is the one primary button where it is.
            if (shown.ssoButton) androidx.compose.material3.OutlinedButton(submit, field.height(52.dp).testTag("sign-in-button"), shape = RoundedCornerShape(Radius.md), enabled = ready) { Text(t(label)) }
            else Button(submit, field.height(52.dp).testTag("sign-in-button"), shape = RoundedCornerShape(Radius.md), enabled = ready) { Text(label) }
            // Registration on this server (#768); a server with it off says so (the error) when this is tapped.
            androidx.compose.material3.OutlinedButton(
                { model.createAccount(homeserver, username, password) },
                field.height(52.dp).testTag("create-account"),
                shape = RoundedCornerShape(Radius.md),
                enabled = ready,
            ) {
                GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_person_add, Modifier.testTag("create-account-icon"), size = 20.dp)
                androidx.compose.foundation.layout.Spacer(Modifier.size(8.dp))
                Text(t("Create account"))
            }
        }
    }
}

/**
 * Sign in with a QR code (#818, #745): the code another signed-in device scans, a place for the check code it then shows, and where the
 * server cannot do it a note instead. The card is one size whatever it holds, so nothing moves when the server answers.
 */
@Composable
private fun QrSignInSection(model: AppModel, modifier: Modifier = Modifier) {
    val state by model.qrState.collectAsState()
    var checkCode by rememberSaveable { mutableStateOf("") }
    Column(modifier.testTag("qr-sign-in"), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Surface(Modifier.size(220.dp).testTag("qr-card"), color = MaterialTheme.colorScheme.surfaceContainerHigh, shape = RoundedCornerShape(Radius.md)) {
        Box(Modifier.fillMaxSize().padding(Space.md), contentAlignment = Alignment.Center) {
            when (val s = state) {
                null -> Surface(Modifier.fillMaxSize().testTag("qr-loading"), color = MaterialTheme.colorScheme.surfaceContainerHighest) {}
                is uniffi.morpheus_ffi.QrSignInState.Ready -> {
                    val size = s.width.toInt()
                    androidx.compose.foundation.Canvas(Modifier.fillMaxSize().background(Identity.MediaLight).testTag("qr-code")) {
                        val cell = this.size.width / size
                        for (i in s.dark.indices) {
                            if (s.dark[i]) drawRect(Identity.MediaBackdrop, androidx.compose.ui.geometry.Offset((i % size) * cell, (i / size) * cell), androidx.compose.ui.geometry.Size(cell + 0.5f, cell + 0.5f))
                        }
                    }
                }
                is uniffi.morpheus_ffi.QrSignInState.Unavailable -> Row(Modifier.testTag("qr-unavailable"), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_qr_code, size = 20.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text(t("QR sign-in is not available on this server"), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                is uniffi.morpheus_ffi.QrSignInState.CheckCodeNeeded -> Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(t("Type the code the other device shows"), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("qr-check-code-prompt"))
                    OutlinedTextField(
                        checkCode, { checkCode = it.filter(Char::isDigit).take(2); if (checkCode.length == 2) model.submitQrCheckCode(checkCode) },
                        Modifier.widthIn(max = 120.dp).testTag("qr-check-code-entry"),
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword, imeAction = ImeAction.Done),
                    )
                }
                is uniffi.morpheus_ffi.QrSignInState.Connecting -> Text(
                    if (s.checkCode.isEmpty()) t("Signing in…") else t("Confirm code on your other device: %{code}", "code" to s.checkCode),
                    style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("qr-connecting"),
                )
                is uniffi.morpheus_ffi.QrSignInState.Done -> Text(t("Signing in…"), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("qr-connecting"))
            }
            }
        }
        if (state !is uniffi.morpheus_ffi.QrSignInState.Unavailable) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.testTag("qr-caption")) {
            GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_qr_code, size = 20.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(t("Scan with a device that is signed in"), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** A picture a server or a sign-in provider gave (#818), or the glyph when there is none (or it is not an image). */
@Composable
private fun ProviderPicture(picture: androidx.compose.ui.graphics.ImageBitmap?, glyph: Int, tag: String, size: androidx.compose.ui.unit.Dp) {
    if (picture == null) {
        GlyphIcon(glyph, Modifier.testTag(tag), size = size)
    } else {
        androidx.compose.foundation.Image(
            picture, null,
            Modifier.size(size).clip(RoundedCornerShape(Radius.xs)).testTag(tag).semantics { iconName = "picture" },
        )
    }
}

/** The picture in the bytes `fetch` gives, or null: nothing, an error, or something that is not an image. */
private suspend fun pictureOf(fetch: suspend () -> ByteArray?): androidx.compose.ui.graphics.ImageBitmap? = try {
    fetch()?.let { android.graphics.BitmapFactory.decodeByteArray(it, 0, it.size) }?.asImageBitmap()
} catch (e: kotlinx.coroutines.CancellationException) {
    throw e
} catch (_: Exception) {
    null
}
