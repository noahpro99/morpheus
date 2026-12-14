package dev.morpheus.app.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import dev.morpheus.app.R
import uniffi.morpheus_ffi.Morpheus
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/** The seed a picker that has no colour yet starts from: the app's own blue, so the wheel and the preview are never empty. */
private const val DEFAULT_SEED = "2a4d8f"

/** The seed colours offered as chips (#903): a few hues the theme generator makes a good scheme from. */
private val PRESET_COLOURS = listOf("2a4d8f", "7c3aed", "23a559", "e5484d", "f0b232", "14b8a6")

/**
 * The custom colour of Settings > Appearance as a Material 3 colour wheel (#903): a hue/saturation wheel with a thumb dragged by a
 * finger, a brightness slider under it, a big preview of the scheme the colour makes (with its primary, secondary, tertiary and
 * surface swatches), preset and recently used seed colours as chips, and a hex field behind an "Enter hex" row (a dialog, #881).
 * The sums are `view_model::theme` (through ffi), the desktop's.
 */
@Composable
fun ColourPicker(morpheus: Morpheus, text: String, onText: (String) -> Unit, label: String, refreshKey: Int = 0) {
    val parsed = remember(text) { uniffi.morpheus_ffi.colourHsv(text) }
    val fallback = remember { uniffi.morpheus_ffi.colourHsv(DEFAULT_SEED)!! }
    val current = parsed ?: fallback
    val seed = if (parsed != null) text.trim().trimStart('#').lowercase() else DEFAULT_SEED
    val (h, s, v) = Triple(current.h, current.s, current.v)
    val preview = remember(seed) { uniffi.morpheus_ffi.themePreview(seed) }
    var seen by remember { mutableIntStateOf(0) }
    val recent = remember(seen, refreshKey) { morpheus.recentColours() }
    var hexOpen by remember { mutableStateOf(false) }
    Column(Modifier.padding(horizontal = Space.lg), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
        if (preview != null) ThemePreviewCard(preview)
        ColourWheel(h, s, v) { hue, saturation -> onText(uniffi.morpheus_ffi.colourFromHsv(hue, saturation, v)) }
        Column(Modifier.fillMaxWidth()) {
            Text(t("Brightness"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            Slider(
                v.coerceIn(0f, 1f),
                { onText(uniffi.morpheus_ffi.colourFromHsv(h, s, it)) },
                Modifier.fillMaxWidth().testTag("colour-brightness").semantics { contentDescription = t("Brightness") },
                valueRange = 0f..1f,
            )
        }
        Text(t("Preset colours"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        ColourChips(PRESET_COLOURS, seed, "colour-preset", onText)
        if (recent.isNotEmpty()) {
            Text(t("Recent colours"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            ColourChips(recent, seed, "recent-colour", onText)
        }
        // The colour in use, then the hex field behind a row (#881), at the foot of the picker near the Apply button.
        Text(label, Modifier.testTag("custom-colour-label"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        ListRow(t("Enter hex"), "colour-hex-row", supporting = "#$seed", leading = { GlyphIcon(R.drawable.ic_ms_palette) }, onClick = { hexOpen = true })
    }
    if (hexOpen) HexColourDialog(seed, { onText(it); seen++; hexOpen = false }, { hexOpen = false })
}

/** The hex field, in a dialog of its own: a settings row is the way in (#881). A typo cannot be used. */
@Composable
private fun HexColourDialog(seed: String, onUse: (String) -> Unit, onClose: () -> Unit) {
    var typed by remember { mutableStateOf("#$seed") }
    val valid = remember(typed) { uniffi.morpheus_ffi.colourHsv(typed) != null }
    ConfirmDialog(
        title = t("Enter hex"),
        confirm = t("Use"),
        confirmTag = "colour-hex-set",
        confirmEnabled = valid,
        onConfirm = { if (valid) onUse(typed) },
        dismiss = t("Close"),
        onDismiss = onClose,
        content = {
            SettingsTextField(typed, { typed = it }, t("Custom colour"), "colour-input", Modifier.padding(top = Space.md), gutter = false, placeholder = "#2a4d8f")
        },
    )
}

/**
 * The wheel: hue around it, saturation from the white middle out to the rim (a sweep and a radial gradient), with the thumb where
 * the colour sits. A finger anywhere on it picks that colour while it drags, with a haptic tick at each 30°.
 */
@Composable
private fun ColourWheel(h: Float, s: Float, v: Float, onPick: (Float, Float) -> Unit) {
    val view = LocalView.current
    val latestPick by rememberUpdatedState(onPick)
    val lastTick = remember { intArrayOf(-1) }
    val ring = remember { List(13) { i -> opaqueColour(java.lang.Long.parseLong(uniffi.morpheus_ffi.colourFromHsv(i * 30f, 1f, 1f), 16).toUInt()) } }
    // Hue 0's own colour: the wheel's sweep starts and ends there, and the join is painted in it (see the drawing below).
    val wheelRed = remember { opaqueColour(java.lang.Long.parseLong(uniffi.morpheus_ffi.colourFromHsv(0f, 1f, 1f), 16).toUInt()) }
    val thumb = opaqueColour(java.lang.Long.parseLong(uniffi.morpheus_ffi.colourFromHsv(h, s, v), 16).toUInt())
    val ringColour = MaterialTheme.colorScheme.surface
    val wheelLabel = t("Colour wheel")
    val state = "${t("Hue")} ${h.roundToInt()}°, ${t("Saturation")} ${(s * 100).roundToInt()}%"
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        Canvas(
            Modifier.size(240.dp)
                .testTag("colour-wheel")
                .semantics {
                    contentDescription = wheelLabel
                    stateDescription = state
                }
                .pointerInput(Unit) {
                    awaitEachGesture {
                        val down = awaitFirstDown()
                        down.consume()
                        var last = down
                        fun pick(at: Offset) {
                            val radius = minOf(size.width, size.height) / 2f
                            val dx = at.x - size.width / 2f
                            val dy = at.y - size.height / 2f
                            val saturation = (sqrt(dx * dx + dy * dy) / radius).coerceIn(0f, 1f)
                            var hue = Math.toDegrees(atan2(dy.toDouble(), dx.toDouble())).toFloat()
                            if (hue < 0f) hue += 360f
                            val tick = (hue / 30f).toInt()
                            if (lastTick[0] != -1 && lastTick[0] != tick) Haptics.tick(view)
                            lastTick[0] = tick
                            latestPick(hue, saturation)
                        }
                        pick(down.position)
                        while (last.pressed) {
                            val event = awaitPointerEvent()
                            last = event.changes.firstOrNull { it.id == down.id } ?: break
                            if (last.pressed) {
                                last.consume()
                                pick(last.position)
                            }
                        }
                    }
                },
        ) {
            val radius = size.minDimension / 2f
            drawCircle(brush = Brush.sweepGradient(ring), radius = radius)
            // The sweep starts and ends on the ray to the right (hue 0). Skia joins its two ends with a one-pixel line of the wrong
            // colour there. That ray is red on both sides (the hue barely moves across the join), so its wedge is painted in that red
            // under the light of the middle: the seam cannot show.
            drawArc(color = wheelRed, startAngle = -1.5f, sweepAngle = 3f, useCenter = true)
            drawCircle(brush = Brush.radialGradient(listOf(Identity.MediaLight, Identity.MediaLight.copy(alpha = 0f)), radius = radius), radius = radius)
            val angle = Math.toRadians(h.toDouble())
            val at = Offset((size.width / 2f + cos(angle).toFloat() * s * radius), (size.height / 2f + sin(angle).toFloat() * s * radius))
            val thumbRadius = 8.dp.toPx()
            drawCircle(color = ringColour, radius = thumbRadius + 4.dp.toPx(), center = at, style = Stroke(width = 4.dp.toPx()))
            drawCircle(color = thumb, radius = thumbRadius, center = at)
        }
    }
}

/** A row of Material 3 filter chips, each a seed colour with its own swatch: the preset seeds, or the colours used lately. They wrap onto
 * as many lines as they need (`FlowRow`): no chip is ever cut off at the sheet's edge. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ColourChips(colours: List<String>, selected: String, tagPrefix: String, onPick: (String) -> Unit) {
    FlowRow(
        Modifier.fillMaxWidth().testTag("$tagPrefix-colours"),
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
        verticalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        colours.forEach { hex ->
            FilterChip(
                selected = hex.equals(selected, ignoreCase = true),
                onClick = { onPick(hex) },
                label = { Text("#$hex", style = MaterialTheme.typography.labelLarge) },
                leadingIcon = { Surface(Modifier.size(20.dp).clip(CircleShape), color = swatch(java.lang.Long.parseLong(hex, 16).toUInt())) {} },
                modifier = Modifier.testTag("$tagPrefix-$hex"),
            )
        }
    }
}

private fun swatch(rgb: UInt) = opaqueColour(rgb)

/** A big chat in the theme the colour makes, with the generated scheme's primary, secondary, tertiary and surface swatches under it. */
@Composable
private fun ThemePreviewCard(p: uniffi.morpheus_ffi.ThemePreview) {
    val colour = { c: UInt -> swatch(c) }
    val chat = "#" + String.format("%06x", p.chat.toInt() and 0xFFFFFF)
    Column(Modifier.fillMaxWidth().testTag("theme-preview").semantics { stateDescription = chat }) {
        Row(Modifier.fillMaxWidth().height(120.dp).clip(RoundedCornerShape(Radius.lg))) {
            Surface(Modifier.width(16.dp).height(120.dp), color = colour(p.rail)) {}
            Surface(Modifier.width(80.dp).height(120.dp), color = colour(p.sidebar)) {
                Column(Modifier.fillMaxSize().padding(Space.sm), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
                    Text("# general", color = colour(p.text), style = MaterialTheme.typography.labelSmall, maxLines = 1)
                    Text("# random", color = colour(p.muted), style = MaterialTheme.typography.labelSmall, maxLines = 1)
                }
            }
            Surface(Modifier.weight(1f).height(120.dp), color = colour(p.chat)) {
                Column(Modifier.fillMaxSize().padding(Space.sm), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                    Text(t("Hello there"), color = colour(p.text), style = MaterialTheme.typography.bodySmall, maxLines = 1)
                    Text(t("A quieter line"), color = colour(p.muted), style = MaterialTheme.typography.bodySmall, maxLines = 1)
                    Surface(Modifier.clip(RoundedCornerShape(Radius.card)), color = colour(p.accentSolid)) {
                        Text(t("Send"), modifier = Modifier.padding(horizontal = Space.md, vertical = Space.xs), color = colour(uniffi.morpheus_ffi.onColour(p.accentSolid)), style = MaterialTheme.typography.labelSmall)
                    }
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(top = Space.sm), horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
            SchemeSwatch("preview-primary", "Primary", p.primary, Modifier.weight(1f))
            SchemeSwatch("preview-secondary", "Secondary", p.secondary, Modifier.weight(1f))
            SchemeSwatch("preview-tertiary", "Tertiary", p.tertiary, Modifier.weight(1f))
            SchemeSwatch("preview-surface", "Surface", p.surface, Modifier.weight(1f))
        }
    }
}

@Composable
private fun SchemeSwatch(tag: String, role: String, rgb: UInt, modifier: Modifier = Modifier) {
    Box(modifier.height(32.dp), contentAlignment = Alignment.Center) {
        Surface(
            Modifier.size(24.dp).clip(CircleShape).testTag(tag).semantics { contentDescription = role; stateDescription = "#" + String.format("%06x", rgb.toInt() and 0xFFFFFF) },
            color = swatch(rgb),
        ) {}
    }
}
