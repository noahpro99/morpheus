package dev.morpheus.app.ui

import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import dev.morpheus.app.AppModel
import dev.morpheus.app.PageRequest
import dev.morpheus.app.sentence
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.ModRow

/**
 * The mod view (#456, #927): a person across the rooms you share, where they stand in each, and the moderation you may do there (a
 * role, kick, ban, unban, with a reason). The Settings blocks: a section per room (its name over the state, the roles as choice
 * rows, then the actions as list rows), with the reason typed in the dialog its row opens (#881).
 * `page.roomId` is the person.
 */
@Composable
fun ModViewPage(app: AppModel, page: PageRequest) {
    val userId = page.roomId
    var rows by remember { mutableStateOf<List<ModRow>?>(null) }
    var reload by remember { mutableIntStateOf(0) }
    var reason by remember { mutableStateOf("") }
    var typing by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var ok by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(reload) { try { rows = app.morpheus.modViewRows(userId) } catch (e: Exception) { error = e.sentence() } }
    fun act(done: String, call: suspend () -> Unit) {
        if (busy) return
        busy = true
        scope.launch {
            try { call(); ok = done; error = null; reload++ } catch (e: Exception) { error = e.sentence() }
            busy = false
        }
    }
    // No title bar (#896): the page opens on its content, and its name is the first section header inside it.
    ScreenScaffold("page-mod-view", {}) { inner ->
        val modList = androidx.compose.foundation.lazy.rememberLazyListState()
        BottomFirstList("mod-list", modList, Modifier.padding(inner).padding(vertical = Space.lg)) {
            item {
                SettingsGroup(t("Mod view"), "mod-view") {
                    SettingsInfoRow(userId, "mod-user", monospace = true, small = true)
                    ListRow(t("Reason (optional)"), "mod-reason-row", supporting = reason.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { typing = true })
                }
            }
            val list = rows
            if (list == null) item {
                Skeleton(Modifier.padding(horizontal = Space.lg).testTag("mod-skeleton"))
            } else if (list.isEmpty()) item {
                SettingsNote(t("You share no rooms with them."), tag = "mod-none")
            } else {
                items(list.size, key = { list[it].roomId }) { at ->
                    val row = list[at]
                    SettingsGroup(row.name, "mod-${row.name}") {
                        SettingsInfoRow(row.state, "mod-state-row-${row.name}", headlineTag = "mod-state-${row.name}")
                        for (role in row.roles) {
                            ChoiceRow(role.label, role.current, "mod-role-${row.name}-${role.key}") {
                                act(t("Role changed.")) { app.morpheus.modSetRole(row.roomId, userId, role.key) }
                            }
                        }
                        if (row.kick) ListRow(t("Kick"), "mod-kick-${row.name}", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_person_remove) }, enabled = !busy, onClick = { act(t("Removed.")) { app.morpheus.modKick(row.roomId, userId, reason) } })
                        if (row.ban) ListRow(t("Ban"), "mod-ban-${row.name}", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_block) }, danger = true, enabled = !busy, onClick = { act(t("Banned.")) { app.morpheus.modBan(row.roomId, userId, reason) } })
                        if (row.unban) ListRow(t("Unban"), "mod-unban-${row.name}", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_verified_user) }, enabled = !busy, onClick = { act(t("Unbanned.")) { app.morpheus.modUnban(row.roomId, userId) } })
                    }
                }
            }
        }
    }
    if (typing) SettingsTextDialog(
        title = t("Reason (optional)"), value = reason, onChange = { reason = it }, label = t("Reason (optional)"),
        fieldTag = "mod-reason", confirm = t("Done"), confirmTag = "mod-reason-save",
        onConfirm = { typing = false }, onDismiss = { typing = false },
    )
    Note(ok, error)
}
