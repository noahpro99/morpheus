package dev.morpheus.app.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import dev.morpheus.app.AppState
import uniffi.morpheus_ffi.Appearance
import uniffi.morpheus_ffi.ThemeLook
import uniffi.morpheus_ffi.ThemeRowItemKind

private fun argb(v: UInt) = opaqueColour(v)

/**
 * The theme part of Settings > Appearance (#490, #446): one row that fits the width (Material You where offered, Dark, Midnight, Light, the
 * newest custom theme, Custom), the Custom panel (a colour or a pasted code, a preview, and the history of looks), and Share theme, which
 * opens Android's share sheet with the code. The rules (the row's order, the history) are Rust's (`view_model::theme_row`).
 */
@Composable
@Suppress("ModifierMissing", "MultipleEmitters") // a settings section: the host lays it out, its rows and dialog are one unit
fun ThemeSettings(app: AppModel, t: (String) -> String, look: Appearance, attempt: (() -> Unit) -> Unit, share: Boolean = true) {
    val context = LocalContext.current
    var version by remember { mutableIntStateOf(0) }
    var customOpen by remember { mutableStateOf(false) }
    val offered = MaterialYou.offered()
    val entries = remember(look, version, MaterialYou.enabled) { app.morpheus.themeRowNow(offered, offered && MaterialYou.enabled) }
    fun use(change: () -> Appearance) = attempt { MaterialYou.set(context, false); app.useAppearance(change()); version++ }
    // The looks (#879): Material 3 tiles in one rounded container, a primary outline and a check on the one in use, then Share theme.
    SettingsGroup(t("Theme"), "theme") {
        SettingsTileGrid("setting-theme", entries.map { entry ->
            val tile: @Composable (Modifier) -> Unit = { at ->
                val tag = when (entry.kind) {
                    ThemeRowItemKind.MATERIAL_YOU -> "theme-material-you"
                    ThemeRowItemKind.BUILTIN -> "theme-${entry.theme}"
                    ThemeRowItemKind.RECENT -> "theme-recent"
                    ThemeRowItemKind.CUSTOM -> "theme-custom"
                }
                val label = when (entry.kind) {
                    ThemeRowItemKind.MATERIAL_YOU -> t("Material You")
                    ThemeRowItemKind.BUILTIN -> t(entry.theme.replaceFirstChar { it.uppercase() })
                    ThemeRowItemKind.RECENT -> "#${entry.colour.orEmpty()}"
                    ThemeRowItemKind.CUSTOM -> t("Custom")
                }
                SettingsTile(
                    label, tag, entry.selected,
                    onPick = {
                        when (entry.kind) {
                            ThemeRowItemKind.MATERIAL_YOU -> attempt { MaterialYou.set(context, true); version++ }
                            ThemeRowItemKind.BUILTIN -> use { app.morpheus.setTheme(entry.theme) }
                            ThemeRowItemKind.RECENT -> use { app.morpheus.useThemeLook(entry.theme, entry.colour) }
                            ThemeRowItemKind.CUSTOM -> customOpen = true
                        }
                    },
                    modifier = at,
                    checkTag = "theme-check",
                ) {
                    if (entry.sidebar != 0u || entry.chat != 0u) {
                        Row(Modifier.fillMaxSize()) {
                            Surface(Modifier.weight(1f).fillMaxSize(), color = argb(entry.sidebar)) {}
                            Surface(Modifier.weight(2f).fillMaxSize(), color = argb(entry.chat)) {}
                        }
                    } else if (entry.kind == ThemeRowItemKind.CUSTOM) {
                        // A big palette icon on the swatch (#936), its ink picked by contrast for that fill.
                        val fill = MaterialTheme.colorScheme.primaryContainer
                        Surface(Modifier.fillMaxSize(), color = fill) {
                            Box(contentAlignment = Alignment.Center) {
                                GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_palette, Modifier.testTag("theme-custom-palette"), size = 32.dp, tint = onColour(fill))
                            }
                        }
                    } else Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.primaryContainer) {}
                }
            }
            tile
        })
        // Share theme: Android's share sheet with the code (the code itself is not shown).
        if (share) ListRow(t("Share theme"), "theme-share", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_forward) }, onClick = {
            val code = app.morpheus.themeCode()
            AppState.lastShare = code
            val send = android.content.Intent(android.content.Intent.ACTION_SEND).setType("text/plain").putExtra(android.content.Intent.EXTRA_TEXT, code)
            context.startActivity(android.content.Intent.createChooser(send, t("Share theme")).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK))
        })
    }
    if (customOpen) CustomThemeSheet(app, t, look, attempt, { version++ }) { customOpen = false }
}

/** The Custom panel, a Material 3 bottom sheet (#903): it comes up from the foot of the screen at its full width, so the wheel sits in
 * thumb reach and Apply is a filled button at its own foot; the content scrolls when the screen is short, and a drag down, Close or
 * the back key dismisses it. A colour (or a pasted theme code, previewed first), what it would look like, and recent colours. */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun CustomThemeSheet(app: AppModel, t: (String) -> String, look: Appearance, attempt: (() -> Unit) -> Unit, changed: () -> Unit, close: () -> Unit) {
    val context = LocalContext.current
    var colour by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    var fromCode by remember { mutableStateOf<ThemeLook?>(null) }
    var version by remember { mutableIntStateOf(0) }
    // What would be used: the previewed code's look, else the typed colour on the theme in use.
    val typed = remember(colour) { if (colour.isBlank()) null else try { uniffi.morpheus_ffi.lookSwatch(look.theme, colour).let { ThemeLook(look.theme, colour.trim().trimStart('#')) } } catch (_: Exception) { null } }
    val pending = if (colour.isNotBlank()) typed else fromCode
    val sheet = androidx.compose.material3.rememberModalBottomSheetState(skipPartiallyExpanded = true)
    androidx.compose.material3.ModalBottomSheet(
        onDismissRequest = close,
        sheetState = sheet,
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        Column(Modifier.fillMaxWidth()) {
            Row(Modifier.fillMaxWidth().padding(start = Space.lg, end = Space.sm, top = Space.xs), verticalAlignment = Alignment.CenterVertically) {
                Text(t("Custom theme"), Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                SettingsButton(t("Close"), "dialog-cancel", { close() }, kind = SettingsButtonKind.Text, gutter = false)
            }
            val panelScroll = androidx.compose.foundation.rememberScrollState()
            Column(
                Modifier.stretch(panelScroll).fillMaxWidth().heightIn(max = 600.dp).verticalScroll(panelScroll).testTag("custom-theme").padding(top = Space.md),
                verticalArrangement = Arrangement.spacedBy(Space.md),
            ) {
                ColourPicker(app.morpheus, colour, { colour = it; fromCode = null }, if (look.colour != null) "${t("Custom colour")} #${look.colour}" else t("Custom colour"), refreshKey = version)
                Row(Modifier.padding(horizontal = Space.lg), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                    SettingsTextField(code, { code = it }, t("Paste a theme code."), "code-input", Modifier.weight(1f), gutter = false)
                    SettingsButton(t("Preview"), "code-preview", { attempt { fromCode = app.morpheus.themeLookOfCode(code); colour = "" } }, kind = SettingsButtonKind.Text, enabled = code.isNotBlank(), gutter = false)
                }
            }
            // Apply at the sheet's foot, within a thumb's reach, whatever the content's height.
            Row(Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.md)) {
                SettingsButton(
                    t("Apply"), "colour-apply",
                    onClick = { pending?.let { p -> attempt { MaterialYou.set(context, false); app.useAppearance(app.morpheus.useThemeLook(p.theme, p.colour)); p.colour?.let { app.morpheus.noteRecentColour(it) }; version++; changed(); colour = p.colour.orEmpty(); fromCode = null } } },
                    modifier = Modifier.fillMaxWidth(), kind = SettingsButtonKind.Filled, enabled = pending != null, gutter = false,
                )
            }
        }
    }
}
