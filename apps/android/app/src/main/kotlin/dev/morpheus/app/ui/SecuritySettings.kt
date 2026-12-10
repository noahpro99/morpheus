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
    // "Enter recovery key" on this page: the same unlock the Encryption screen does (#837).
    fun unlockHere() {
        if (busy || enteredKey.isBlank()) return
        busy = true
        scope.launch {
            try { app.morpheus.recover(enteredKey.trim()); enteredKey = ""; reload++ } catch (e: Exception) { problem(e) }
            busy = false
        }
    }

    SmallHeading(t("Encryption"), Modifier.padding(horizontal = Space.lg))
    val current = status
    if (current == null) {
        Text(t("Loading…"), Modifier.padding(horizontal = Space.lg), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
    } else {
        Card(
            Modifier.padding(horizontal = Space.lg).fillMaxWidth(),
            colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh, contentColor = ComposerColours.text(MaterialTheme.colorScheme)),
        ) {
            Row(Modifier.padding(Space.lg), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.md)) {
                GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_shield, tint = ComposerColours.hint(MaterialTheme.colorScheme))
                Column {
                    Text(if (current.deviceVerified) t("This device is verified") else t("This device is not verified"), Modifier.testTag("settings-security-state"), style = MaterialTheme.typography.bodyLarge)
                    Text(
                        when (current.recovery) {
                            RecoveryKind.ENABLED -> t("Key backup connected")
                            RecoveryKind.NEEDS_KEY -> t("Key backup found; enter your recovery key to read older messages")
                            RecoveryKind.DISABLED -> t("No key backup on this account")
                            RecoveryKind.UNKNOWN -> t("Checking key backup…")
                        },
                        Modifier.testTag("settings-security-backup"), style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }
        }
        if (!current.deviceVerified || current.recovery == RecoveryKind.NEEDS_KEY) {
            SettingsGroup(null, "security-state") {
                ListRow(t("Verify or unlock this device"), "security-open-encryption", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_verified_user) }, trailing = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_chevron_right) }) { app.openSecurity() }
            }
        }
        val key = newKey
        val actions = securityActions(current.deviceVerified, current.recovery)
        if (key != null) {
            Column(Modifier.padding(horizontal = Space.lg), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
                Text(t("Your recovery key"), style = MaterialTheme.typography.titleMedium)
                Text(t("Save it somewhere safe, like a password manager. With it, any new device can read your encrypted history; without it, history is lost if you lose all your signed-in devices."), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                Text(key, Modifier.testTag("new-recovery-key"), style = MaterialTheme.typography.bodyLarge, fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace)
                Button({ newKey = null }, Modifier.testTag("key-saved")) { Text(t("I have saved it")) }
            }
        } else {
            val copy = securityCopy()
            if (actions.any { it.kind == SecurityActionKind.VERIFY }) {
                Text(
                    t(copy.unverifiedExplanation),
                    Modifier.padding(horizontal = Space.lg).testTag("settings-security-explanation"),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
            // The ways out, in the order the one shared list keeps (#837 round 3): an unverified
            // device can never make a key that works, so it gets no "New recovery key".
            Column(
                Modifier.padding(horizontal = Space.lg),
                verticalArrangement = Arrangement.spacedBy(Space.md),
            ) {
                for (item in actions) {
                    when (item.kind) {
                        SecurityActionKind.VERIFY -> Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                            OutlinedButton({ app.openSecurity() }, Modifier.testTag("verify-device"), enabled = !busy) { Text(t(item.label)) }
                            Text(t(item.note), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                        }
                        SecurityActionKind.ENTER_KEY -> Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                            OutlinedTextField(
                                enteredKey, { enteredKey = it },
                                Modifier.fillMaxWidth().testTag("recovery-key"),
                                label = { Text(t(item.label)) },
                                singleLine = true,
                            )
                            Text(t(item.note), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                            Button({ unlockHere() }, Modifier.testTag("recover"), enabled = !busy && enteredKey.isNotBlank()) { Text(t("Unlock")) }
                        }
                        SecurityActionKind.NEW_KEY -> Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                            OutlinedButton({ asking = Asking.CHANGE }, Modifier.testTag("new-recovery-key-action"), enabled = !busy) { Text(t(item.label)) }
                            Text(t(item.note), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                        }
                        SecurityActionKind.IDENTITY_RESET -> Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                            OutlinedButton({ asking = Asking.RESET }, Modifier.testTag("identity-reset"), enabled = !busy) { Text(t(item.label)) }
                            Text(t(item.note), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                        }
                        SecurityActionKind.SET_UP -> Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                            Button({ makeKey { app.morpheus.enableRecovery() } }, Modifier.testTag("set-up-recovery"), enabled = !busy) { Text(t(item.label)) }
                            Text(t(item.note), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                }
            }
        }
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
                    OutlinedTextField(password, { password = it }, Modifier.fillMaxWidth().testTag("reset-password"), singleLine = true, label = { Text(t("Password")) }, visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation())
                },
            )
        }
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
                        leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_call) },
                        trailing = if (device.isCurrent) { { Text(t("this device"), Modifier.testTag("device-this"), style = MaterialTheme.typography.labelMedium) } } else null,
                    )
                }
            }
        }
    }
    if (hasMore) {
        TextButton(
            { devicesExpanded = !devicesExpanded },
            Modifier.padding(horizontal = Space.lg).testTag(if (devicesExpanded) "devices-collapse" else "devices-expand"),
        ) {
            GlyphIcon(
                if (devicesExpanded) dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_up else dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_down,
                size = 20.dp,
            )
            Text(
                if (devicesExpanded) t("Show fewer") else t("Show all devices"),
                Modifier.padding(start = Space.sm),
            )
        }
    }
    OutlinedButton({ showQrScanner = true }, Modifier.padding(horizontal = Space.lg).testTag("scan-desktop-qr-security")) {
        GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_login)
        Text(t("Scan Desktop QR Code"), Modifier.padding(start = Space.sm))
    }

    SmallHeading(t("Locked chats"), Modifier.padding(horizontal = Space.lg))
    Text(
        t("A chat locked with a password (its menu, Lock with a password) opens again with the password only. Unlocked, it locks itself when you have not been looking at it for:"),
        Modifier.padding(horizontal = Space.lg), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium,
    )
    val selectedChoice = choices.firstOrNull { it.selected }
    val currentLabel = if (customOpen || selectedChoice?.key == "custom") {
        choices.firstOrNull { it.key == "custom" }?.label ?: t("Custom")
    } else {
        selectedChoice?.label ?: t("Immediately")
    }
    Box(Modifier.padding(horizontal = Space.lg).padding(top = Space.sm).testTag("lock-timeouts")) {
        OutlinedButton(
            onClick = { menuExpanded = !menuExpanded },
            modifier = Modifier.fillMaxWidth().testTag("lock-timeout-selector"),
            colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.onSurface),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    currentLabel,
                    modifier = Modifier.weight(1f),
                    maxLines = 1,
                    overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodyLarge,
                )
                GlyphIcon(
                    if (menuExpanded) dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_up else dev.morpheus.app.R.drawable.ic_ms_keyboard_arrow_down,
                    size = 20.dp,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        DropdownMenu(
            expanded = menuExpanded,
            onDismissRequest = { menuExpanded = false },
            modifier = Modifier.testTag("lock-timeout-menu"),
        ) {
            for (choice in choices) {
                val custom = choice.key == "custom"
                val isSelected = if (custom) customOpen || choice.selected else (!customOpen && choice.selected)
                DropdownMenuItem(
                    text = { Text(choice.label) },
                    onClick = {
                        menuExpanded = false
                        if (custom) {
                            customOpen = true
                        } else {
                            try {
                                app.morpheus.setLockTimeout(choice.key)
                                choices = app.morpheus.lockTimeoutChoices()
                                customOpen = false
                            } catch (e: Exception) {
                                problem(e)
                            }
                        }
                    },
                    modifier = Modifier.testTag("lock-timeout-${choice.key}"),
                    trailingIcon = if (isSelected) {
                        { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check_fill, size = 20.dp) }
                    } else null,
                )
            }
        }
    }
    if (customOpen || choices.any { it.key == "custom" && it.selected }) {
        Column(Modifier.padding(horizontal = Space.lg).padding(top = Space.sm).testTag("lock-custom"), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
            OutlinedTextField(number, { number = it }, Modifier.width(120.dp).testTag("lock-custom-number"), singleLine = true, label = { Text(t("Time")) })
            SettingsGroup(null, "lock-units") {
                for (label in listOf("seconds", "minutes", "hours")) ChoiceRow(t(label), unit == label, "lock-unit-$label") { unit = label }
            }
            Button({
                try { app.morpheus.setLockTimeoutCustom(number, unit); choices = app.morpheus.lockTimeoutChoices() } catch (e: Exception) { problem(e) }
            }, Modifier.testTag("lock-custom-apply"), enabled = number.isNotBlank()) { Text(t("Use")) }
        }
    }
    if (showQrScanner) {
        QrLoginSheet(app) { showQrScanner = false }
    }
}
