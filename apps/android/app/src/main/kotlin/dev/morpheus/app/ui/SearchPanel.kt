package dev.morpheus.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import dev.morpheus.app.RoomModel
import uniffi.morpheus_ffi.HitItem

/**
 * Search this room's messages (#891): the Material 3 search field rests at the bottom of the screen, near the thumb, over a
 * result for each match — the sender's picture, who and when, and the message with the match marked. The results fill upward
 * from the bottom; there is no title bar (the page opens on its content, and the system back closes it). Nothing found and the
 * search still looking each say so in place: the shared empty state, and skeleton rows of a result row's own size while it looks.
 */
@Composable
fun SearchPanel(model: RoomModel, onPick: (String) -> Unit) {
    var query by remember { mutableStateOf("") }
    var hits by remember { mutableStateOf<List<HitItem>?>(null) }
    // The field, the hint and the empty state are the core's definition (#963); the results are its slot.
    val def = rememberScreen("search")
    val input = def.part("search-field").row("search-input")
    val hint = def.part("search-hint").row("search-hint")
    val none = def.part("search-results").row("search-none")
    BackHandler { onPick("") }
    LaunchedEffect(query) {
        if (query.isBlank()) {
            hits = null
            return@LaunchedEffect
        }
        hits = null
        kotlinx.coroutines.delay(if (dev.morpheus.app.AppState.searchDelayMs > 0) dev.morpheus.app.AppState.searchDelayMs else 250)
        hits = model.search(query)
    }
    // No title bar: the page opens on its content, and the system back closes it (#896, #891).
    // The chip that opened it brings the field the person came for into focus and raises the keyboard at once (#912): there is
    // nothing to tap first, and the field is at the bottom where the keyboard leaves it.
    val focus = remember { androidx.compose.ui.focus.FocusRequester() }
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val view = androidx.compose.ui.platform.LocalView.current
    LaunchedEffect(Unit) {
        androidx.compose.runtime.withFrameNanos { }
        runCatching { focus.requestFocus() }
        kotlinx.coroutines.delay(120)
        keyboard?.show()
        androidx.core.view.ViewCompat.getWindowInsetsController(view)?.show(androidx.core.view.WindowInsetsCompat.Type.ime())
    }
    ScreenScaffold("search-panel", {}) { inner ->
        Column(Modifier.fillMaxSize().padding(inner)) {
            // The results fill upward from the bottom of the space above the field; a short list rests at the foot, a long one scrolls.
            Box(Modifier.weight(1f).fillMaxWidth()) {
                val found = hits
                val resultsList = androidx.compose.foundation.lazy.rememberLazyListState()
                when {
                    query.isBlank() -> Unit
                    found == null -> Column(
                        Modifier.fillMaxSize().fillMaxWidth(),
                        verticalArrangement = Arrangement.Bottom,
                    ) { SearchSkeleton() }
                    found.isEmpty() -> EmptyState(
                        iconRes(none.icon) ?: dev.morpheus.app.R.drawable.ic_ms_search,
                        none.label,
                        none.supporting.orEmpty(),
                        tag = none.id,
                    )
                    else -> BottomFirstList("search-results", resultsList, spacing = 0.dp) {
                        items(found, key = { it.eventId }) { hit ->
                            Box(Modifier.animateItem()) { SearchHit(hit, query, onPick) }
                        }
                    }
                }
            }
            // The search field at the very bottom, where the thumb is (#891).
            if (query.isBlank()) {
                Text(
                    hint.label,
                    Modifier.padding(horizontal = Space.lg, vertical = Space.sm).testTag(hint.id),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            SearchField(
                query, { query = it }, input.label, input.id,
                Modifier.padding(horizontal = Space.sm, vertical = Space.sm),
                focus = focus,
            )
        }
    }
}

/** One match: the sender's picture, who and when over it, and the message with the match marked (a tap goes to it). */
@Composable
private fun SearchHit(hit: HitItem, query: String, onPick: (String) -> Unit) {
    ListRow(
        excerpt(hit.body, query),
        "search-hit",
        overline = hit.sender + "  ·  " + hit.`when`,
        highlight = query,
        leading = { Avatar(null, hit.sender, Size.avatar) },
        onClick = { if (hit.eventId.isNotEmpty()) onPick(hit.eventId) },
    )
}

/**
 * The words of `body` around its first match, so a long message still shows the match (a match further in would be cut off):
 * a character of the body before and after, with `…` where the body was cut.
 */
private fun excerpt(body: String, query: String, width: Int = 80): String {
    val word = query.trim()
    val at = if (word.isEmpty()) -1 else body.indexOf(word, ignoreCase = true)
    if (at < 0 || body.length <= width) return body
    val start = (at - width / 3).coerceIn(0, (body.length - width).coerceAtLeast(0))
    val end = (start + width).coerceAtMost(body.length)
    return (if (start > 0) "…" else "") + body.substring(start, end) + (if (end < body.length) "…" else "")
}

/** A result row's place while the search looks: the Material 3 list item with the same slots and so the same size, in grey. */
@Composable
private fun SearchSkeleton() {
    Column(Modifier.fillMaxWidth().testTag("search-skeleton")) {
        repeat(5) {
            androidx.compose.material3.ListItem(
                headlineContent = { SkeletonBar(180.dp, 16.dp) },
                modifier = Modifier.fillMaxWidth().testTag("search-skeleton-row"),
                overlineContent = { SkeletonBar(120.dp, 12.dp) },
                leadingContent = { SkeletonBar(Size.avatar, Size.avatar, round = true) },
                colors = androidx.compose.material3.ListItemDefaults.colors(containerColor = androidx.compose.ui.graphics.Color.Transparent),
            )
        }
    }
}
