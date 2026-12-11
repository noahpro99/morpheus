package dev.morpheus.app

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import androidx.core.content.IntentCompat
import androidx.lifecycle.viewModelScope
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What another app shared with Morpheus (ACTION_SEND, ACTION_SEND_MULTIPLE): text, a link, and files kept in the cache until they are sent. */
class Share(val text: String?, val files: List<SharedFile>)

class SharedFile(val name: String, val mime: String, val file: File)

/**
 * A share that came in and has not been sent or cancelled. It lives outside the screens: a share that comes in
 * before the session is back (or before signing in) waits here, and the share screen shows when the app is signed in (#340).
 */
object ShareInbox {
    private val _pending = MutableStateFlow<Share?>(null)
    val pending: StateFlow<Share?> = _pending.asStateFlow()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var counter = 0

    /** Take what an intent shares, if it is a share. The files are copied at once: the permission to read them goes with the intent. */
    fun receive(context: Context, intent: Intent?) {
        if (intent == null) return
        if (intent.action != Intent.ACTION_SEND && intent.action != Intent.ACTION_SEND_MULTIPLE) return
        val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()?.takeIf { it.isNotBlank() }
        val uris = ArrayList<Uri>()
        if (intent.action == Intent.ACTION_SEND) IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)?.let { uris.add(it) }
        else IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)?.let { uris.addAll(it) }
        val type = intent.type
        // A one-time delivery: a recreated activity gets the same intent again.
        intent.action = null
        if (text == null && uris.isEmpty()) return
        if (uris.isEmpty()) {
            _pending.value = Share(text, emptyList())
            return
        }
        val app = context.applicationContext
        scope.launch {
            val dir = File(app.cacheDir, "share").apply { mkdirs() }
            val files = uris.mapNotNull { copy(app, it, dir, type) }
            if (files.isNotEmpty() || text != null) _pending.value = Share(text, files)
        }
    }

    private fun copy(context: Context, uri: Uri, dir: File, intentType: String?): SharedFile? = try {
        var name = uri.lastPathSegment?.substringAfterLast('/') ?: "file"
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0)?.let { n -> name = n }
        }
        val mime = context.contentResolver.getType(uri) ?: intentType?.takeIf { !it.endsWith("/*") } ?: "application/octet-stream"
        val file = File(dir, "${++counter}-${System.nanoTime()}-" + name.replace('/', '_'))
        context.contentResolver.openInputStream(uri)?.use { input -> file.outputStream().use { input.copyTo(it) } } ?: throw java.io.IOException("no stream")
        SharedFile(name, mime, file)
    } catch (_: Exception) {
        null
    }

    /** Give the share up. */
    fun cancel() {
        _target.value = null
        val gone = _pending.value
        _pending.value = null
        gone?.files?.forEach { it.file.delete() }
    }

    /** The room the person picked for it (#786): its chat opens with the share in the box; nothing is sent until they send. */
    private val _target = MutableStateFlow<String?>(null)
    val target: StateFlow<String?> = _target.asStateFlow()

    fun pick(model: AppModel, roomId: String) {
        if (_pending.value == null) return
        if (roomId.startsWith("@")) {
            model.startDmForShare(roomId) { resolved -> _target.value = resolved }
        } else {
            _target.value = roomId
            model.openRoomWhenKnown(roomId)
        }
    }

    /** The chat of `roomId` takes the share (text for its box, files for its tiles) if that is the room picked; the files are the chat's then. */
    fun consume(roomId: String): Share? {
        if (_target.value != roomId) return null
        val share = _pending.value
        _target.value = null
        _pending.value = null
        return share
    }
}

/** One chat a share goes to (#858), with the name the picker shows for it. */
class ShareTargetPick(val id: String, val name: String)

/** How one chat's part of a send to several is going (#858). */
enum class ShareSendState { WAITING, SENDING, SENT, FAILED }

/** One chat of a send to several and where its part got to. */
class ShareSendRow(val target: ShareTargetPick, val state: ShareSendState, val error: String? = null)

/**
 * Sending what another app shared to several chats (#858): the text, then each file, one chat at a
 * time so the screen can show where it is; a chat that fails keeps its reason and the others still
 * go. The sending is Rust's (`Morpheus.shareSend`, once per chat); the summary's words are too
 * (`shareSummary`, view-model `share::summary`), so both apps say the same.
 */
class ShareSend(
    private val morpheus: uniffi.morpheus_ffi.Morpheus,
    private val targets: List<ShareTargetPick>,
    private val text: String?,
    private val files: List<SharedFile>,
) {
    private val _rows = MutableStateFlow(targets.map { ShareSendRow(it, ShareSendState.WAITING) })
    val rows: StateFlow<List<ShareSendRow>> = _rows.asStateFlow()
    private val _summary = MutableStateFlow<String?>(null)
    val summary: StateFlow<String?> = _summary.asStateFlow()
    private val _sending = MutableStateFlow(false)
    val sending: StateFlow<Boolean> = _sending.asStateFlow()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private fun mark(index: Int, state: ShareSendState, error: String? = null) {
        _rows.value = _rows.value.toMutableList().also { it[index] = ShareSendRow(it[index].target, state, error) }
    }

    /** Send to every picked chat, in turn. Once. */
    fun start() {
        if (_sending.value || _summary.value != null) return
        _sending.value = true
        scope.launch {
            // Each file is read once and uploaded to each chat that needs it.
            var payload = emptyList<uniffi.morpheus_ffi.ShareAttachment>()
            var unreadable: String? = null
            try {
                payload = files.map { uniffi.morpheus_ffi.ShareAttachment(it.name, it.mime, it.file.readBytes()) }
            } catch (e: Exception) {
                unreadable = e.sentence()
            }
            for ((index, target) in targets.withIndex()) {
                mark(index, ShareSendState.SENDING)
                try {
                    unreadable?.let { throw java.io.IOException(it) }
                    // The bridge's failure: this chat's id is one the homeserver cannot take, as a room that is gone would be.
                    val room = if (AppState.shareFail == target.name) "!not-a-room" else if (target.id.startsWith("@")) morpheus.startDm(target.id) else target.id
                    morpheus.shareSend(room, text, payload)
                    mark(index, ShareSendState.SENT)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    mark(index, ShareSendState.FAILED, e.sentence())
                }
            }
            _summary.value = uniffi.morpheus_ffi.shareSummary(
                _rows.value.map { row ->
                    uniffi.morpheus_ffi.ShareOutcome(row.target.name, if (row.state == ShareSendState.FAILED) row.error ?: "" else null)
                },
            )
            _sending.value = false
        }
    }
}
