package dev.morpheus.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import dev.morpheus.app.AppModel
import dev.morpheus.app.Share
import dev.morpheus.app.ShareInbox
import dev.morpheus.app.ShareSend
import dev.morpheus.app.ShareSendState
import dev.morpheus.app.ShareTargetPick

/**
 * Where to send what another app shared (#340, #786, #858): the quick switcher, listing only channels and DMs.
 * A tap picks one chat and opens it with the shared text in its box and the files as tiles (the chat takes it, see
 * `ShareInbox.consume`); nothing is sent until the person sends it. A long press starts picking several (Material 3
 * list selection: checkboxes, the count, Next), and Next shows the shared content with an optional message and Send,
 * which sends to every picked chat in turn, says where it is and names any chat that did not get it.
 */
@Composable
fun ShareScreen(model: AppModel, share: Share) {
    // The picks by id, with the names they show; kept while the search changes (#858).
    var picked by remember { mutableStateOf<Map<String, String>>(emptyMap()) }
    var composing by remember { mutableStateOf(false) }
    if (composing) {
        ShareCompose(model, share, picked.map { (id, name) -> ShareTargetPick(id, name) }) { composing = false }
    } else {
        Box(Modifier.fillMaxSize().testTag("share-screen")) {
            QuickFind(
                model,
                share = true,
                picked = picked,
                onTogglePick = { hit -> picked = if (picked.containsKey(hit.id)) picked - hit.id else picked + (hit.id to hit.label) },
                onClearPicks = { picked = emptyMap() },
                onNext = {
                    // One chat is today's flow: it opens with the share in its box. Several get the preview and Send.
                    if (picked.size == 1) ShareInbox.pick(model, picked.keys.first()) else if (picked.isNotEmpty()) composing = true
                },
            )
        }
    }
}

/** The send to several (#858): what was shared (the text can be changed), each chat's progress, and the summary. */
@Composable
private fun ShareCompose(model: AppModel, share: Share, targets: List<ShareTargetPick>, leave: () -> Unit) {
    var message by remember { mutableStateOf(share.text.orEmpty()) }
    var sender by remember { mutableStateOf<ShareSend?>(null) }
    val now = sender
    val rows = if (now == null) emptyList() else now.rows.collectAsState().value
    val summary = if (now == null) null else now.summary.collectAsState().value
    val sending = now != null && now.sending.collectAsState().value
    // Back leaves the preview for the picks; while it sends, back waits so the summary is not lost.
    BackHandler { if (!sending) leave() }
    val state = rememberLazyListState()
    SurfaceColumn(Modifier.fillMaxSize().statusBarsPadding().imePadding().testTag("share-compose"), color = MaterialTheme.colorScheme.background) {
        // No title bar (#896): the page opens on its content, and its name is the first section header inside it.
        SmallHeading(t("Send to %{count} chats", "count" to targets.size.toString()), Modifier.padding(horizontal = Space.lg, vertical = Space.sm))
        // The composer's own style (#785): a filled pill in the composer's fill, no outline, no square corners.
        val scheme = MaterialTheme.colorScheme
        val ink = ComposerColours.text(scheme)
        val hint = ComposerColours.hint(scheme)
        Box(Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.sm).clip(RoundedCornerShape(Radius.pill)).semantics { cornerDp = Radius.pill.value }.testTag("share-compose-field")) {
        androidx.compose.material3.TextField(
            message,
            { message = it },
            Modifier.fillMaxWidth().testTag("share-compose-text"),
            enabled = sender == null,
            label = { Text(t("Message")) },
            minLines = 2,
            shape = RoundedCornerShape(Radius.pill),
            colors = androidx.compose.material3.TextFieldDefaults.colors(
                focusedContainerColor = ComposerColours.fill(scheme), unfocusedContainerColor = ComposerColours.fill(scheme), disabledContainerColor = ComposerColours.fill(scheme),
                focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent, disabledIndicatorColor = Color.Transparent,
                focusedTextColor = ink, unfocusedTextColor = ink, disabledTextColor = ink, cursorColor = scheme.primary,
                focusedLabelColor = hint, unfocusedLabelColor = hint, disabledLabelColor = hint,
            ),
        )
        }
        // The files go with it to every chat.
        for (file in share.files) {
            ListRow(file.name, "share-compose-file-${file.name}", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_attach_file) })
        }
        if (rows.isNotEmpty()) {
            LazyColumn(Modifier.stretch(state).weight(1f).fillMaxWidth().testTag("share-progress-list"), state = state) {
                items(rows, key = { it.target.id }) { row ->
                    val word = when (row.state) {
                        ShareSendState.WAITING -> t("Waiting")
                        ShareSendState.SENDING -> t("Sending")
                        ShareSendState.SENT -> t("Sent")
                        ShareSendState.FAILED -> t("Not sent")
                    }
                    ListRow(
                        row.target.name, "share-progress-${row.target.name}",
                        supporting = row.error ?: word,
                        modifier = Modifier.semantics { stateDescription = word },
                    )
                }
            }
        } else {
            Box(Modifier.weight(1f))
        }
        summary?.let {
            Text(
                it,
                Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.sm).testTag("share-summary"),
                color = MaterialTheme.colorScheme.onBackground,
                style = MaterialTheme.typography.bodyLarge,
            )
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.sm)) {
            if (summary != null) {
                Button({ ShareInbox.cancel() }, Modifier.testTag("share-done")) { Text(t("Done")) }
            } else if (sender == null) {
                Button(
                    {
                        val started = ShareSend(model.morpheus, targets, message.ifBlank { null }, share.files).also { it.start() }
                        sender = started
                    },
                    Modifier.testTag("share-send"),
                ) { Text(t("Send")) }
            }
        }
    }
}
