package dev.morpheus.app.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import dev.morpheus.app.AppModel
import dev.morpheus.app.sentence
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.EmojiPackInfo
import uniffi.morpheus_ffi.PermissionsInfo

// Edit room's own pages (#422, #423, #927): Permissions and Custom emoji, in the Settings blocks' sections like every other page
// (ui/SettingsBlocks.kt, `SettingsGroup` and the shared rows), bottom-first (#868).

/**
 * Edit room > Permissions (#422): for sending, reacting, pinning and calling, who may: everyone, moderators and admins, or admins only.
 * One group per permission (its title the question), its levels the choice rows; a choice is kept at once.
 */
@Composable
fun PermissionsSection(app: AppModel, roomId: String) {
    var info by remember { mutableStateOf<PermissionsInfo?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(roomId) { try { info = app.morpheus.roomPermissions(roomId) } catch (_: Exception) {} }
    val shown = info ?: return
    shown.note?.let { SettingsNote(it, tag = "perm-note") }
    for (row in shown.rows) {
        SettingsGroup(row.label, "perm-${row.id}") {
            for (choice in row.choices) {
                ChoiceRow(choice.label, choice.selected, "perm-${row.id}-${choice.power}") {
                    if (!shown.canChange) return@ChoiceRow
                    scope.launch {
                        try { info = app.morpheus.setRoomPermission(roomId, row.id, choice.power); error = null } catch (e: Exception) { error = e.sentence(); info = try { app.morpheus.roomPermissions(roomId) } catch (_: Exception) { info } }
                    }
                }
            }
        }
    }
    Note(null, error)
}

/**
 * Edit room > custom emoji (#423): the room's (or server's) pack, a group per emoji (its picture and shortcode, then Rename and
 * Remove), and the Add row at the foot of the page; only where the room's levels allow it (#927).
 */
@Composable
fun EmojiSection(app: AppModel, roomId: String) {
    var pack by remember { mutableStateOf<EmojiPackInfo?>(null) }
    var reload by remember { mutableIntStateOf(0) }
    var name by remember { mutableStateOf("") }
    var renaming by remember { mutableStateOf<String?>(null) }
    var renamed by remember { mutableStateOf("") }
    var typing by remember { mutableStateOf<String?>(null) }
    var ok by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    fun run(done: String, call: suspend () -> Unit) {
        scope.launch {
            try { call(); ok = done; error = null; reload++ } catch (e: Exception) { error = e.sentence(); ok = null }
        }
    }
    val picker = rememberPicturePicker { square -> run(t("Emoji added.")) { app.morpheus.addRoomEmoji(roomId, name, "emoji.png", square); name = ""; typing = null } }
    LaunchedEffect(roomId, reload) { try { pack = app.morpheus.roomEmojiPack(roomId) } catch (_: Exception) {} }
    val shown = pack ?: return
    if (!shown.editable) SettingsNote(t("Only people who may change this room's settings can change its emoji."), tag = "emoji-note")
    for (emoji in shown.emotes) {
        SettingsGroup(null, "emoji-${emoji.shortcode}") {
            SettingsInfoRow(
                ":${emoji.shortcode}:", "emoji-row-${emoji.shortcode}",
                leading = { Avatar(emoji.media, emoji.shortcode, Size.avatarSm) },
            )
            if (shown.editable) {
                ListRow(t("Rename"), "emoji-rename-${emoji.shortcode}", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_edit) }, onClick = { renaming = emoji.shortcode; renamed = emoji.shortcode })
                ListRow(t("Remove"), "emoji-remove-${emoji.shortcode}", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_delete) }, danger = true, onClick = { run(t("Emoji removed.")) { app.morpheus.removeRoomEmoji(roomId, emoji.shortcode) } })
            }
        }
    }
    if (shown.editable) {
        SettingsGroup(t("Custom emoji"), "emoji-add-group") {
            ListRow(t("Add emoji…"), "emoji-add", supporting = name.ifBlank { t("None") }, leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_add) }, onClick = { typing = "add" })
        }
        picker.Show()
    }
    renaming?.let { old ->
        SettingsTextDialog(
            title = t("New name"), value = renamed, onChange = { renamed = it }, label = t("New name"),
            fieldTag = "emoji-rename-input", confirm = t("Save"), confirmTag = "emoji-rename-save",
            onConfirm = { renaming = null; run(t("Emoji renamed.")) { app.morpheus.renameRoomEmoji(roomId, old, renamed) } },
            onDismiss = { renaming = null },
        )
    }
    if (typing == "add") {
        // The emoji's name is typed first; its picture is chosen when the dialog is answered (#881).
        SettingsTextDialog(
            title = t("Name for the new emoji"), value = name, onChange = { name = it }, label = t("Name for the new emoji"),
            fieldTag = "emoji-name", confirm = t("Add emoji…"), confirmTag = "emoji-add-pick", confirmEnabled = name.isNotBlank(),
            onConfirm = { typing = null; picker.pick() },
            onDismiss = { typing = null },
        )
    }
    Note(ok, error)
}
