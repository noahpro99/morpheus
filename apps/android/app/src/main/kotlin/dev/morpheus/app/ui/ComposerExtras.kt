package dev.morpheus.app.ui

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Surface
import androidx.compose.material3.MaterialTheme
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.grid.items as gridItems
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import kotlinx.coroutines.launch
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.morpheus.app.RoomModel
import uniffi.morpheus_ffi.CustomEmojiSection
import uniffi.morpheus_ffi.EmojiSection
import uniffi.morpheus_ffi.MediaHandle
import uniffi.morpheus_ffi.SuggestionItem
import uniffi.morpheus_ffi.SuggestionKind

/** What the word being typed could become: people after @, emoji after a colon. */
@Composable
fun SuggestionStrip(items: List<SuggestionItem>, onPick: (SuggestionItem) -> Unit) {
    if (items.isEmpty()) return
    SurfaceColumn(Modifier.fillMaxWidth().testTag("suggestions"), color = MaterialTheme.colorScheme.surfaceContainerHigh, fill = false) {
    LazyRow(
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        items(items, key = { it.kind.name + it.label + it.detail }) { item ->
            Surface(onClick = { onPick(item) }, modifier = Modifier, color = Color.Transparent) {
            Row(
                Modifier
                    .padding(horizontal = 12.dp, vertical = 12.dp)
                    .testTag("suggestion-${item.label}"),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                when (item.kind) {
                    SuggestionKind.EMOJI -> {
                        Text(item.label, style = MaterialTheme.typography.titleLarge)
                        Text(item.detail.orEmpty(), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    }
                    SuggestionKind.CUSTOM -> {
                        item.media?.let { CustomEmojiImage(it, 28) }
                        Text(":${item.label}:", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    }
                    SuggestionKind.MEMBER -> Text("@${item.label}", style = MaterialTheme.typography.bodyLarge)
                }
            }
            }
        }
    }
    }
}

@Composable
fun CustomEmojiImage(media: MediaHandle, size: Int) {
    val bitmap by produceState<ImageBitmap?>(null, media.key()) { value = Images.load(media, size * 3, size * 3) }
    Box(Modifier.size(size.dp)) {
        bitmap?.let { Image(it, null, Modifier.size(size.dp)) }
    }
}

/** The emoji panel: a search box, every category, and the custom emoji in reach. */
@Composable
fun EmojiPanel(model: RoomModel, height: androidx.compose.ui.unit.Dp, onBackspace: () -> Unit, onPick: (String) -> Unit) {
    var query by remember { mutableStateOf("") }
    var panel by remember { mutableStateOf<uniffi.morpheus_ffi.EmojiPanelInfo?>(null) }
    val sections = panel?.sections.orEmpty()
    var custom by remember { mutableStateOf<List<CustomEmojiSection>>(emptyList()) }
    LaunchedEffect(query) {
        panel = model.emojiPanel(query)
        custom = model.customEmoji(query)
    }
    SurfaceColumn(Modifier.fillMaxWidth().height(height).testTag("emoji-panel"), color = MaterialTheme.colorScheme.surface) {
        Row(Modifier.fillMaxWidth().padding(8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SearchField(query, { query = it }, t("Search emoji"), "emoji-search", Modifier.weight(1f))
            BackspaceKey(onBackspace)
        }
        // The skin tone: a raised hand in each, the chosen one marked; kept on this device.
        panel?.let { shown ->
            LazyRow(Modifier.fillMaxWidth().padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                items(shown.tones, key = { it.number.toInt() }) { tone ->
                    val chosen = tone.number == shown.tone
                    androidx.compose.material3.FilledTonalIconToggleButton(
                        chosen, { model.setEmojiTone(tone.number); panel = model.emojiPanel(query) },
                        Modifier.size(44.dp).semantics { stateDescription = if (chosen) "selected" else "" }.testTag("emoji-tone-${tone.number}"),
                        colors = androidx.compose.material3.IconButtonDefaults.filledTonalIconToggleButtonColors(containerColor = Color.Transparent),
                    ) { Text(tone.hand, style = MaterialTheme.typography.titleLarge) }
                }
            }
        }
        val emojiGrid = androidx.compose.foundation.lazy.grid.rememberLazyGridState()
        LazyVerticalGrid(GridCells.Adaptive(44.dp), Modifier.stretch(emojiGrid).fillMaxWidth().testTag("emoji-grid"), state = emojiGrid) {
            for (pack in custom) {
                item(span = { GridItemSpan(maxLineSpan) }) {
                    Text(pack.name, Modifier.padding(8.dp), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                }
                gridItems(pack.emotes, key = { "c-" + pack.name + it.shortcode }) { emote ->
                    Surface(onClick = { onPick(":${emote.shortcode}:") }, modifier = Modifier.size(44.dp).testTag("custom-${emote.shortcode}"), color = Color.Transparent) {
                        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CustomEmojiImage(emote.media, 32) }
                    }
                }
            }
            for (section in sections) {
                item(span = { GridItemSpan(maxLineSpan) }) {
                    Text(section.heading, Modifier.padding(8.dp).testTag("emoji-section-${section.heading}"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                }
                gridItems(section.cells, key = { section.heading + it }) { glyph ->
                    Surface(onClick = { model.noteEmojiUsed(glyph); onPick(glyph) }, modifier = Modifier.size(44.dp).testTag("emoji-$glyph"), color = Color.Transparent) {
                        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Text(glyph, style = MaterialTheme.typography.headlineSmall) }
                    }
                }
            }
        }
    }
}

/** The panel's backspace: a press deletes the emoji (the whole grapheme) before the cursor, and holding it repeats (#890). */
@Composable
private fun BackspaceKey(onBackspace: () -> Unit) {
    val latest by androidx.compose.runtime.rememberUpdatedState(onBackspace)
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val view = androidx.compose.ui.platform.LocalView.current
    Surface(
        Modifier
            .size(Size.target)
            .pointerInput(Unit) {
                detectTapGestures(onPress = {
                    latest()
                    val repeat = scope.launch {
                        kotlinx.coroutines.delay(400)
                        while (true) { latest(); kotlinx.coroutines.delay(50) }
                    }
                    tryAwaitRelease()
                    repeat.cancel()
                })
            }
            .semantics(mergeDescendants = true) {
                role = androidx.compose.ui.semantics.Role.Button
                contentDescription = t("Backspace")
                onClick { latest(); true }
            }
            .testTag("emoji-backspace"),
        shape = CircleShape,
        color = Color.Transparent,
    ) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_backspace, size = 24.dp) }
    }
}
