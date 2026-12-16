package dev.morpheus.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.onClick as semanticsOnClick
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp

// The settings building blocks (#874): every Settings page is made of these (and of `SettingsGroup`, `ListRow`, `ToggleRow`, `ChoiceRow`
// and `CheckRow` in M3.kt), so every page reads like Google's own settings: a section title in primary over one rounded container of
// Material 3 list items, the actions as list items, and the few buttons and fields the pages need on the 16 dp gutter. The Android rules
// (crates/view-model/src/android_rules.rs) keep a page from drawing its own headings, buttons or fields.

/** Which Material 3 button a [SettingsButton] is: the filled one for the page's main action, tonal for a secondary one, outlined or text for the rest. */
enum class SettingsButtonKind { Filled, Tonal, Outlined, Text }

/** A button on the 16 dp gutter of a settings page (or of a dialog's content, where it has no gutter). */
@Composable
fun SettingsButton(
    label: String,
    tag: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: SettingsButtonKind = SettingsButtonKind.Tonal,
    enabled: Boolean = true,
    icon: Int? = null,
    gutter: Boolean = true,
) {
    val at = modifier.let { if (gutter) it.padding(horizontal = Space.lg) else it }.heightIn(min = Size.target).testTag(tag)
    val content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit = {
        if (icon != null) {
            GlyphIcon(icon, size = 20.dp)
            Text(label, Modifier.padding(start = Space.sm), style = MaterialTheme.typography.labelLarge)
        } else Text(label, style = MaterialTheme.typography.labelLarge)
    }
    when (kind) {
        SettingsButtonKind.Filled -> Button(onClick, at, enabled = enabled, content = content)
        SettingsButtonKind.Tonal -> FilledTonalButton(onClick, at, enabled = enabled, content = content)
        SettingsButtonKind.Outlined -> OutlinedButton(onClick, at, enabled = enabled, content = content)
        SettingsButtonKind.Text -> TextButton(onClick, at, enabled = enabled, content = content)
    }
}

/** An explanation under a section's title or rows: body-medium in the variant colour, on the gutter. */
@Composable
fun SettingsNote(text: String, modifier: Modifier = Modifier, tag: String? = null, error: Boolean = false) {
    Text(
        text,
        modifier.padding(horizontal = Space.lg).let { if (tag != null) it.testTag(tag) else it },
        style = MaterialTheme.typography.bodyMedium,
        color = if (error) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

/** A section's chevron: the arrow that ends a settings row that opens a page (#927). */
@Composable
fun SettingsChevron(modifier: Modifier = Modifier, tag: String? = null, tint: androidx.compose.ui.graphics.Color = MaterialTheme.colorScheme.onSurfaceVariant) {
    GlyphIcon(
        dev.morpheus.app.R.drawable.ic_ms_chevron_right,
        modifier.let { if (tag != null) it.testTag(tag) else it },
        size = 20.dp,
        tint = tint,
    )
}

/** A section's title outside a container (over a control that is not a list item): the same type and colour as [SettingsGroup]'s. */
@Composable
fun SettingsTitle(title: String, modifier: Modifier = Modifier) {
    Text(
        title,
        modifier.padding(start = Space.lg + Space.xs, end = Space.lg, bottom = Space.sm),
        style = MaterialTheme.typography.titleSmall,
        color = readable(MaterialTheme.colorScheme.primary, MaterialTheme.colorScheme.surface),
    )
}

/** A text field on the 16 dp gutter. */
@Composable
fun SettingsTextField(
    value: String,
    onChange: (String) -> Unit,
    label: String,
    tag: String,
    modifier: Modifier = Modifier,
    gutter: Boolean = true,
    secret: Boolean = false,
    supporting: String? = null,
    placeholder: String? = null,
) {
    OutlinedTextField(
        value, onChange,
        modifier.fillMaxWidth().let { if (gutter) it.padding(horizontal = Space.lg) else it }.testTag(tag),
        singleLine = true,
        label = { Text(label) },
        placeholder = placeholder?.let { { Text(it) } },
        supportingText = supporting?.let { { Text(it) } },
        visualTransformation = if (secret) androidx.compose.ui.text.input.PasswordVisualTransformation() else VisualTransformation.None,
    )
}

/**
 * A dialog with one text field, opened by a settings row (#881, #927): a page shows its value on the row, and the row opens this
 * to type it. The Google settings pattern the Settings pages use, so a page keeps its rhythm of rounded rows.
 */
@Composable
fun SettingsTextDialog(
    title: String,
    value: String,
    onChange: (String) -> Unit,
    label: String,
    fieldTag: String,
    confirm: String,
    confirmTag: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
    confirmEnabled: Boolean = true,
    placeholder: String? = null,
    secret: Boolean = false,
) {
    ConfirmDialog(
        title = title,
        confirm = confirm,
        confirmTag = confirmTag,
        confirmEnabled = confirmEnabled,
        onConfirm = onConfirm,
        onDismiss = onDismiss,
        content = {
            SettingsTextField(value, onChange, label, fieldTag, Modifier.padding(top = Space.md), gutter = false, secret = secret, placeholder = placeholder)
        },
    )
}

/** A page's sections (and anything else it holds) stacked with the page's gap. */
@Composable
fun SettingsSections(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Space.sm), content = content)
}

/**
 * A list item that states something rather than doing it (an account, a status, a key): the headline and the supporting text each
 * carry their own test tag, so a test (or a screen reader) reads them apart.
 */
@Composable
fun SettingsInfoRow(
    headline: String,
    tag: String,
    modifier: Modifier = Modifier,
    supporting: String? = null,
    supportingTag: String? = null,
    headlineTag: String? = null,
    leading: (@Composable () -> Unit)? = null,
    monospace: Boolean = false,
    lines: Int = 3,
    small: Boolean = false,
    /** The headline in the title type (a page's header row: the room's name, #891). */
    large: Boolean = false,
    /** A tap on the row (the You page's profile row, #878): by a tap handler, not `clickable`, which would merge the tagged texts into one node. */
    onClick: (() -> Unit)? = null,
    /** More under the supporting text (the presence line of the profile row). */
    more: (@Composable ColumnScope.() -> Unit)? = null,
    /** What ends the row (the chevron of a row that opens a page). */
    trailing: (@Composable () -> Unit)? = null,
) {
    // Not a ListItem: that one merges what is in it into a single node, and the headline and the supporting line are tagged apart.
    val colours = rowColours(false, false)
    androidx.compose.material3.Surface(modifier.fillMaxWidth().settingsRow().let { if (onClick != null) it.pointerInput(onClick) { detectTapGestures(onTap = { onClick() }) }.semantics { semanticsOnClick(null) { onClick(); true } } else it }.testTag(tag), color = colours.containerColor) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = Space.lg, vertical = Space.md),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.lg),
        ) {
            if (leading != null) androidx.compose.runtime.CompositionLocalProvider(androidx.compose.material3.LocalContentColor provides colours.leadingIconColor) { leading() }
            Column(Modifier.weight(1f)) {
                Text(
                    headline,
                    Modifier.let { if (headlineTag != null) it.testTag(headlineTag) else it },
                    maxLines = lines,
                    color = colours.headlineColor,
                    fontFamily = if (monospace) androidx.compose.ui.text.font.FontFamily.Monospace else null,
                    style = when {
                        large -> MaterialTheme.typography.titleLarge
                        small -> MaterialTheme.typography.bodySmall
                        else -> MaterialTheme.typography.bodyLarge
                    },
                )
                if (supporting != null) {
                    Text(
                        supporting,
                        Modifier.let { m -> if (supportingTag != null) m.testTag(supportingTag) else m },
                        maxLines = lines,
                        color = colours.supportingTextColor,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
                more?.invoke(this)
            }
            if (trailing != null) androidx.compose.runtime.CompositionLocalProvider(androidx.compose.material3.LocalContentColor provides colours.trailingIconColor) { trailing() }
        }
    }
}

/**
 * A choice among looks (the themes, #879) as Material 3 tiles in one rounded container of a [SettingsGroup]: `tiles` are laid
 * `columns` to a row, each given its share of the width. The container is `tag`; its radii and the tiles' are concentric.
 */
@Composable
fun SettingsTileGrid(tag: String, tiles: List<@Composable (Modifier) -> Unit>, modifier: Modifier = Modifier, columns: Int = 3) {
    androidx.compose.material3.Surface(
        modifier.fillMaxWidth().settingsRow().testTag(tag),
        color = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        Column(Modifier.padding(Space.md), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
            for (line in tiles.chunked(columns)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                    for (tile in line) tile(Modifier.weight(1f))
                    repeat(columns - line.size) { androidx.compose.foundation.layout.Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

/**
 * One tile of a [SettingsTileGrid]: a preview (`preview`, drawn in a rounded box), the label under it, and, when it is the one in use,
 * a primary outline and a check on the preview. It is a radio button of its group; its state reads On when chosen.
 */
@Composable
fun SettingsTile(
    label: String,
    tag: String,
    chosen: Boolean,
    onPick: () -> Unit,
    modifier: Modifier = Modifier,
    checkTag: String = "settings-tile-check",
    preview: @Composable androidx.compose.foundation.layout.BoxScope.() -> Unit,
) {
    androidx.compose.material3.Surface(
        modifier
            .pickable(chosen, onPick)
            .semantics { contentDescription = label }
            .testTag(tag),
        shape = androidx.compose.foundation.shape.RoundedCornerShape(Radius.card),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        border = androidx.compose.foundation.BorderStroke(2.dp, if (chosen) MaterialTheme.colorScheme.primary else androidx.compose.ui.graphics.Color.Transparent),
    ) {
        Column(Modifier.padding(Space.sm), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(Space.sm)) {
            // Concentric: the tile's 12 dp less its 8 dp padding.
            Box(Modifier.fillMaxWidth().height(48.dp).testTag("$tag-preview").clip(androidx.compose.foundation.shape.RoundedCornerShape(Radius.card - Space.sm))) {
                preview()
                if (chosen) {
                    androidx.compose.material3.Surface(
                        Modifier.align(Alignment.TopEnd).padding(Space.xs).size(20.dp).testTag(checkTag),
                        shape = androidx.compose.foundation.shape.CircleShape,
                        color = MaterialTheme.colorScheme.primary,
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_check, size = 16.dp, tint = onColour(MaterialTheme.colorScheme.primary))
                        }
                    }
                }
            }
            Text(
                label,
                style = MaterialTheme.typography.labelLarge,
                maxLines = 1,
                overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                color = MaterialTheme.colorScheme.onSurface,
            )
        }
    }
}

private fun Modifier.pickable(chosen: Boolean, onPick: () -> Unit): Modifier =
    this.selectable(selected = chosen, role = androidx.compose.ui.semantics.Role.RadioButton, onClick = onPick)
