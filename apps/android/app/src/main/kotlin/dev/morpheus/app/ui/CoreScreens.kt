package dev.morpheus.app.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import uniffi.morpheus_ffi.ScreenDef
import uniffi.morpheus_ffi.ScreenIcon
import uniffi.morpheus_ffi.ScreenItem
import uniffi.morpheus_ffi.ScreenItemKind
import uniffi.morpheus_ffi.ScreenSection

// Screens defined once in the Rust core (#963, crates/view-model/src/screens.rs): which sections a screen has, their order, titles, notes, and each
// row's id, label, icon, kind and supporting line. Android draws them with Material 3 and keeps only the state each control holds; the iOS app reads
// the same definition, so the two cannot drift apart in structure. The core lists a bottom-first screen from the lowest up: a page's composables go
// in the reverse of that order (`asReversed`), a reversed list takes the core's order as it is.

/** A core screen by its id (`settings:Appearance`), with the facts only the app knows that its structure depends on (see `screen` in the ffi). */
@Composable
internal fun rememberScreen(id: String, vararg flags: String): ScreenDef = remember(id, flags.toList(), Words.version) { // the words are in the language in use: a new language draws them again
    requireNotNull(uniffi.morpheus_ffi.screen(id, flags.toList())) { "no core screen $id" }
}

/** The section of a screen by its id (the tag its group has). */
internal fun ScreenDef.part(id: String): ScreenSection = sections.first { it.id == id }

/** A screen's sections in the order they are drawn on a page that rests at the bottom (the first composed is the highest). */
internal fun ScreenDef.topDown(): List<ScreenSection> = sections.asReversed()

/** An item of a section by its id (also its test tag). */
internal fun ScreenSection.row(id: String): ScreenItem = items.first { it.id == id }

/** A section's rows in the order they are drawn from the top down. */
internal fun ScreenSection.topDown(): List<ScreenItem> = items.asReversed()

/** The drawable of a semantic icon: the Material symbol the Android app draws it with. */
internal fun iconRes(icon: ScreenIcon?): Int? = when (icon) {
    null -> null
    ScreenIcon.USER, ScreenIcon.PERSON -> dev.morpheus.app.R.drawable.ic_ms_person
    ScreenIcon.SHIELD -> dev.morpheus.app.R.drawable.ic_ms_shield
    ScreenIcon.BELL -> dev.morpheus.app.R.drawable.ic_ms_notifications
    ScreenIcon.PALETTE -> dev.morpheus.app.R.drawable.ic_ms_palette
    ScreenIcon.MIC -> dev.morpheus.app.R.drawable.ic_ms_mic
    ScreenIcon.EYE_OFF -> dev.morpheus.app.R.drawable.ic_ms_visibility_off
    ScreenIcon.LINK -> dev.morpheus.app.R.drawable.ic_ms_link
    ScreenIcon.HELP -> dev.morpheus.app.R.drawable.ic_ms_help
    ScreenIcon.LOGOUT -> dev.morpheus.app.R.drawable.ic_ms_logout
    ScreenIcon.SWITCH_ACCOUNT -> dev.morpheus.app.R.drawable.ic_ms_unfold_more
    ScreenIcon.REFRESH -> dev.morpheus.app.R.drawable.ic_ms_refresh
    ScreenIcon.ROCKET -> dev.morpheus.app.R.drawable.ic_ms_settings
    ScreenIcon.SETTINGS -> dev.morpheus.app.R.drawable.ic_ms_settings
    ScreenIcon.PHONE -> dev.morpheus.app.R.drawable.ic_ms_call
    ScreenIcon.SEARCH -> dev.morpheus.app.R.drawable.ic_ms_search
    ScreenIcon.PIN -> dev.morpheus.app.R.drawable.ic_ms_keep
    ScreenIcon.INFO -> dev.morpheus.app.R.drawable.ic_ms_info
    ScreenIcon.LOCK -> dev.morpheus.app.R.drawable.ic_ms_lock
    ScreenIcon.LOCK_OPEN -> dev.morpheus.app.R.drawable.ic_ms_lock_open
    ScreenIcon.ZOOM -> dev.morpheus.app.R.drawable.ic_ms_open_in_full
    ScreenIcon.ADD -> dev.morpheus.app.R.drawable.ic_ms_add
    ScreenIcon.REMOVE -> dev.morpheus.app.R.drawable.ic_ms_remove
    ScreenIcon.COPY -> dev.morpheus.app.R.drawable.ic_ms_content_copy
    ScreenIcon.FORUM -> dev.morpheus.app.R.drawable.ic_ms_forum
    ScreenIcon.STAR -> dev.morpheus.app.R.drawable.ic_ms_star
    ScreenIcon.HEART -> dev.morpheus.app.R.drawable.ic_ms_favorite
    ScreenIcon.BUG -> dev.morpheus.app.R.drawable.ic_ms_bug_report
    ScreenIcon.FORWARD -> dev.morpheus.app.R.drawable.ic_ms_forward
    ScreenIcon.LOGIN -> dev.morpheus.app.R.drawable.ic_ms_login
    ScreenIcon.MANAGE_ACCOUNTS -> dev.morpheus.app.R.drawable.ic_ms_manage_accounts
    ScreenIcon.IMAGE -> dev.morpheus.app.R.drawable.ic_ms_image
    ScreenIcon.DELETE -> dev.morpheus.app.R.drawable.ic_ms_delete
    ScreenIcon.EDIT -> dev.morpheus.app.R.drawable.ic_ms_edit
    ScreenIcon.MOOD -> dev.morpheus.app.R.drawable.ic_ms_mood
    ScreenIcon.VIDEO -> dev.morpheus.app.R.drawable.ic_ms_videocam
    ScreenIcon.VIDEO_OFF -> dev.morpheus.app.R.drawable.ic_ms_videocam_off
    ScreenIcon.MIC_OFF -> dev.morpheus.app.R.drawable.ic_ms_mic_off
    ScreenIcon.KEY -> dev.morpheus.app.R.drawable.ic_ms_key
    ScreenIcon.VERIFIED -> dev.morpheus.app.R.drawable.ic_ms_verified_user
    ScreenIcon.DEVICES -> dev.morpheus.app.R.drawable.ic_ms_devices
    ScreenIcon.FOLDER -> dev.morpheus.app.R.drawable.ic_ms_folder
    ScreenIcon.NO_ENCRYPTION -> dev.morpheus.app.R.drawable.ic_ms_no_encryption
    ScreenIcon.PIN_OFF -> dev.morpheus.app.R.drawable.ic_ms_keep_off
    ScreenIcon.SEND -> dev.morpheus.app.R.drawable.ic_ms_send
    ScreenIcon.MORE -> dev.morpheus.app.R.drawable.ic_ms_more_horiz
    ScreenIcon.HEADPHONES -> dev.morpheus.app.R.drawable.ic_lucide_headphones
    ScreenIcon.SCREEN_SHARE -> dev.morpheus.app.R.drawable.ic_ms_screen_share
    ScreenIcon.VOLUME_UP -> dev.morpheus.app.R.drawable.ic_ms_volume_up
    ScreenIcon.CALL_END -> dev.morpheus.app.R.drawable.ic_ms_call_end
    ScreenIcon.PERSON_ADD -> dev.morpheus.app.R.drawable.ic_ms_person_add
    ScreenIcon.CHAT -> dev.morpheus.app.R.drawable.ic_voice_chat
}

/** An item's leading icon, if it has one. */
internal fun leadingOf(item: ScreenItem): (@Composable () -> Unit)? = iconRes(item.icon)?.let { res -> { GlyphIcon(res) } }

/** A section as a Material 3 settings group: its title and id from the core, the rows the caller draws inside. */
@Composable
internal fun CoreGroup(section: ScreenSection, modifier: Modifier = Modifier, title: Boolean = true, content: @Composable ColumnScope.() -> Unit) {
    SettingsGroup(if (title) section.title else null, section.id, modifier, content)
}

/** A row the core defines, drawn as a list row: icon, label, supporting line and a chevron when it opens a page; `onClick` is what the app does. */
@Composable
internal fun CoreRow(
    item: ScreenItem,
    modifier: Modifier = Modifier,
    label: String = item.label,
    supporting: String? = item.supporting,
    enabled: Boolean = true,
    selected: Boolean = false,
    supportingLines: Int = 2,
    trailing: (@Composable () -> Unit)? = null,
    onClick: (() -> Unit)? = null,
) {
    ListRow(
        label, item.id, modifier,
        supporting = supporting,
        leading = leadingOf(item),
        trailing = trailing ?: if (item.kind == ScreenItemKind.NAVIGATION) { { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_chevron_right) } } else null,
        danger = item.kind == ScreenItemKind.DESTRUCTIVE,
        enabled = enabled,
        selected = selected,
        supportingLines = supportingLines,
        onClick = onClick,
    )
}

/** A toggle the core defines, drawn as a switch row. */
@Composable
internal fun CoreToggle(item: ScreenItem, checked: Boolean, onToggle: (Boolean) -> Unit) {
    ToggleRow(item.label, checked, item.id, supporting = item.supporting, onToggle = onToggle)
}

/** What opening a row's page or sheet does, as the core names it: a Settings page by its screen id (`settings:Appearance`). */
internal fun settingsPageKey(screen: String): String = screen.removePrefix("settings:")

/** A button of the composer pill the core defines (attach, emoji-button, send): its words in the language in use. */
@Composable
internal fun composerButton(id: String): ScreenItem = rememberScreen("composer-bar").part("composer-bar").row(id)
