package dev.morpheus.app.ui

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.background
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import dev.morpheus.app.Screen
import uniffi.morpheus_ffi.AccountItem

/**
 * What each account on this phone looks like when it is not the one running (#628, as the desktop's #275): its name, the key of its picture in the
 * disk cache and the colour of its theme, kept as each account is used, so the others show at once in the switcher.
 */
object AccountLooks {
    data class Look(val name: String, val avatarKey: String?, val accent: Int?)

    private fun prefs(context: Context) = context.getSharedPreferences("account-looks", Context.MODE_PRIVATE)

    fun read(context: Context, userId: String): Look? {
        val parts = prefs(context).getString(userId, null)?.split('\u0000') ?: return null
        if (parts.size < 3) return null
        return Look(parts[0], parts[1].ifEmpty { null }, parts[2].toIntOrNull())
    }

    fun remember(context: Context, userId: String, name: String, avatarKey: String?, accent: Int) {
        if (userId.isEmpty()) return
        prefs(context).edit().putString(userId, listOf(name, avatarKey.orEmpty(), accent.toString()).joinToString("\u0000")).apply()
    }
}

/** Keeps the signed-in account's look (name, picture key, theme colour) for the switcher, as it changes. */
@Composable
fun AccountLooksKeeper(model: AppModel) {
    val screen by model.screen.collectAsState()
    val account = (screen as? Screen.SignedIn)?.account?.userId ?: return
    val own by model.ownProfile.collectAsState()
    val key by model.ownAvatarKey.collectAsState()
    val context = LocalContext.current
    val accent = MaterialTheme.colorScheme.primary
    LaunchedEffect(account, own?.name, key, accent) {
        own?.name?.let { AccountLooks.remember(context, account, it, key, accent.toArgbCompat()) }
    }
}

private fun Color.toArgbCompat(): Int = this.toArgb()

/**
 * The accounts on this phone, from the You page's account card or Settings > Account (#628): each an M3 two-line list item (72 dp) with its picture, its
 * name over its ID, on its own theme colour, the current one marked; then Add an account and Sign out (which asks first, #627).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AccountChooserSheet(model: AppModel, onClose: () -> Unit) {
    val context = LocalContext.current
    val accounts by produceState(emptyList<AccountItem>()) { value = model.morpheus.savedAccounts() }
    val own by model.ownProfile.collectAsState()
    val ownKey by model.ownAvatarKey.collectAsState()
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    // The sheet's structure is the core's (#963): its title, the list slot, then Add an account and Sign out, with their ids, words and icons.
    val def = rememberScreen("account-switcher")
    val add = def.part("account-actions").row("account-add")
    val signOut = def.part("account-actions").row("account-sign-out")
    val pick: (AccountItem) -> Unit = { account -> if (account.active) onClose() else { onClose(); model.switchAccountTo(account.key) } }
    ModalBottomSheet(onDismissRequest = onClose, sheetState = state, containerColor = MaterialTheme.colorScheme.surfaceContainerHigh) {
        Column(Modifier.fillMaxWidth().testTag("account-sheet")) {
            Text(def.part("accounts").title.orEmpty(), Modifier.padding(horizontal = Space.lg, vertical = Space.sm), style = MaterialTheme.typography.titleMedium)
            val list = androidx.compose.foundation.lazy.rememberLazyListState()
            LazyColumn(Modifier.stretch(list).fillMaxWidth().testTag(def.part("accounts").row("account-list").id), state = list) {
                // The accounts are one Material 3 group (#911): the current account's highlight is the group's row, rounded to
                // its place by the shared settings-row shape (concentric with the group), not a square fill.
                item(key = "accounts") {
                    SettingsGroup(null, def.part("accounts").id) {
                        for (account in accounts) {
                            val look = AccountLooks.read(context, account.userId)
                            // The saved name until it is known: the ID's local part.
                            val name = (if (account.active) own?.name else null) ?: look?.name ?: account.userId.removePrefix("@").substringBefore(':')
                            val picture = (if (account.active) ownKey else null) ?: look?.avatarKey
                            // The current account is Material 3's selected row (#911): the tonal secondaryContainer, its ink the
                            // matching onSecondaryContainer through the core's contrast helper, so the avatar stands out of the
                            // row instead of drowning in the saturated primary. The other accounts keep their own theme colour.
                            val selectedFill = MaterialTheme.colorScheme.secondaryContainer
                            val fill = (if (account.active) selectedFill else look?.accent?.let { Color(it) })
                            val ink = if (account.active) {
                                readable(MaterialTheme.colorScheme.onSecondaryContainer, selectedFill)
                            } else {
                                fill?.let { onColour(it) } ?: MaterialTheme.colorScheme.onSurface
                            }
                            SurfaceRow(
                                Modifier.fillMaxWidth().heightIn(min = 72.dp)
                                    // The row's rounded shape comes from its place in the group; the fill is clipped to it, and the
                                    // content keeps the row's padding (the padding is inside the surface, not around it).
                                    .settingsRow()
                                    // One stop for TalkBack ("alice, @alice:localhost, selected"): a selectable row, the current account selected.
                                    .selectable(selected = account.active, role = androidx.compose.ui.semantics.Role.RadioButton, onClick = { pick(account) })
                                    .testTag("account-row-${account.userId}"),
                                color = fill ?: MaterialTheme.colorScheme.surfaceContainer,
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(Space.lg),
                                fill = false,
                                contentModifier = Modifier.padding(horizontal = Space.lg, vertical = Space.sm),
                            ) {
                                Avatar(
                                    if (account.active) own?.avatar else null, name, Size.avatar,
                                    modifier = Modifier.testTag("account-avatar-${account.userId}"),
                                    key = picture, userId = account.userId,
                                )
                                Column(Modifier.weight(1f)) {
                                    Text(name, Modifier.testTag("account-name-${account.userId}"), color = ink, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                                    Text(account.userId, color = ink.copy(alpha = 0.8f), style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                                }
                                if (account.active) GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check, tint = ink)
                            }
                        }
                    }
                }
            }
            // The same Material 3 list item as the account row (#911): the group's 16 dp inset, then the item's own 16 dp start,
            // the avatar's 40 dp leading slot and 16 dp to the text, so their icons sit on the avatar's column and their
            // labels start where the account's name does.
            ListRow(
                add.label, add.id, modifier = Modifier.padding(horizontal = Space.lg), headlineTag = "account-add-label",
                leading = {
                    Box(Modifier.size(Size.avatar), contentAlignment = Alignment.Center) {
                        GlyphIcon(requireNotNull(iconRes(add.icon)), Modifier.testTag("account-add-icon"))
                    }
                },
            ) { onClose(); model.beginAddAccount() }
            ListRow(
                signOut.label, signOut.id, modifier = Modifier.padding(horizontal = Space.lg), danger = signOut.kind == uniffi.morpheus_ffi.ScreenItemKind.DESTRUCTIVE, headlineTag = "account-sign-out-label",
                leading = {
                    Box(Modifier.size(Size.avatar), contentAlignment = Alignment.Center) {
                        GlyphIcon(requireNotNull(iconRes(signOut.icon)), Modifier.testTag("account-sign-out-icon"))
                    }
                },
            ) { onClose(); model.askSignOut() }
        }
    }
}

/** The switcher and what it asks first: with a call going, switching ends it, said plainly (#628). */
@Composable
fun AccountChooserHost(model: AppModel) {
    val open by model.accountSheetOpen.collectAsState()
    val ask by model.switchCallAsk.collectAsState()
    if (ask) {
        ConfirmDialog(
            t("Switch account"), text = t("A call is going. Switching accounts ends the call."), textTag = "switch-call-text",
            confirm = t("End the call and switch"), confirmTag = "switch-call-confirm", onConfirm = { model.confirmSwitchWithCall() }, onDismiss = { model.cancelSwitchCall() }, danger = true,
        )
    }
    if (open) AccountChooserSheet(model) { model.closeAccountSheet() }
}
