package dev.morpheus.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import dev.morpheus.app.Screen
import uniffi.morpheus_ffi.RecoveryKind

/**
 * The one question every way of signing out goes through (#627: the You page, Settings > Account, the account menu): which account, what happens, and
 * when encrypted history may be lost (by the core's own status of the recovery and the other devices) a plain warning with the button that sets it
 * right first. Cancel, Back and a tap outside keep the session. The words are the view-model's (`sign_out_confirm`), the desktop's too.
 */
@Composable
fun SignOutDialog(model: AppModel, modifier: Modifier = Modifier) {
    val asking by model.signOutAsk.collectAsState()
    if (!asking) return
    val screen by model.screen.collectAsState()
    val account = (screen as? Screen.SignedIn)?.account?.userId ?: ""
    val own by model.ownProfile.collectAsState()
    val ownKey by model.ownAvatarKey.collectAsState()
    val names by dev.morpheus.app.People.names.collectAsState()
    val name = own?.name ?: dev.morpheus.app.People.nameOf(account, names)
    val status = model.security.collectAsState().value?.status?.collectAsState()?.value
    val others by androidx.compose.runtime.produceState(0) { value = (model.morpheus.savedAccounts().size - 1).coerceAtLeast(0) }
    val ask = remember(status, others) {
        uniffi.morpheus_ffi.signOutAsk(status?.recovery ?: RecoveryKind.UNKNOWN, status?.otherDevices ?: 0u, others.toUInt())
    }
    ConfirmDialog(
        ask.title, confirm = ask.confirm, confirmTag = "signout-confirm", onConfirm = { model.confirmSignOut() }, onDismiss = { model.cancelSignOut() }, danger = true,
        content = {
            Column(modifier.padding(top = Space.md), verticalArrangement = Arrangement.spacedBy(Space.md)) {
                Row(horizontalArrangement = Arrangement.spacedBy(Space.md), verticalAlignment = Alignment.CenterVertically) {
                    Avatar(own?.avatar, name, Size.avatar, key = ownKey)
                    Column {
                        Text(name, style = MaterialTheme.typography.titleMedium)
                        Text(account, Modifier.testTag("signout-account"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    }
                }
                Text(ask.body, Modifier.testTag("signout-body"), style = MaterialTheme.typography.bodyMedium)
                ask.warning?.let { Text(it, Modifier.testTag("signout-warning"), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
                ask.next?.let { Text(it, Modifier.testTag("signout-next"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium) }
                ask.fix?.let { fix -> TextButton({ model.cancelSignOut(); model.openSecurity() }, Modifier.testTag("signout-fix")) { Text(fix) } }
            }
        },
    )
}
