package dev.morpheus.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import dev.morpheus.app.AppState
import dev.morpheus.app.Biometrics
import dev.morpheus.app.openLink
import dev.morpheus.app.sentence
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.DeviceItem
import uniffi.morpheus_ffi.RecoveryKind
import uniffi.morpheus_ffi.SecurityActionKind
import uniffi.morpheus_ffi.SecurityStatus
import uniffi.morpheus_ffi.securityActions
import uniffi.morpheus_ffi.securityCopy

private enum class Asking { NONE, CHANGE, RESET }

/**
 * Settings > Security & Privacy (the desktop's page, #444): this device's encryption and the recovery key (set up, a verified
 * device's new key, and the identity reset), the ways out for an unverified device, the account's devices, and how long an
 * unlocked chat stays open. Verifying and unlocking with a key also live on the Encryption screen.
 */
@Composable
fun SecurityPage(app: AppModel, t: (String) -> String) {
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf<SecurityStatus?>(null) }
    var devices by remember { mutableStateOf<List<DeviceItem>?>(null) }
    var devicesExpanded by remember { mutableStateOf(false) }
    var newKey by remember { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf(Asking.NONE) }
    var password by remember { mutableStateOf("") }
    var enteredKey by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var reload by remember { mutableIntStateOf(0) }
    var choices by remember { mutableStateOf(app.morpheus.lockTimeoutChoices()) }
    var menuExpanded by remember { mutableStateOf(false) }
    var customOpen by remember { mutableStateOf(false) }
    var keyOpen by remember { mutableStateOf(false) }
    var number by remember { mutableStateOf("") }
    var unit by remember { mutableStateOf("minutes") }
    var showQrScanner by remember { mutableStateOf(false) }
    fun problem(e: Exception) = Toasts.say(e.sentence(), "settings-error", long = true)

    // The state of this device and its backup changes by itself (verification and the first key backup finish after sign-in): look again now and then.
    LaunchedEffect(Unit) {
        while (true) {
            kotlinx.coroutines.delay(4000)
            try { status = app.morpheus.securityStatus() } catch (_: Exception) {}
        }
    }
    LaunchedEffect(reload) {
        try { status = app.morpheus.securityStatus() } catch (_: Exception) {}
        try { devices = app.morpheus.ownDeviceList() } catch (_: Exception) { devices = emptyList() }
    }
    fun makeKey(call: suspend () -> String) {
        if (busy) return
        busy = true
        scope.launch {
            try { newKey = call(); asking = Asking.NONE; password = ""; reload++ } catch (e: Exception) { problem(e) }
            busy = false
        }
    }
    // "Enter recovery key" on this page: the same unlock the Encryption screen does (#837). Its dialog closes
    // only when the key worked, so a wrong one leaves the field to fix (#881).
    fun unlockHere() {
        if (busy || enteredKey.isBlank()) return
        busy = true
        scope.launch {
            try {
                app.morpheus.recover(enteredKey.trim())
                enteredKey = ""
                keyOpen = false
                reload++
            } catch (e: Exception) { problem(e) }
            busy = false
        }
    }
    // The custom auto-lock time is typed in its dialog (#881): it closes only when the time is taken, so a range
    // complaint leaves the number to fix.
    fun applyCustom() {
        try {
            app.morpheus.setLockTimeoutCustom(number, unit)
            choices = app.morpheus.lockTimeoutChoices()
            customOpen = false
        } catch (e: Exception) { problem(e) }
    }

    if (asking != Asking.NONE) {
        if (asking == Asking.CHANGE) {
            ConfirmDialog(
                title = t("New recovery key"),
                text = t("Your old key stops working: devices you sign in to later need the new key to read your encrypted history. Make a new key?"),
                confirm = t("Create new key"), confirmTag = "confirm-new-key",
                onConfirm = { makeKey { app.morpheus.changeRecoveryKey() } },
                onDismiss = { asking = Asking.NONE },
                confirmEnabled = !busy,
            )
        } else {
            // "Identity reset" (#837 round 3): the consequences in plain words, then the account
            // password (or, on a single-sign-on server, approval in the browser).
            val copy = securityCopy()
            val context = androidx.compose.ui.platform.LocalContext.current
            ConfirmDialog(
                title = t("Identity reset"),
                text = t(copy.identityResetWarning),
                textTag = "confirm-identity-reset",
                confirm = t(copy.identityResetButton), confirmTag = "reset-my-identity",
                onConfirm = {
                    val opener = object : uniffi.morpheus_ffi.UrlLauncher {
                        override fun openUrl(url: String): Boolean = context.openLink(url) == null
                    }
                    makeKey { app.morpheus.resetIdentity(password, opener) }
                },
                onDismiss = { asking = Asking.NONE; password = "" },
                danger = true,
                confirmEnabled = !busy,
                content = {
                    SettingsTextField(password, { password = it }, t("Password"), "reset-password", gutter = false, secret = true)
                },
            )
        }
    }

    SettingsGroup(null, "scan") {
        ListRow(t("Scan Desktop QR Code"), "scan-desktop-qr-security", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_login) }, onClick = { showQrScanner = true })
    }

    val selectedChoice = choices.firstOrNull { it.selected }
    val currentLabel = selectedChoice?.label ?: t("Immediately")
    val settingsContext = androidx.compose.ui.platform.LocalContext.current
    val foreground by AppState.foregroundFlow.collectAsState()
    val canLock = remember(foreground) { Biometrics.available(settingsContext) }
    SettingsGroup(t("Locked chats"), "locked") {
        Box(Modifier.testTag("lock-timeouts")) {
            ListRow(
                t("Lock after"), "lock-timeout-selector",
                supporting = currentLabel,
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_lock) },
                trailing = { GlyphIcon(if (menuExpanded) dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_up else dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_down) },
                onClick = { menuExpanded = !menuExpanded },
            )
        DropdownMenu(
            expanded = menuExpanded,
            onDismissRequest = { menuExpanded = false },
            modifier = Modifier.testTag("lock-timeout-menu"),
        ) {
            for (choice in choices) {
                DropdownMenuItem(
                    text = { Text(choice.label) },
                    onClick = {
                        menuExpanded = false
                        if (choice.key == "custom") {
                            customOpen = true
                        } else {
                            try {
                                app.morpheus.setLockTimeout(choice.key)
                                choices = app.morpheus.lockTimeoutChoices()
                            } catch (e: Exception) {
                                problem(e)
                            }
                        }
                    },
                    modifier = Modifier.testTag("lock-timeout-${choice.key}"),
                    trailingIcon = if (choice.selected) {
                        { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check_fill, size = 20.dp) }
                    } else null,
                )
            }
        }
    }
    }
    if (canLock) {
        SettingsNote(t("A chat locked with your fingerprint or screen lock (its menu, Lock with fingerprint) opens again with your fingerprint or screen lock only. Unlocked, it locks itself when you have not been looking at it for:"))
    } else {
        SettingsNote(t("To lock a chat, set a screen lock (PIN, pattern, password or biometrics) on this phone first."), tag = "lock-needs-screen-lock")
    }
    val list = devices
    val currentDevice = list?.firstOrNull { it.isCurrent }
    val otherDevices = list?.filter { !it.isCurrent }.orEmpty()
    val collapsedDevices = listOfNotNull(currentDevice) + otherDevices.take(2)
    val hasMore = list != null && list.size > collapsedDevices.size
    val shown = if (list == null) emptyList() else if (devicesExpanded) listOfNotNull(currentDevice) + otherDevices else collapsedDevices
    SettingsGroup(t("Devices signed into Matrix"), "devices") {
        Column(Modifier.testTag("device-list")) {
            if (list == null) {
                SkeletonRows(count = 2, avatars = false)
            } else {
                for (device in shown) {
                    ListRow(
                        device.name.ifBlank { device.id }, "device-row-${device.id}",
                        supporting = device.id + " · " + if (device.verified) t("verified") else t("unverified"),
                        leading = { GlyphIcon(deviceIcon(device.name)) },
                        trailing = if (device.isCurrent) { { Text(t("this device"), Modifier.testTag("device-this"), style = MaterialTheme.typography.labelMedium) } } else null,
                    )
                }
            }
        }
    }
    if (hasMore) {
        SettingsButton(
            if (devicesExpanded) t("Show fewer") else t("Show all devices"), if (devicesExpanded) "devices-collapse" else "devices-expand",
            { devicesExpanded = !devicesExpanded }, kind = SettingsButtonKind.Text,
            icon = if (devicesExpanded) dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_up else dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_down,
        )
    }
    // Ordered for the thumb (#902): this device's encryption and the ways to fix it are what the page is for, so they
    // are the lowest, at the bottom; the devices, the locked chats and Scan Desktop QR Code are above them.
    val current = status
    SettingsGroup(t("Encryption"), "encryption") {
        if (current == null) {
            ListRow(t("Loading…"), "settings-security-loading", quiet = true)
        } else {
            SettingsInfoRow(
                if (current.deviceVerified) t("This device is verified") else t("This device is not verified"), "settings-security-row", headlineTag = "settings-security-state",
                supporting = when (current.recovery) {
                    RecoveryKind.ENABLED -> t("Key backup connected")
                    RecoveryKind.NEEDS_KEY -> t("Key backup found; enter your recovery key to read older messages")
                    RecoveryKind.DISABLED -> t("No key backup on this account")
                    RecoveryKind.UNKNOWN -> t("Checking key backup…")
                },
                supportingTag = "settings-security-backup",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_shield) },
            )
        }
    }
    if (current != null) {
        val key = newKey
        val actions = securityActions(current.deviceVerified, current.recovery)
        if (key != null) {
            SettingsGroup(t("Your recovery key"), "new-key") {
                SettingsInfoRow(key, "new-recovery-key-row", headlineTag = "new-recovery-key", monospace = true, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_key) })
            }
            SettingsNote(t("Save it somewhere safe, like a password manager. With it, any new device can read your encrypted history; without it, history is lost if you lose all your signed-in devices."))
            SettingsButton(t("I have saved it"), "key-saved", { newKey = null }, kind = SettingsButtonKind.Filled)
        } else {
            val copy = securityCopy()
            if (actions.any { it.kind == SecurityActionKind.VERIFY }) {
                SettingsNote(t(copy.unverifiedExplanation), tag = "settings-security-explanation")
            }
            // The ways out, in the order the one shared list keeps (#837 round 3): an unverified
            // device can never make a key that works, so it gets no "New recovery key".
            for (item in actions) {
                when (item.kind) {
                    SecurityActionKind.VERIFY -> SettingsGroup(null, "action-verify") {
                        ListRow(t(item.label), "verify-device", supporting = t(item.note), supportingLines = 4, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_verified_user) }, enabled = !busy, onClick = { app.openSecurity() })
                    }
                    SecurityActionKind.ENTER_KEY -> {
                        // #881: the key is typed in a dialog the row opens, not in a box on the page.
                        SettingsGroup(null, "action-enter-key") {
                            ListRow(t(item.label), "recovery-key-row", supporting = t(item.note), supportingLines = 4, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_key) }, enabled = !busy, onClick = { enteredKey = ""; keyOpen = true })
                        }
                        if (keyOpen) {
                            ConfirmDialog(
                                title = t(item.label),
                                confirm = t("Unlock"), confirmTag = "recover",
                                confirmEnabled = !busy && enteredKey.isNotBlank(),
                                onConfirm = { unlockHere() },
                                onDismiss = { keyOpen = false; enteredKey = "" },
                                content = { SettingsTextField(enteredKey, { enteredKey = it }, t("Recovery key"), "recovery-key", Modifier.padding(top = Space.md), gutter = false) },
                            )
                        }
                    }
                    SecurityActionKind.NEW_KEY -> SettingsGroup(null, "action-new-key") {
                        ListRow(t(item.label), "new-recovery-key-action", supporting = t(item.note), supportingLines = 4, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_key) }, enabled = !busy, onClick = { asking = Asking.CHANGE })
                    }
                    SecurityActionKind.IDENTITY_RESET -> SettingsGroup(null, "action-reset") {
                        ListRow(t(item.label), "identity-reset", supporting = t(item.note), supportingLines = 4, danger = true, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_refresh) }, enabled = !busy, onClick = { asking = Asking.RESET })
                    }
                    SecurityActionKind.SET_UP -> SettingsGroup(null, "action-set-up") {
                        ListRow(t(item.label), "set-up-recovery", supporting = t(item.note), supportingLines = 4, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_lock) }, enabled = !busy, onClick = { makeKey { app.morpheus.enableRecovery() } })
                    }
                }
            }
        }
    }
    if (customOpen) {
        // #881: the custom time is a dialog (the menu's row opens it), not a box on the page.
        ConfirmDialog(
            title = t("Custom"),
            confirm = t("Use"), confirmTag = "lock-custom-apply",
            confirmEnabled = number.isNotBlank(),
            onConfirm = { applyCustom() },
            onDismiss = { customOpen = false },
            content = {
                Column(Modifier.padding(top = Space.md), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
                    SettingsTextField(number, { number = it }, t("Time"), "lock-custom-number", gutter = false)
                    SettingsGroup(null, "lock-units") {
                        for (label in listOf("seconds", "minutes", "hours")) ChoiceRow(t(label), unit == label, "lock-unit-$label") { unit = label }
                    }
                }
            },
        )
    }
    if (showQrScanner) {
        QrLoginSheet(app) { showQrScanner = false }
    }
}

/** The icon of a signed-in device: a phone, a computer, or (when its name says neither) devices in general. */
private fun deviceIcon(name: String): Int {
    val n = name.lowercase()
    return when {
        listOf("android", "ios", "iphone", "ipad", "phone", "mobile").any { it in n } -> dev.morpheus.app.R.drawable.ic_ms_smartphone
        listOf("linux", "windows", "mac", "desktop", "web", "firefox", "chrome", "safari", "edge", "element").any { it in n } -> dev.morpheus.app.R.drawable.ic_ms_computer
        else -> dev.morpheus.app.R.drawable.ic_ms_devices
    }
}
