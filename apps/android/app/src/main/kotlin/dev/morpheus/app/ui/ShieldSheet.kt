package dev.morpheus.app.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import uniffi.morpheus_ffi.MessageItem
import uniffi.morpheus_ffi.ShieldItem

/**
 * The sheet a tap on a message's shield opens (#866): who sent the message, from which session, why it is flagged —
 * the same words the desktop's shield tooltip shows, from the core — and what can be done about it: a tap on the sender
 * opens their profile, "Learn more" the Security page. A Material 3 bottom sheet; back (or a drag down, or a tap
 * outside) closes it.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ShieldSheet(message: MessageItem, shield: ShieldItem, onLearnMore: () -> Unit, onClose: () -> Unit) {
    val reason = reasonWords(shield.reason)
    val openProfile = LocalOpenProfile.current
    val room = LocalProfileRoom.current
    ModalBottomSheet(
        onDismissRequest = onClose,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = Space.lg).padding(bottom = Space.lg).testTag("shield-sheet"),
            verticalArrangement = Arrangement.spacedBy(Space.md),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                GlyphIcon(
                    dev.morpheus.app.R.drawable.ic_ms_shield,
                    Modifier.testTag("shield-sheet-icon"),
                    size = Size.stateIcon,
                    tint = if (shield.red) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(t("Why the shield?"), Modifier.testTag("shield-sheet-title"), style = MaterialTheme.typography.titleMedium)
            }
            // Who sent it: a tap opens their profile.
            Surface(
                onClick = { openProfile?.invoke(message.senderId, message.senderName, message.senderAvatar, room) },
                modifier = Modifier.fillMaxWidth().heightIn(min = Size.row).testTag("shield-sheet-who"),
                color = androidx.compose.ui.graphics.Color.Transparent,
            ) {
            Row(
                Modifier.fillMaxWidth().heightIn(min = Size.row),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.lg),
            ) {
                Avatar(message.senderAvatar, message.senderName, Size.avatar, key = message.senderAvatarKey, userId = message.senderId)
                Column {
                    Text(dev.morpheus.app.Streamer.name(message.senderName), Modifier.testTag("shield-sheet-sender"), style = MaterialTheme.typography.bodyLarge)
                    Text(dev.morpheus.app.Streamer.id(message.senderId), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                }
            }
            }
            // The session that encrypted it, when the crypto layer knows it.
            val device = shield.device
            if (device != null) {
                Row(horizontalArrangement = Arrangement.spacedBy(Space.sm), verticalAlignment = Alignment.CenterVertically) {
                    Text(t("Device"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    Text(device, Modifier.testTag("shield-sheet-device"), style = MaterialTheme.typography.bodyMedium)
                }
            }
            Text(reason, Modifier.testTag("shield-sheet-reason"), style = MaterialTheme.typography.bodyLarge)
            Row(horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                TextButton(
                    { onClose(); onLearnMore() },
                    Modifier.testTag("shield-sheet-learn"),
                ) { Text(t("Learn more")) }
                TextButton(onClose, Modifier.testTag("shield-sheet-close")) { Text(t("Close")) }
            }
        }
    }
}
