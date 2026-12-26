package dev.morpheus.app.ui

import androidx.compose.material3.Surface
import androidx.compose.material3.MaterialTheme
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.morpheus.app.RoomModel
import dev.morpheus.app.openLink
import uniffi.morpheus_ffi.MessageBody

private const val LINK = LINK_TAG
private const val SPOILER = "spoiler"

/** A message's text with its links drawn as links: a tap on one opens it, a tap elsewhere offers the message's actions. */
@Composable
fun LinkedText(
    body: MessageBody,
    edited: Boolean,
    sending: Boolean = false,
    sendState: String = "",
    maxLines: Int = Int.MAX_VALUE,
    lines: List<uniffi.morpheus_ffi.RichLine> = emptyList(),
    color: androidx.compose.ui.graphics.Color = androidx.compose.ui.graphics.Color.Unspecified,
    // The fill the text sits on (a chat bubble, #894): when given, every ink here reads on it.
    onFill: androidx.compose.ui.graphics.Color? = null,
    italic: Boolean = false,
    onLayout: ((TextLayoutResult?) -> Unit)? = null,
) {
    val context = LocalContext.current
    val scheme = MaterialTheme.colorScheme
    val labelSmallSize = MaterialTheme.typography.labelSmall.fontSize
    val muted = onFill?.let { readable(scheme.onSurfaceVariant, it) } ?: scheme.onSurfaceVariant
    val raised = if (onFill != null) scheme.surfaceContainerHighest else scheme.surfaceContainerHigh
    val accent = onFill?.let { readable(scheme.primary, it) } ?: scheme.primary
    val rich = remember(lines, scheme, labelSmallSize, onFill) { if (lines.isEmpty()) null else richOf(lines, muted, raised, accent, muted, faintSize = labelSmallSize) }
    val segments = when (body) {
        is MessageBody.Text -> body.segments
        is MessageBody.Notice -> body.segments
        is MessageBody.Emote -> body.segments
        else -> emptyList()
    }
    var revealedSpoilers by androidx.compose.runtime.saveable.rememberSaveable(body.hashCode()) { mutableStateOf(setOf<Int>()) }
    val editedStyle = SpanStyle(color = muted.copy(alpha = 0.75f), fontSize = labelSmallSize)
    val text = rich?.text ?: remember(body, edited, revealedSpoilers) {
        buildAnnotatedString {
            var idx = 0
            for (segment in segments) {
                if (segment.spoiler) {
                    val revealed = idx in revealedSpoilers
                    pushStringAnnotation(SPOILER, idx.toString())
                    if (!revealed) {
                        withStyle(SpanStyle(background = raised, color = raised)) { append(segment.text) }
                    } else {
                        withStyle(SpanStyle(background = raised.copy(alpha = 0.5f))) { append(segment.text) }
                    }
                    pop()
                } else if (segment.url != null) {
                    pushStringAnnotation(LINK, segment.url!!)
                    withStyle(SpanStyle(color = accent, textDecoration = TextDecoration.Underline)) { append(segment.text) }
                    pop()
                } else {
                    append(segment.text)
                }
                idx++
            }
            if (edited) {
                append("  ")
                withStyle(editedStyle) { append(t("(edited)")) }
            }
        }
    }
    val linked = if (rich != null) text.getStringAnnotations(LINK, 0, text.length).isNotEmpty() else segments.any { it.url != null || it.spoiler }
    val baseStyle = MaterialTheme.typography.bodyLarge.copy(
        color = when {
            color != androidx.compose.ui.graphics.Color.Unspecified -> color
            onFill != null -> onFill
            else -> androidx.compose.ui.graphics.Color.Unspecified
        },
        fontStyle = if (italic) FontStyle.Italic else null,
        // A line height of 24 sp leaves leading under the last line that the eye reads as air below the words: the
        // reaction pills hug the text (#920), so the last line keeps only the font's own descent below its glyphs.
        lineHeightStyle = LineHeightStyle(alignment = LineHeightStyle.Alignment.Center, trim = LineHeightStyle.Trim.LastLineBottom),
    )
    var layout by remember(text) { mutableStateOf<TextLayoutResult?>(null) }
    if (!linked) {
        Text(text, Modifier.blockBackdrop(text, { layout }, raised, muted).semantics { if (sending) stateDescription = "sending"; if (sendState.isNotEmpty()) this.sendState = sendState }.testTag("msg-body"), inlineContent = rich?.inline ?: emptyMap(), onTextLayout = { layout = it; onLayout?.invoke(it) }, style = baseStyle, maxLines = maxLines, overflow = TextOverflow.Ellipsis)
        return
    }
    Text(
        text,
        Modifier
            .blockBackdrop(text, { layout }, raised, muted)
            .pointerInput(text) {
                // Only a tap that lands on a link or spoiler is this text's: anything else is left for the message (a double tap, a long press).
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val offset = layout?.getOffsetForPosition(down.position)
                    val spoiler = offset?.let { text.getStringAnnotations(SPOILER, it, it).firstOrNull() }
                    if (spoiler != null) {
                        val up = waitForUpOrCancellation()
                        if (up != null && up.uptimeMillis - down.uptimeMillis < viewConfiguration.longPressTimeoutMillis) {
                            up.consume()
                            val idx = spoiler.item.toIntOrNull()
                            if (idx != null) {
                                revealedSpoilers = if (idx in revealedSpoilers) revealedSpoilers - idx else revealedSpoilers + idx
                            }
                        }
                        return@awaitEachGesture
                    }
                    val link = offset?.let { text.getStringAnnotations(LINK, it, it).firstOrNull() } ?: return@awaitEachGesture
                    val up = waitForUpOrCancellation()
                    // Held longer than a tap: that is the message's long press, not a link followed.
                    if (up != null && up.uptimeMillis - down.uptimeMillis < viewConfiguration.longPressTimeoutMillis) {
                        up.consume()
                        context.openLink(link.item)
                    }
                }
            }
            .semantics { if (sending) stateDescription = "sending"; if (sendState.isNotEmpty()) this.sendState = sendState }
            .testTag("msg-body"),
        inlineContent = rich?.inline ?: emptyMap(),
        onTextLayout = { layout = it; onLayout?.invoke(it) },
        style = baseStyle,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )
}

/** The card under a message with a link: site, title, description and picture; a tap opens the page. */
@Composable
fun PreviewCardView(model: RoomModel, url: String, eventId: String, show: Boolean = true) {
    val context = LocalContext.current
    // A card this run already fetched is drawn at once: a chat the swipe composes again never grows it under the finger (#852).
    val card by produceState<uniffi.morpheus_ffi.PreviewCard?>(model.cachedPreview(url), url) { if (!model.knownPreview(url)) value = model.preview(url) }
    val shown = card ?: return
    // The picture is drawn at once too when this run has drawn it before, not grown in under the finger (#852).
    val image = shown.image
    val imageCached = remember(image?.key()) { image?.let { Images.memory(it.key(), 600, 400) } != null }
    val bitmap by produceState<ImageBitmap?>(image?.let { Images.memory(it.key(), 600, 400) }, image?.key()) {
        if (image != null && value == null) value = Images.load(image, 600, 400)
    }
    // Held back (#904): fetched and kept for the next time the row is drawn, nothing on screen.
    if (!show) return
    Surface(
        Modifier
            .padding(top = 8.dp)
            .widthIn(max = 320.dp)
            .testTag("preview-card"),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        shape = RoundedCornerShape(Radius.chip),
    ) {
    Column(
        Modifier
            .pointerInput(url) { detectTapGestures { context.openLink(url) } }
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row {
            Text(shown.site ?: "", Modifier.weight(1f), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall, maxLines = 1)
            GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_close, Modifier.pointerInput(eventId) { detectTapGestures { model.dismissPreview(eventId) } }.semantics { contentDescription = t("Dismiss preview") }.testTag("preview-dismiss"), size = 20.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        shown.title?.let { Text(it, Modifier.testTag("preview-title"), color = MaterialTheme.colorScheme.primary, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge) }
        shown.description?.let { Text(it, Modifier.testTag("preview-description"), style = MaterialTheme.typography.bodyMedium, maxLines = 3, overflow = TextOverflow.Ellipsis) }
        bitmap?.let {
            androidx.compose.foundation.Image(it, null, Modifier.fillMaxWidth().padding(top = 4.dp).fadeInOnArrival(imageCached).testTag("preview-image"), contentScale = androidx.compose.ui.layout.ContentScale.FillWidth)
        }
    }
    }
}
