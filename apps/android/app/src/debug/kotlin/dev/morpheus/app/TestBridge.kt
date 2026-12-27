@file:OptIn(androidx.compose.ui.InternalComposeUiApi::class)

package dev.morpheus.app

import android.app.Activity
import android.app.Application
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import androidx.activity.findViewTreeOnBackPressedDispatcherOwner
import androidx.compose.ui.node.RootForTest
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextLayoutResult
import org.json.JSONArray
import org.json.JSONObject
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/**
 * The e2e driver's way into the app (debug builds only; morpheus-e2e's
 * `native_android.rs` is the other end, through `adb forward`).
 *
 * Plain JSON lines over loopback TCP on [PORT]: one request per line,
 * `{"id":1,"op":"tree"}`, one answer per line, `{"id":1,"ok":true,"result":...}`.
 *
 * - `tree`: every node of Compose's merged semantics tree, with its text, test
 *   tag, screen bounds and what it can do (click, edit, scroll).
 * - `tap` (x, y) and `swipe` (x1, y1, x2, y2, ms): real touches, sent to the
 *   Compose view as the system would.
 * - `click` (tag or text): the node's own click action (a tap on its centre
 *   when it has none).
 * - `type` (tag, text): sets a field's text.
 * - `key` (code): a key press, e.g. 66 (Enter); `back`.
 * - `state`: the app's own state (`AppState`) and the focused field.
 */
class TestBridge(private val app: Application) {
    private val main = Handler(Looper.getMainLooper())

    @Volatile
    private var activity: Activity? = null

    fun start() {
        app.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
            override fun onActivityResumed(a: Activity) {
                activity = a
            }

            override fun onActivityPaused(a: Activity) {
                if (activity === a) activity = null
            }

            override fun onActivityCreated(a: Activity, b: Bundle?) = Unit
            override fun onActivityStarted(a: Activity) = Unit
            override fun onActivityStopped(a: Activity) = Unit
            override fun onActivitySaveInstanceState(a: Activity, b: Bundle) = Unit
            override fun onActivityDestroyed(a: Activity) = Unit
        })
        thread(name = "e2e-bridge", isDaemon = true) {
            // The port can still be held by the process that was just killed (an app restarted in a hurry): the address is reused, and the bind tried
            // again for a while instead of dying (a dead bridge thread took the whole app with it: EADDRINUSE).
            var bound: ServerSocket? = null
            var tries = 0
            while (bound == null) {
                try {
                    bound = ServerSocket().apply { reuseAddress = true; bind(java.net.InetSocketAddress(InetAddress.getByName("127.0.0.1"), PORT), 8) }
                } catch (e: java.net.BindException) {
                    if (++tries > 40) throw e
                    Thread.sleep(250)
                }
            }
            val server: ServerSocket = bound
            Log.i(TAG, "listening on $PORT")
            while (true) {
                val client = server.accept()
                thread(name = "e2e-bridge-client", isDaemon = true) { serve(client) }
            }
        }
    }

    private fun serve(socket: Socket) {
        socket.use {
            val reader = it.getInputStream().bufferedReader()
            val writer = it.getOutputStream().bufferedWriter()
            while (true) {
                val line = reader.readLine() ?: break
                val reply = JSONObject()
                try {
                    val request = JSONObject(line)
                    reply.put("id", request.opt("id"))
                    reply.put("result", handle(request))
                    reply.put("ok", true)
                } catch (e: Throwable) {
                    reply.put("ok", false)
                    reply.put("error", e.message ?: e.toString())
                }
                writer.write(reply.toString())
                writer.write("\n")
                writer.flush()
            }
        }
    }

    private fun <T> onMain(block: () -> T): T {
        val done = CompletableFuture<T>()
        main.post {
            try {
                done.complete(block())
            } catch (e: Throwable) {
                done.completeExceptionally(e)
            }
        }
        try {
            return done.get(10, TimeUnit.SECONDS)
        } catch (e: java.util.concurrent.ExecutionException) {
            throw e.cause ?: e
        }
    }

    private fun handle(request: JSONObject): Any? = when (val op = request.getString("op")) {
        "ping" -> "pong"
        "avatar_letters_reset" -> { AppState.avatarLetters.clear(); true }
        // #760: a rendered greyscale frame handed to the QR scanner as the camera's analyser hands its frames (the emulator's camera cannot be aimed headless).
        "qr_frame" -> JSONObject().put("decoded", dev.morpheus.app.ui.QrScanBus.offerFrame(android.util.Base64.decode(request.getString("luma"), android.util.Base64.DEFAULT), request.getInt("width"), request.getInt("height"), request.optInt("stride", request.getInt("width"))))
        // The sync held back and let go again (the answer to a send can then be seen before its echo through the sync, #397).
        "pause_sync" -> { kotlinx.coroutines.runBlocking { (app as MorpheusApp).morpheus.pauseSync() }; true }
        "continue_sync" -> { kotlinx.coroutines.runBlocking { (app as MorpheusApp).morpheus.continueSync() }; true }
        // Every HTTPS client of the app's own (update check, patch notes, directories, downloads) is built one way: GET through it, and the real update check.
        "https_paths" -> {
            val m = (app as MorpheusApp).morpheus
            val probe = try { kotlinx.coroutines.runBlocking { m.httpsProbe("https://api.github.com/") }.toString() } catch (e: Exception) { "failed: " + e }
            val check = try { kotlinx.coroutines.runBlocking { m.checkForUpdate() }; "ok" } catch (e: Exception) { "failed: " + e }
            JSONObject().put("probe", probe).put("update_check", check)
        }
        "tree" -> onMain { JSONArray(nodes().map { describe(it) }) }
        // Tagged nodes of the unmerged tree (a clickable row merges its icon into itself): [{tag, x, y, width, height}] for tags with this prefix.
        "unmerged" -> onMain {
            val prefix = request.getString("prefix")
            val out = JSONArray()
            for (win in windows()) {
                fun walk(node: SemanticsNode) {
                    val tag = node.config.getOrNull(SemanticsProperties.TestTag)
                    if (tag != null && tag.startsWith(prefix)) {
                        val box = node.boundsInWindow.translate(win.dx.toFloat(), win.dy.toFloat())
                        out.put(JSONObject().put("tag", tag).put("x", box.left).put("y", box.top).put("width", box.width).put("height", box.height).put("icon", node.config.getOrNull(dev.morpheus.app.ui.IconName)).put("corner_dp", node.config.getOrNull(dev.morpheus.app.ui.CornerDp)?.toDouble()))
                    }
                    node.children.forEach { walk(it) }
                }
                walk(win.root.semanticsOwner.unmergedRootSemanticsNode)
            }
            out
        }
        "tap" -> {
            tap(request.getDouble("x").toFloat(), request.getDouble("y").toFloat())
            true
        }
        "swipe" -> {
            // `via`: [[x, y], ...] the finger passes on the way (one gesture that turns back).
            val via = request.optJSONArray("via")
            if (via != null) {
                val pts = (0 until via.length()).map { via.getJSONArray(it).let { p -> p.getDouble(0).toFloat() to p.getDouble(1).toFloat() } }
                swipePath(listOf(request.getDouble("x1").toFloat() to request.getDouble("y1").toFloat()) + pts + (request.getDouble("x2").toFloat() to request.getDouble("y2").toFloat()), request.optLong("ms", 300))
            } else swipe(
                request.getDouble("x1").toFloat(), request.getDouble("y1").toFloat(),
                request.getDouble("x2").toFloat(), request.getDouble("y2").toFloat(),
                request.optLong("ms", 300), request.optBoolean("fling", false), request.optLong("hold", 0), request.optLong("rest", 150),
                request.optBoolean("exact_timestamps", false), request.optInt("steps", 12),
            )
            true
        }
        "burst" -> burst(request)
        "quick_tap" -> {
            // A finger down and up at once (30 ms), as a person taps a row.
            tapAt(request.getDouble("x").toFloat(), request.getDouble("y").toFloat())
            true
        }
        "double_tap" -> {
            val (x, y) = request.getDouble("x").toFloat() to request.getDouble("y").toFloat()
            tapAt(x, y)
            Thread.sleep(request.optLong("gap", 70))
            tapAt(x, y)
            true
        }
        // A double tap whose second finger stays down and drags to (x2, y2): Android's double-tap-drag, which extends a text selection.
        "double_tap_drag" -> {
            doubleTapDrag(
                request.getDouble("x1").toFloat(), request.getDouble("y1").toFloat(),
                request.getDouble("x2").toFloat(), request.getDouble("y2").toFloat(),
                request.optLong("gap", 70), request.optLong("hold", 60), request.optLong("ms", 400),
            )
            true
        }
        // #864: the room timeline's scroll position every 10 ms for `ms`, after a quick tap at x,y when given:
        // [{at, index, offset, total, moving}] — how the list moves after "Jump to present" (it must run to the newest in one motion).
        "timeline_sample" -> {
            if (request.has("x")) tapAt(request.getDouble("x").toFloat(), request.getDouble("y").toFloat())
            val list = request.optString("list", "timeline")
            val start = SystemClock.uptimeMillis()
            val until = start + request.optLong("ms", 2000)
            val out = JSONArray()
            while (SystemClock.uptimeMillis() < until) {
                out.put(onMain {
                    val s = AppState.timelineScrolls[list]
                    if (s == null) JSONObject.NULL else JSONObject()
                        .put("at", (SystemClock.uptimeMillis() - start).toDouble())
                        .put("index", s.firstVisibleItemIndex)
                        .put("offset", s.firstVisibleItemScrollOffset)
                        .put("total", s.layoutInfo.totalItemsCount)
                        .put("moving", s.isScrollInProgress)
                })
                Thread.sleep(10)
            }
            out
        }
        "sample" -> {
            // A quick tap (when `x` and `y` are given), then every 10 ms for `ms` where these tags are: [x, width] or null.
            if (request.has("x")) tapAt(request.getDouble("x").toFloat(), request.getDouble("y").toFloat())
            // Or the system back (`back`: true) in place of the tap.
            if (request.optBoolean("back")) onMain { pressBack() }
            // Or a drag (`swipe`: x1, y1, x2, y2, ms) that runs while the samples are taken, after `delay` ms (#849).
            request.optJSONObject("swipe")?.let { s ->
                Thread {
                    Thread.sleep(s.optLong("delay", 0))
                    val via = s.optJSONArray("via")
                    if (via != null) {
                        val pts = (0 until via.length()).map { via.getJSONArray(it).let { p -> p.getDouble(0).toFloat() to p.getDouble(1).toFloat() } }
                        swipePath(listOf(s.getDouble("x1").toFloat() to s.getDouble("y1").toFloat()) + pts + (s.getDouble("x2").toFloat() to s.getDouble("y2").toFloat()), s.getLong("ms"))
                    } else swipe(s.getDouble("x1").toFloat(), s.getDouble("y1").toFloat(), s.getDouble("x2").toFloat(), s.getDouble("y2").toFloat(), s.getLong("ms"), false, 0, steps = s.optInt("steps", 12))
                }.start()
            }
            val tags = request.getJSONArray("tags")
            // With `every`, the answer is every node with the first tag, by its text (`[[text, x, y, w, h], ...]` a sample):
            // a message that scrolls out and the next one that comes in are told apart, so one can be followed frame by frame (#849).
            val every = request.optBoolean("every")
            val until = SystemClock.uptimeMillis() + request.optLong("ms", 900)
            val out = JSONArray()
            while (SystemClock.uptimeMillis() < until) {
                out.put(onMain {
                    val all = nodes()
                    if (every) {
                        JSONArray().apply {
                            for (i in 0 until tags.length()) {
                                val tag = tags.getString(i)
                                val nodes = all.filter { it.config.getOrNull(SemanticsProperties.TestTag) == tag }
                                // The first tag: every node, by its text. The others: their first node under the tag's own
                                // name (the composer and the timeline, so a frame says where the rest of the screen was).
                                if (i == 0) nodes.forEach { node ->
                                    put(JSONArray().put(textOf(node)).put(node.positionInWindow.x.toDouble()).put(node.positionInWindow.y.toDouble()).put(node.boundsInWindow.width).put(node.boundsInWindow.height.toDouble()))
                                } else nodes.firstOrNull()?.let { node ->
                                    put(JSONArray().put("<$tag>").put(node.positionInWindow.x.toDouble()).put(node.positionInWindow.y.toDouble()).put(node.boundsInWindow.width).put(node.boundsInWindow.height.toDouble()))
                                }
                            }
                        }
                    } else {
                        val row = JSONArray()
                        for (i in 0 until tags.length()) {
                            val node = all.firstOrNull { it.config.getOrNull(SemanticsProperties.TestTag) == tags.getString(i) }
                            row.put(if (node == null) JSONObject.NULL else JSONObject().put("x", node.positionInWindow.x.toDouble()).put("y", node.positionInWindow.y.toDouble()).put("w", node.boundsInWindow.width).put("h", node.boundsInWindow.height.toDouble()))
                        }
                        row
                    }
                })
                Thread.sleep(10)
            }
            out
        }
        "sample_all" -> {
            // Every drawn node of a pane each 10 ms for `ms` (with an optional `swipe` under it), as `drawnNodes`: a whole pane can
            // then be compared with how it rests, frame by frame (#852).
            // #1037 (the motion guard): `actions` are taps or backs made while the frames are sampled, each `at` ms in: [{at, tag|text|x,y, back}].
            request.optJSONArray("actions")?.let { acts ->
                Thread {
                    val t0 = SystemClock.uptimeMillis()
                    for (i in 0 until acts.length()) {
                        val a = acts.getJSONObject(i)
                        val wait = t0 + a.getLong("at") - SystemClock.uptimeMillis()
                        if (wait > 0) Thread.sleep(wait)
                        if (a.optBoolean("back")) onMain { pressBack() }
                        else {
                            val p = if (a.has("x")) a.getDouble("x").toFloat() to a.getDouble("y").toFloat() else runCatching { onMain { boxOf(find(a)).center.let { it.x to it.y } } }.getOrNull()
                            if (p != null) tap(p.first, p.second)
                        }
                    }
                }.start()
            }
            request.optJSONObject("swipe")?.let { s ->
                Thread {
                    val via = s.optJSONArray("via")
                    if (via != null) {
                        val pts = (0 until via.length()).map { via.getJSONArray(it).let { p -> p.getDouble(0).toFloat() to p.getDouble(1).toFloat() } }
                        swipePath(listOf(s.getDouble("x1").toFloat() to s.getDouble("y1").toFloat()) + pts + (s.getDouble("x2").toFloat() to s.getDouble("y2").toFloat()), s.getLong("ms"))
                    } else repeat(s.optInt("repeat", 1)) {
                        // `fling` lifts while still moving; `repeat` flicks in a row, `gap` ms apart (#924: a page landing mid-fling).
                        val fling = s.optBoolean("fling", false)
                        swipe(s.getDouble("x1").toFloat(), s.getDouble("y1").toFloat(), s.getDouble("x2").toFloat(), s.getDouble("y2").toFloat(), s.getLong("ms"), fling, 0, exactTimestamps = fling, steps = s.optInt("steps", 12))
                        Thread.sleep(s.optLong("gap", 0))
                    }
                }.start()
            }
            val until = SystemClock.uptimeMillis() + request.optLong("ms", 900)
            val out = JSONArray()
            var bytes = 0
            // `only`: just the nodes with these tags, so a long run fits the answer's size.
            val only = request.optJSONArray("only")?.let { a -> (0 until a.length()).map { a.getString(it) }.toSet() }
            while (SystemClock.uptimeMillis() < until) {
                val row = onMain { drawnNodes(only, request.optBoolean("all")) }
                // The real time of this frame (a sample takes as long as the tree is big), for the motion guard.
                if (request.optBoolean("all")) row.put(JSONArray().put("clock").put("").put("").put(SystemClock.uptimeMillis().toDouble()).put(0).put(0).put(0))
                out.put(row)
                // A long swipe at 10 ms is a lot of frames: enough is kept to see it move and settle, not the whole answer held forever.
                bytes += row.toString().length
                if (bytes >= 2_000_000) break
                Thread.sleep(10)
            }
            out
        }
        // One frame of `sample_all`'s nodes: how a pane rests, to compare every sampled frame with (#852).
        "all_nodes" -> onMain { drawnNodes() }
        "windows" -> onMain { JSONArray(windows().map { JSONObject().put("view", it.view.javaClass.name).put("over", it.over).put("modal", it.modal).put("w", it.view.width).put("h", it.view.height).put("x", it.dx).put("y", it.dy) }) }
        "haptics_reset" -> { AppState.hapticLog.clear(); true }
        "slide_reset" -> { AppState.slideLog.clear(); true }
        "arrival_reset" -> { AppState.arrivalLog.clear(); true }
        "arrival_log" -> JSONArray(AppState.arrivalLog.map { it.toDouble() })
        "bar_fade_reset" -> { AppState.barFadeLog.clear(); true }
        "bar_fade" -> JSONArray(AppState.barFadeLog.map { JSONArray().put(it.first.toDouble()).put(it.second.toDouble()).put(it.third.toDouble()) })
        "clock_offset" -> { AppState.clockOffsetMs = request.getLong("ms"); true }
        "older_delay" -> { AppState.olderDelayMs = request.getLong("ms"); true }
        // #807: hold the server's "More channels" (/hierarchy) request back, so the skeleton rows can be seen.
        "hierarchy_delay" -> { uniffi.morpheus_ffi.setHierarchyDelayMs(request.getLong("ms").toULong()); true }
        "profile_delay" -> { AppState.profileDelayMs = request.getLong("ms"); true }
        "people_delay" -> { AppState.peopleDelayMs = request.getLong("ms"); true }
        // The room search's own wait, so its skeleton rows can be seen (#891).
        "search_delay" -> { AppState.searchDelayMs = request.getLong("ms"); true }
        // The Notifications page's defaults' wait, so its skeleton rows can be seen (#914).
        "notify_delay" -> { AppState.notifyDelayMs = request.getLong("ms"); true }
        "image_delay" -> { AppState.imageDelayMs = request.getLong("ms"); true }
        // A share to this chat fails, as a room that is gone would (#858): the others must still get it.
        "share_fail" -> { AppState.shareFail = request.optString("name").ifEmpty { null }; true }
        // The e2e bridge answers a link's card with these words (after `ms`) instead of asking the homeserver, which the dev one cannot
        // preview a local page for (#852); nothing is set outside a test, so the app asks as always.
        "preview_fixture" -> {
            AppState.previewSite = request.optString("site").ifEmpty { null }
            AppState.previewTitle = request.optString("title").ifEmpty { null }
            AppState.previewDescription = request.optString("description").ifEmpty { null }
            AppState.previewDelayMs = request.optLong("ms", 0)
            true
        }
        "frames_reset" -> onMain { FrameWatch.reset(); true }
        "stages_reset" -> { AppState.stages.clear(); true }
        "warm" -> { AppState.warmEnabled = request.getBoolean("on"); true }
        // A tap (or the system back) and the time until something shows or goes: {tag or text or x,y, back, until, gone, timeout_ms} -> ms from the finger lifting to the frame that has it (flow timing).
        "timed" -> timed(request)
        "click" -> onMain { click(find(request)) }
        "type" -> onMain {
            val node = find(request)
            val action = node.config.getOrNull(SemanticsActions.SetText)?.action
                ?: error("${request.opt("tag") ?: request.opt("text")} is not an editable field")
            action(AnnotatedString(request.getString("text")))
        }
        // The text selection (start, end; equal for a cursor) of the editable field with this tag, and a way to set it.
        "selection" -> onMain {
            val range = find(request).config.getOrNull(SemanticsProperties.TextSelectionRange) ?: error("no selection")
            JSONArray().put(range.start).put(range.end)
        }
        "select" -> onMain {
            val node = find(request)
            val action = node.config.getOrNull(SemanticsActions.SetSelection)?.action ?: error("not a field with a selection")
            action(request.getInt("start"), request.getInt("end"), true)
        }
        // The cursor's box on the screen for the field with this tag (#823): the text layout's caret where the selection ends,
        // {x, y, width, height}; the field is focused and may be empty.
        "caret" -> onMain {
            val tag = request.getString("tag")
            var caret: JSONObject? = null
            for (win in windows()) {
                fun tagged(node: SemanticsNode): SemanticsNode? {
                    if (node.config.getOrNull(SemanticsProperties.TestTag) == tag) return node
                    node.children.forEach { child -> tagged(child)?.let { return it } }
                    return null
                }
                fun withLayout(node: SemanticsNode): SemanticsNode? {
                    if (node.config.getOrNull(SemanticsActions.GetTextLayoutResult) != null) return node
                    node.children.forEach { child -> withLayout(child)?.let { return it } }
                    return null
                }
                val node = tagged(win.root.semanticsOwner.unmergedRootSemanticsNode) ?: continue
                val text = withLayout(node) ?: continue
                val action = text.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action ?: continue
                val layouts = ArrayList<TextLayoutResult>()
                if (!action(layouts)) continue
                val layout = layouts.firstOrNull() ?: continue
                val range = text.config.getOrNull(SemanticsProperties.TextSelectionRange)
                    ?: node.config.getOrNull(SemanticsProperties.TextSelectionRange) ?: continue
                val cursor = layout.getCursorRect(range.end)
                val box = text.boundsInWindow.translate(win.dx.toFloat(), win.dy.toFloat())
                caret = JSONObject().put("x", box.left + cursor.left).put("y", box.top + cursor.top)
                    .put("width", cursor.width).put("height", cursor.height)
            }
            caret ?: error("no caret for $tag")
        }
        "key" -> onMain {
            val view = root() ?: error("no window")
            val code = request.getInt("code")
            view.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, code))
            view.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_UP, code))
        }
        "back" -> onMain { pressBack() }
        "attach" -> {
            val hook = RoomHooks.attach ?: error("no room is open")
            hook(request.getString("name"), request.getString("mime"), request.getString("text").toByteArray())
            true
        }
        // As the attach picker hands a picture or a clip over (#905): its bytes, base64.
        "attach_image" -> {
            val hook = RoomHooks.attach ?: error("no room is open")
            hook(request.getString("name"), request.getString("mime"), android.util.Base64.decode(request.getString("b64"), android.util.Base64.DEFAULT))
            true
        }
        // The Help page's patch notes come from this feed instead of GitHub's (which turns anonymous callers away after 60 an hour).
        "release_notes_feed" -> {
            android.system.Os.setenv("MORPHEUS_RELEASE_NOTES_URL", request.getString("url"), true)
            true
        }
        "update_feed" -> {
            android.system.Os.setenv("MORPHEUS_UPDATE_FEED", request.getString("url"), true)
            (AppState.recheckUpdate ?: error("not signed in"))()
            true
        }
        // The keyboard's own Send (Gboard's voice "send" is the editor action Send, not a key): performed on the focused text input's connection (#755, f21ac1d0).
        "ime_send" -> {
            onMain {
                val view = activity?.currentFocus ?: root() ?: error("no window")
                val connection = view.onCreateInputConnection(android.view.inputmethod.EditorInfo()) ?: error("no text input is open")
                connection.performEditorAction(android.view.inputmethod.EditorInfo.IME_ACTION_SEND)
            }
            true
        }
        "manage_url" -> { AppState.manageUrl = request.getString("url"); true }
        "paste_image" -> {
            // As a keyboard or a paste hands a picture over: a content URI in a clip, offered to the window's receive-content listener.
            val dir = java.io.File(app.cacheDir, "opened").apply { mkdirs() }
            val file = java.io.File(dir, request.getString("name"))
            file.writeBytes(android.util.Base64.decode(request.getString("b64"), android.util.Base64.DEFAULT))
            val uri = androidx.core.content.FileProvider.getUriForFile(app, "${app.packageName}.files", file)
            onMain {
                val view = activity?.currentFocus ?: root() ?: error("no window")
                val clip = android.content.ClipData("picture", arrayOf("image/png"), android.content.ClipData.Item(uri))
                val info = androidx.core.view.ContentInfoCompat.Builder(clip, androidx.core.view.ContentInfoCompat.SOURCE_CLIPBOARD).build()
                var left = androidx.core.view.ViewCompat.performReceiveContent(view, info)
                if (left != null) {
                    // The keyboard's own way in: the text input session's commitContent.
                    val editor = android.view.inputmethod.EditorInfo()
                    val connection = view.onCreateInputConnection(editor) ?: error("no text input is open")
                    val content = androidx.core.view.inputmethod.InputContentInfoCompat(uri, android.content.ClipDescription("picture", arrayOf("image/png")), null)
                    val taken = androidx.core.view.inputmethod.InputConnectionCompat.commitContent(connection, editor, content, androidx.core.view.inputmethod.InputConnectionCompat.INPUT_CONTENT_GRANT_READ_URI_PERMISSION, null)
                    if (!taken) error("nothing took the picture")
                }
            }
            true
        }
        "pick_picture" -> {
            val hook = RoomHooks.picture ?: error("no page takes a picture")
            hook(request.getString("name"), android.util.Base64.decode(request.getString("b64"), android.util.Base64.DEFAULT))
            true
        }
        "hide_push_setup" -> {
            dev.morpheus.app.AppState.pushSetupHidden.value = request.getBoolean("hidden")
            true
        }
        // #934: a test that only wanted a signed-in app says this device has set up already, and the first-run flow closes.
        "onboarding_skip" -> {
            dev.morpheus.app.AppState.skipOnboarding?.invoke()
            true
        }
        "idle_peek" -> {
            dev.morpheus.app.AppState.idlePeek.value = request.optBoolean("enabled", true)
            true
        }
        // #935: stand in for the phone's BiometricPrompt and its screen-lock check. `result`: "success"/"failure"/"system";
        // `available`: true/false/null (null asks Android again); `prompts` resets the count.
        "biometric" -> {
            if (request.has("result")) {
                dev.morpheus.app.AppState.biometricResult = when (request.optString("result")) {
                    "success" -> true
                    "failure" -> false
                    else -> null
                }
            }
            if (request.has("available")) {
                dev.morpheus.app.AppState.biometricAvailable = if (request.isNull("available")) null else request.getBoolean("available")
            }
            if (request.has("prompts")) dev.morpheus.app.AppState.biometricPrompts = request.getInt("prompts")
            JSONObject()
                .put("prompts", dev.morpheus.app.AppState.biometricPrompts)
                .put("available", dev.morpheus.app.Biometrics.available(app))
        }
        "push" -> {
            dev.morpheus.app.push.Push.visible = false // as if the app were in the background
            val bytes = request.getString("body").toByteArray()
            thread { dev.morpheus.app.push.Push.onPush(app, bytes) }
            true
        }
        "notifications" -> {
            val manager = app.getSystemService(android.app.NotificationManager::class.java)
            JSONArray(manager.activeNotifications.map {
                JSONObject()
                    .put("title", it.notification.extras.getCharSequence(android.app.Notification.EXTRA_TITLE)?.toString())
                    .put("text", it.notification.extras.getCharSequence(android.app.Notification.EXTRA_TEXT)?.toString())
                    .put("actions", JSONArray((it.notification.actions ?: emptyArray()).map { a -> a.title.toString() }))
            })
        }
        // The ongoing call notification (#494): its action titles and importance; or fire the action with this title, as a tap in the shade would.
        // #867: also its large icon and the call style's person avatar — each as (width, height, two pixels' ARGB) — for the picture they show.
        "call_notification" -> {
            val manager = app.getSystemService(android.app.NotificationManager::class.java)
            val n = manager.activeNotifications.firstOrNull { it.id == CallService.ID }?.notification ?: error("no call notification")
            val titles = (n.actions ?: emptyArray()).map { it.title.toString() }
            request.optString("fire").takeIf { it.isNotEmpty() }?.let { want ->
                (n.actions ?: emptyArray()).first { it.title.toString() == want }.actionIntent.send()
            }
            fun read(icon: android.graphics.drawable.Icon?): JSONObject? = try {
                val bitmap = (icon?.loadDrawable(app) as? android.graphics.drawable.BitmapDrawable)?.bitmap
                bitmap?.let {
                    JSONObject().put("width", it.width).put("height", it.height)
                        .put("center", it.getPixel(it.width / 2, it.height / 2).toLong())
                        .put("corner", it.getPixel(1, 1).toLong())
                }
            } catch (_: Exception) {
                null
            }
            @Suppress("DEPRECATION") val largeIcon =
                if (android.os.Build.VERSION.SDK_INT >= 33) n.extras.getParcelable(android.app.Notification.EXTRA_LARGE_ICON, android.graphics.drawable.Icon::class.java)
                else n.extras.getParcelable(android.app.Notification.EXTRA_LARGE_ICON)
            @Suppress("DEPRECATION") val person =
                if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.S) {
                    if (android.os.Build.VERSION.SDK_INT >= 33) n.extras.getParcelable(android.app.Notification.EXTRA_CALL_PERSON, android.app.Person::class.java)
                    else n.extras.getParcelable(android.app.Notification.EXTRA_CALL_PERSON)
                } else null
            JSONObject().put("actions", JSONArray(titles)).put("importance", manager.getNotificationChannel(n.channelId).importance)
                .put("big_content", n.extras.getCharSequence(android.app.Notification.EXTRA_BIG_TEXT) != null)
                .put("large_icon", read(largeIcon) ?: JSONObject.NULL)
                .put("person_icon", read(if (android.os.Build.VERSION.SDK_INT >= 28) person?.icon else null) ?: JSONObject.NULL)
        }
        // The call sounds played so far (#439), by key; "clear" forgets them first.
        "call_sounds" -> {
            if (request.optBoolean("clear")) CallSounds.played.clear()
            // "media_volume": set the media stream (the test turns it to 0 and back; adb cannot on every phone).
            if (request.has("media_volume")) (app.getSystemService(android.content.Context.AUDIO_SERVICE) as android.media.AudioManager).setStreamVolume(android.media.AudioManager.STREAM_MUSIC, request.optInt("media_volume"), 0)
            request.optString("play").takeIf { it.isNotEmpty() }?.let { CallSounds.play(it) }
            JSONObject().put("played", JSONArray(CallSounds.played.toList())).put("stream", CallSounds.lastStream)
        }
        // Make someone a friend (or not) of the signed-in account, for tests that start from a friends list.
        "friend" -> {
            kotlinx.coroutines.runBlocking { (app as MorpheusApp).morpheus.setFriend(request.getString("user"), request.getBoolean("on")) }
            true
        }
        "gain" -> {
            // What a person's voice plays at now, and the kept microphone and speaker volumes.
            val morpheus = (app as MorpheusApp).morpheus
            val volumes = morpheus.callVolumes()
            JSONObject()
                .put("gain", morpheus.personGain(request.getString("user")).toDouble())
                .put("input", volumes.input.toDouble())
                .put("output", volumes.output.toDouble())
        }
        // The sound of someone's shared screen as it plays here: `heard` false while there is none.
        "stream_heard" -> {
            val heard = (app as MorpheusApp).morpheus.streamHeard(request.getString("user"))
            JSONObject().put("heard", heard != null).put("level", heard?.level?.toDouble() ?: 0.0).put("volume", heard?.volume?.toDouble() ?: 0.0)
        }
        // The microphone test on the Voice & Video page: `tone` true makes it hear a tone (the emulator's microphone is silent); `running` and `level` say how it is.
        // #599: a made-up headset is the system's current output (`kind` bluetooth or headphones; omit it to clear).
        "fake_output" -> {
            dev.morpheus.app.AppState.fakeOutput = if (request.has("kind")) request.getString("kind") else null
            android.os.Handler(android.os.Looper.getMainLooper()).post { dev.morpheus.app.CallModel.current?.followDevices() }
            JSONObject().put("kind", dev.morpheus.app.AppState.fakeOutput ?: JSONObject.NULL)
        }
        "mic_test" -> {
            if (request.has("tone")) { dev.morpheus.app.MicTest.tone = request.getBoolean("tone"); dev.morpheus.app.MicPump.tone = request.getBoolean("tone") }
            val test = dev.morpheus.app.ui.MicTestState.current
            JSONObject().put("running", test?.running == true).put("level", (test?.level ?: 0f).toDouble())
        }
        // The camera preview on that page: how many pictures so far (the latest one's sequence number) and its size.
        "camera_preview" -> {
            val frame = uniffi.morpheus_ffi.cameraPreviewFrame()
            JSONObject().put("seq", frame?.seq?.toLong() ?: 0L).put("width", frame?.width?.toInt() ?: 0).put("height", frame?.height?.toInt() ?: 0)
        }
        // The input type the focused field asks the keyboard for (EditorInfo.inputType): what an IME would see.
        "input_type" -> onMain {
            val view = root()?.findFocus() ?: error("nothing is focused")
            val info = android.view.inputmethod.EditorInfo()
            view.onCreateInputConnection(info)
            JSONObject().put("input_type", info.inputType).put("caps_sentences", info.inputType and android.text.InputType.TYPE_TEXT_FLAG_CAP_SENTENCES != 0)
        }
        // What is on the clipboard: its types, its text, and for a picture the size of what its address serves.
        "clipboard" -> onMain {
            val manager = app.getSystemService(android.content.ClipboardManager::class.java)
            val clip = manager.primaryClip
            val item = clip?.getItemAt(0)
            val size = item?.uri?.let { uri -> app.contentResolver.openInputStream(uri)?.use { it.readBytes().size } }
            JSONObject()
                .put("mime", JSONArray((0 until (clip?.description?.mimeTypeCount ?: 0)).map { clip!!.description.getMimeType(it) }))
                .put("text", item?.text?.toString())
                .put("picture_bytes", size ?: JSONObject.NULL)
        }
        "state" -> onMain {
            JSONObject()
                .put("screen", AppState.screen)
                // The system's navigation bar's room at the foot of the window (#883): what a page's content stays clear of, so a test
                // measuring where a page rests can take it off the screen's height.
                .put("nav_bottom", root()?.let { androidx.core.view.ViewCompat.getRootWindowInsets(it)?.getInsets(androidx.core.view.WindowInsetsCompat.Type.navigationBars())?.bottom } ?: 0)
                .put("last_matrix_link", AppState.lastMatrixLink ?: JSONObject.NULL)
                .put("communication_device", if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.S) (app.getSystemService(android.content.Context.AUDIO_SERVICE) as android.media.AudioManager).communicationDevice?.id?.toLong() ?: JSONObject.NULL else JSONObject.NULL)
                .put("communication_set_by_app", dev.morpheus.app.CallModel.communicationSet?.toLong() ?: JSONObject.NULL)
                .put("build", app.packageManager.getPackageInfo(app.packageName, 0).versionName)
                .put("sync", AppState.sync)
                .put("pip", AppState.pip)
                .put("keep_screen_on", AppState.keepScreenOn)
                .put("pip_armed", AppState.pipArmed)
                .put("call_phase", dev.morpheus.app.CallModel.current?.snapshot?.value?.phase?.name ?: JSONObject.NULL)
                .put("call_room", dev.morpheus.app.CallModel.current?.snapshot?.value?.roomName ?: JSONObject.NULL)
                .put("call_error", dev.morpheus.app.CallModel.current?.snapshot?.value?.error ?: JSONObject.NULL)
                .put("call_people", dev.morpheus.app.CallModel.current?.snapshot?.value?.people?.joinToString { "${it.userId}:${if (it.speaking) "S" else "-"}${if (it.muted) "m" else ""}" } ?: "none")
                .put("voice_stats", uniffi.morpheus_ffi.callVoiceStats())
                .put("call_speakers", dev.morpheus.app.CallModel.speakers.value.let { it.first + "=" + it.second.joinToString() })
                .put("call_watchers", dev.morpheus.app.CallModel.current?.snapshot?.value?.watchers?.toLong() ?: JSONObject.NULL)
                .put("screen_frames", AppState.screenFrames)
                .put("noise_applied", dev.morpheus.app.CallModel.current?.noiseSuppressionApplied() ?: JSONObject.NULL)
                .put("gate_open", (app as dev.morpheus.app.MorpheusApp).morpheus.gateReading().open)
                .put("gate_kept", (app as dev.morpheus.app.MorpheusApp).morpheus.inputSensitivity().thresholdDb.toDouble())
                .put("gate_threshold", (app as dev.morpheus.app.MorpheusApp).morpheus.gateReading().thresholdDb.toDouble())
                .put("strong_frames", uniffi.morpheus_ffi.callMicFramesCleaned().toLong())
                .put("mic_pump_frames", dev.morpheus.app.CallModel.current?.micPump?.frames ?: 0L)
                .put("noise_applied_key", dev.morpheus.app.CallModel.current?.noiseApplied() ?: JSONObject.NULL)
                .put("last_link", AppState.lastLink)
                .put("last_push_link", AppState.lastPushLink)
                .put("last_swipe", AppState.lastSwipe)
                .put("last_copy", AppState.lastCopy)
                .put("last_share", AppState.lastShare)
                .put("last_dismiss_ms", AppState.lastDismissMs)
                .put("call_output", dev.morpheus.app.CallModel.current?.routes()?.firstOrNull { it.on }?.key ?: JSONObject.NULL)
                .put("settings_under_seen", AppState.settingsUnderSeen)
                .put("chat_under_seen", AppState.chatUnderSeen)
                .put("float_shown_ms", AppState.floatShownMs).put("float_after_hangup", AppState.floatAfterHangup)
                .put("behind_composed", AppState.behindComposed).put("chat_composed", AppState.chatComposed)
                .put("call_scrim_trail", org.json.JSONArray(AppState.scrimTrail.map { it.toDouble() }))
                .put("last_pane_ms", AppState.lastPaneMs)
                .put("colour_source", AppState.colourSource)
                .put("sdk", android.os.Build.VERSION.SDK_INT)
                .put("colour_pairs", JSONArray(AppState.colourPairs.map { JSONArray().put(it.first).put(it.second.toLong() and 0xFFFFFF).put(it.third.toLong() and 0xFFFFFF) }))
                .put("room", AppState.room)
                .put("haptics", AppState.haptics)
                .put("haptic_log", JSONArray(AppState.hapticLog.toList()))
                .put("older_scrolls", AppState.olderScrolls)
                .put("stages", JSONObject(AppState.stages.toMap()))
                .put("overscroll_effects", JSONArray(AppState.overscrollEffects.toList()))
                .put("sheet_rows_lag_ms", if (AppState.sheetRowsAt > 0 && AppState.sheetAt > 0) maxOf(0L, AppState.sheetRowsAt - AppState.sheetAt) else -1)
                .put("sheet_lag_ms", if (AppState.sheetAt >= AppState.touchDownAt && AppState.sheetAt > 0) AppState.sheetAt - AppState.touchDownAt else -1)
                .put("image_fetches", AppState.imageFetches)
                .put("emotes_drawn", AppState.emotesDrawn)
                .put("ime_shown", AppState.imeShown)
                .put("ime_hidden", AppState.imeHidden)
                .put("ime_show_lag_ms", AppState.imeShownAt - AppState.imeLiftAt)
                .put("ime_hide_lag_ms", AppState.imeHiddenAt - AppState.imeLiftAt)
                .put("ime_visible", root()?.let { androidx.core.view.ViewCompat.getRootWindowInsets(it)?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) } ?: false)
                .put("slide_log", JSONArray(AppState.slideLog.map { JSONArray().put(it.first).put(it.second.toDouble()) }))
                .put("avatars_drawn", AppState.avatarsDrawn)
                .put("avatar_placeholders", AppState.avatarPlaceholders)
                .put("avatar_letters", JSONArray(synchronized(AppState.avatarLetters) { AppState.avatarLetters.toList() }.map {
                    JSONObject()
                        .put("text", it.text)
                        .put("size", it.size.toDouble())
                        .put("fill", it.fill.toLong() and 0xFFFFFF)
                        .put("ink", it.ink.toLong() and 0xFFFFFF)
                        .put("left", it.left.toDouble())
                        .put("top", it.top.toDouble())
                        .put("right", it.right.toDouble())
                        .put("bottom", it.bottom.toDouble())
                }))
                .put("security_polls", AppState.securityPolls)
                .put("float_visible_ms", AppState.floatVisibleMs)
                .put("float_note", AppState.floatNote)
                .put("float_created", AppState.floatCreated)
                .put("float_taps", AppState.floatTaps)
                .put("float_disposed", AppState.floatDisposed)
                .put("lock_ticks", AppState.lockTicks)
                .put("biometric_prompts", AppState.biometricPrompts)
                .put("sidebar_ticks", uniffi.morpheus_ffi.sidebarTickStats()[0].toLong())
                .put("sidebar_tick_ms", uniffi.morpheus_ffi.sidebarTickStats()[1].toLong() / 1_000_000)
                .put("hierarchy_requests", uniffi.morpheus_ffi.spaceHierarchyRequests().toLong())
                .put("offline_samples", AppState.offlineSamples)
                .put("max_frame_gap_ms", FrameWatch.max)
                .put("frame_count", FrameWatch.frames)
                .put("frame_janks", FrameWatch.janks)
                .put("loading_seen", AppState.loadingSeen)
                .put("first_list_ms", AppState.firstListMs)
                .put("first_room_ms", AppState.firstRoomMs)
                .put("session_ms", AppState.sessionMs)
                .put("marks", JSONArray(AppState.marks.map { JSONArray().put(it.first).put(it.second) }))
                .put("version", BuildConfig.VERSION_NAME)
        }
        else -> error("unknown op $op")
    }

    // ---- the tree

    private fun root(): View? = activity?.window?.decorView

    private fun composeRoot(view: View?): RootForTest? {
        if (view is RootForTest) return view
        if (view is ViewGroup) {
            for (i in 0 until view.childCount) composeRoot(view.getChildAt(i))?.let { return it }
        }
        return null
    }

    /** A window of the app with Compose in it: the activity's, and the dialogs and popups over it (a sheet, an alert, a menu). */
    private class Win(val view: View, val root: RootForTest, val dx: Int, val dy: Int, val over: Boolean, val modal: Boolean, val touchable: Boolean = true)

    /** The app's windows with Compose in them, the one underneath first. */
    private fun windows(): List<Win> {
        val decor = root()
        val views: List<View> = if (android.os.Build.VERSION.SDK_INT >= 29) android.view.inspector.WindowInspector.getGlobalWindowViews() else listOfNotNull(decor)
        return views.filter { it.isShown }.mapNotNull { view ->
            val compose = composeRoot(view) ?: return@mapNotNull null
            val at = IntArray(2).also { view.getLocationOnScreen(it) }
            val type = (view.layoutParams as? android.view.WindowManager.LayoutParams)?.type ?: 1
            val over = view !== decor
            // Modal: a dialog, or a window that covers the screen (a sheet). A small popup (a menu) is not.
            val touchable = (view.layoutParams as? android.view.WindowManager.LayoutParams)?.flags?.and(android.view.WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE) == 0
            val covers = decor != null && view.width >= decor.width * 0.9 && view.height >= decor.height * 0.8
            Win(view, compose, at[0], at[1], over, modal = over && touchable && (type == android.view.WindowManager.LayoutParams.TYPE_APPLICATION || covers), touchable = touchable)
        }
    }

    /** Where each node's window is on the screen (the node's own bounds are in its window). */
    private val offsets = java.util.IdentityHashMap<SemanticsNode, IntArray>()

    /** The pane a node is drawn in: `chat` (chat-page), `dms` or `servers` (the lists); null outside them (#852). */
    private val paneOf = java.util.IdentityHashMap<SemanticsNode, String>()

    private fun nodes(): List<SemanticsNode> {
        val out = ArrayList<SemanticsNode>()
        offsets.clear()
        paneOf.clear()
        fun walk(node: SemanticsNode, at: IntArray, pane: String?) {
            out.add(node)
            offsets[node] = at
            val inside = when (node.config.getOrNull(SemanticsProperties.TestTag)) {
                "chat-page" -> "chat"
                "dms-pane" -> "dms"
                "servers-pane" -> "servers"
                // The call screen and its control sheet (#945): sampled every frame from the tap that joins.
                "call-screen" -> "call"
                "call-dock" -> "call"
                else -> pane
            }
            if (inside != null) paneOf[node] = inside
            node.children.forEach { walk(it, at, inside) }
        }
        for (win in windows()) win.root.semanticsOwner.rootSemanticsNode.let { walk(it, intArrayOf(win.dx, win.dy), null) }
        return out
    }

    /**
     * Every drawn node of a pane with its own box (not clipped by the window: a pane sliding in keeps its size and its nodes'
     * offsets, #852) and the pane it is in: `[[tag, text, pane, x, y, width, height], ...]`. Compact, because a swipe is sampled
     * every 10 ms and the whole answer has to be held on both sides.
     */
    private fun drawnNodes(only: Set<String>? = null, all: Boolean = false): JSONArray {
        val row = JSONArray()
        for (node in nodes()) {
            // `all` (the motion guard, #1037): the nodes outside the lists and the chat too (pages, sheets, dialogs, menus), in the pane `page`.
            val pane = paneOf[node] ?: (if (all) "page" else continue)
            if (only != null && node.config.getOrNull(SemanticsProperties.TestTag) !in only) continue
            val size = node.size
            if (size.width <= 0 || size.height <= 0) continue
            val at = offsets[node] ?: intArrayOf(0, 0)
            row.put(JSONArray()
                .put(node.config.getOrNull(SemanticsProperties.TestTag) ?: JSONObject.NULL)
                .put(textOf(node))
                .put(pane)
                .put(node.positionInWindow.x.toDouble() + at[0]).put(node.positionInWindow.y.toDouble() + at[1])
                .put(size.width.toDouble()).put(size.height.toDouble())
                // How opaque it is drawn (#1037): a fade changes no box, so alpha is the only way to see one.
                .put(effectiveAlpha(node).toDouble()))
        }
        return row
    }

    /**
     * The opacity a node is drawn with: its own `graphicsLayer` alpha (`Modifier.alpha`, `graphicsLayer { alpha = .. }`, `AnimatedVisibility`'s fades,
     * `Crossfade`) times every layout ancestor's, as the layout nodes carry them (#1037). The layer modifiers are read by reflection: Compose has no public
     * getter; a lambda form is run against a recording `GraphicsLayerScope`. Anything unreadable counts as opaque.
     */
    private fun effectiveAlpha(node: SemanticsNode): Float {
        var alpha = 1f
        var layout: androidx.compose.ui.layout.LayoutInfo? = node.layoutInfo
        while (layout != null) {
            for (info in runCatching { layout!!.getModifierInfo() }.getOrDefault(emptyList())) alpha *= layerAlphaOf(info.modifier)
            layout = layout.parentInfo
        }
        return alpha
    }

    private fun layerAlphaOf(modifier: Any): Float {
        val name = modifier.javaClass.name
        if (!name.endsWith("GraphicsLayerElement")) return 1f
        return runCatching {
            val fields = modifier.javaClass.declaredFields.onEach { it.isAccessible = true }
            val block = fields.firstOrNull { it.name == "block" }?.get(modifier)
            if (block == null) return fields.firstOrNull { it.name == "alpha" }?.getFloat(modifier) ?: 1f
            var alpha = 1f
            val scope = java.lang.reflect.Proxy.newProxyInstance(javaClass.classLoader, arrayOf(androidx.compose.ui.graphics.GraphicsLayerScope::class.java)) { _, method, args ->
                when {
                    method.name == "setAlpha" -> { alpha = (args[0] as Float); null }
                    method.name == "getDensity" || method.name == "getFontScale" || method.name == "getScaleX" || method.name == "getScaleY" || method.name == "getAlpha" -> 1f
                    method.returnType == java.lang.Float.TYPE -> 0f
                    method.returnType == java.lang.Boolean.TYPE -> false
                    method.returnType == java.lang.Long.TYPE -> 0L
                    method.returnType == java.lang.Integer.TYPE -> 0
                    else -> null
                }
            } as androidx.compose.ui.graphics.GraphicsLayerScope
            ("UNCHECKED_CAST")
            (block as (androidx.compose.ui.graphics.GraphicsLayerScope) -> Unit)(scope)
            alpha
        }.getOrDefault(1f).coerceIn(0f, 1f)
    }

    /** The node's box on the screen. */
    private fun boxOf(node: SemanticsNode): androidx.compose.ui.geometry.Rect {
        val at = offsets[node] ?: intArrayOf(0, 0)
        return node.boundsInWindow.translate(at[0].toFloat(), at[1].toFloat())
    }

    /** The width a text field wraps its text at, in px (the text layout's width: where its lines end), for the tests of the composer's gaps. */
    private fun textWidthOf(node: SemanticsNode): Any? {
        val action = node.config.getOrNull(androidx.compose.ui.semantics.SemanticsActions.GetTextLayoutResult)?.action ?: return JSONObject.NULL
        val results = ArrayList<androidx.compose.ui.text.TextLayoutResult>()
        return if (action(results)) results.firstOrNull()?.size?.width ?: JSONObject.NULL else JSONObject.NULL
    }

    /** Whether the node's text is cut off: the words need more width than the layout gives them (a squeezed pill wraps the rest of its word out of sight), or a line ends in an ellipsis (#870). */
    private fun textCutOf(node: SemanticsNode): Any? {
        val action = node.config.getOrNull(androidx.compose.ui.semantics.SemanticsActions.GetTextLayoutResult)?.action ?: return JSONObject.NULL
        val results = ArrayList<androidx.compose.ui.text.TextLayoutResult>()
        if (!action(results)) return JSONObject.NULL
        val layout = results.firstOrNull() ?: return JSONObject.NULL
        return layout.multiParagraph.maxIntrinsicWidth > layout.multiParagraph.width + 0.5f || (0 until layout.lineCount).any { layout.isLineEllipsized(it) }
    }

    /** The width the node's text needs laid out whole, in px (its max intrinsic width, before a constraint squeezes it), for the tests of cut-off labels. */
    private fun textIntrinsicWidthOf(node: SemanticsNode): Any? {
        val action = node.config.getOrNull(androidx.compose.ui.semantics.SemanticsActions.GetTextLayoutResult)?.action ?: return JSONObject.NULL
        val results = ArrayList<androidx.compose.ui.text.TextLayoutResult>()
        return if (action(results)) results.firstOrNull()?.multiParagraph?.maxIntrinsicWidth?.toDouble() ?: JSONObject.NULL else JSONObject.NULL
    }

    private fun textOf(node: SemanticsNode): String {
        val config = node.config
        config.getOrNull(SemanticsProperties.EditableText)?.let { return it.text }
        return config.getOrNull(SemanticsProperties.Text)?.joinToString("\n") { it.text } ?: ""
    }

    private fun describe(node: SemanticsNode): JSONObject {
        val config = node.config
        // What is visible of it: a row cut off by its list is reported (and tapped) where it can be seen.
        val box = boxOf(node)
        return JSONObject()
            .put("id", node.id)
            .put("tag", config.getOrNull(SemanticsProperties.TestTag) ?: if (config.getOrNull(SemanticsProperties.ContentDescription)?.firstOrNull() == "Close sheet") "sheet-scrim" else null)
            .put("text", textOf(node))
            .put("pane", paneOf[node])
            .put("description", config.getOrNull(SemanticsProperties.ContentDescription)?.joinToString(" "))
            .put("state", config.getOrNull(SemanticsProperties.StateDescription) ?: config.getOrNull(SemanticsProperties.ToggleableState)?.let { if (it == androidx.compose.ui.state.ToggleableState.On) "On" else "Off" } ?: config.getOrNull(SemanticsProperties.Selected)?.let { if (it) "On" else "Off" })
            .put("x", box.left).put("y", box.top)
            .put("width", box.width).put("height", box.height)
            .put("clickable", config.contains(SemanticsActions.OnClick))
            .put("editable", config.contains(SemanticsActions.SetText))
            .put("scrollable", config.contains(SemanticsActions.ScrollBy))
            .put("focused", config.getOrNull(SemanticsProperties.Focused) == true)
            .put("icon", config.getOrNull(dev.morpheus.app.ui.IconName))
            .put("send_state", config.getOrNull(dev.morpheus.app.ui.SendState))
            .put("enabled", !config.contains(SemanticsProperties.Disabled))
            .put("password", config.contains(SemanticsProperties.Password))
            .put("text_width", textWidthOf(node))
            .put("text_intrinsic_width", textIntrinsicWidthOf(node))
            .put("text_cut", textCutOf(node))
            .put("spans", spansOf(node))
    }

    /** The styles of a text node's annotated string, as `bold:0-4`, `italic`, `code`, `strike`, `underline` and `link` (UTF-16 offsets), so the tests can tell a formatted message from its marks. */
    private fun spansOf(node: SemanticsNode): JSONArray {
        val out = JSONArray()
        val text = node.config.getOrNull(SemanticsProperties.Text)?.firstOrNull() ?: return out
        for (span in text.spanStyles) {
            val range = "${span.start}-${span.end}"
            val style = span.item
            if (style.fontWeight == androidx.compose.ui.text.font.FontWeight.Bold) out.put("bold:$range")
            if (style.fontStyle == androidx.compose.ui.text.font.FontStyle.Italic) out.put("italic:$range")
            if (style.fontFamily == androidx.compose.ui.text.font.FontFamily.Monospace) out.put("code:$range")
            style.textDecoration?.let {
                if (it.contains(androidx.compose.ui.text.style.TextDecoration.LineThrough)) out.put("strike:$range")
                if (it.contains(androidx.compose.ui.text.style.TextDecoration.Underline)) out.put("underline:$range")
            }
        }
        for (link in text.getStringAnnotations("URL", 0, text.length)) out.put("link:${link.start}-${link.end}")
        for (inline in text.getStringAnnotations("androidx.compose.foundation.text.inlineContent", 0, text.length)) out.put("emote:${inline.start}-${inline.end}")
        return out
    }

    private fun find(request: JSONObject): SemanticsNode {
        val tag = request.optString("tag").ifEmpty { null }
        val text = request.optString("text").ifEmpty { null }
        val all = nodes()
        return (if (tag != null) all.firstOrNull { it.config.getOrNull(SemanticsProperties.TestTag) == tag }
        else all.firstOrNull { textOf(it).contains(text ?: "") })
            ?: error("no element ${tag?.let { "tagged $it" } ?: "with text \"$text\""}")
    }

    private fun click(node: SemanticsNode): Boolean {
        val action = node.config.getOrNull(SemanticsActions.OnClick)?.action
        if (action != null) return action() ?: true
        val box = boxOf(node)
        tap(box.center.x, box.center.y)
        return true
    }

    // ---- touches

    /** The window a touch at (x, y) goes to: a dialog over the activity takes every touch (it is modal), a popup the ones on it. */
    private fun windowAt(x: Float, y: Float): View {
        val all = windows()
        all.lastOrNull { it.modal }?.let { return it.view }
        for (win in all.reversed()) {
            if (win.view === root()) break
            if (!win.touchable) continue
            val hit = win.root.semanticsOwner.rootSemanticsNode.let { r -> r.children.any { c -> c.boundsInWindow.translate(win.dx.toFloat(), win.dy.toFloat()).contains(androidx.compose.ui.geometry.Offset(x, y)) } }
            if (hit) return win.view
        }
        return root() ?: error("no window")
    }

    /** The window a gesture's DOWN went to: the rest of the finger's events go there too, as on a phone, even when a sheet opens over it mid-press. */
    private var gestureWindow: View? = null

    private fun touch(action: Int, down: Long, x: Float, y: Float, eventAt: Long? = null) = onMain { dispatchTouch(action, down, x, y, eventAt) }

    /** One touch event, on the main thread (several in one block reach the app inside one frame, as a 120 Hz screen's do). */
    private fun dispatchTouch(action: Int, down: Long, x: Float, y: Float, eventAt: Long? = null) {
        val view = if (action == MotionEvent.ACTION_DOWN || gestureWindow?.isAttachedToWindow != true) windowAt(x, y).also { gestureWindow = it } else gestureWindow!!
        val at = IntArray(2).also { view.getLocationOnScreen(it) }
        val event = MotionEvent.obtain(down, eventAt ?: SystemClock.uptimeMillis(), action, x - at[0], y - at[1], 0)
        event.source = android.view.InputDevice.SOURCE_TOUCHSCREEN
        view.dispatchTouchEvent(event)
        event.recycle()
    }

    /**
     * A drag whose moves come in bursts: `per_frame` moves of `dx` pixels dispatched back to back inside one frame, then a frame, for `frames`
     * frames, after a first move of `lead` pixels (the touch slop). Returns, after each frame, how far the finger is and where the left edge of
     * the node tagged `tag` is: a page that follows the finger moves by what the finger moved, however many moves came in the frame. The finger
     * lifts after `rest` ms when `lift` is set, otherwise the gesture is left for [burstEnd].
     */
    private fun burst(request: JSONObject): org.json.JSONArray {
        val (x0, y0) = request.getDouble("x").toFloat() to request.getDouble("y").toFloat()
        val dx = request.getDouble("dx").toFloat()
        val lead = request.optDouble("lead", 0.0).toFloat()
        val per = request.optInt("per_frame", 4)
        val frames = request.optInt("frames", 5)
        val tag = request.getString("tag")
        val down = SystemClock.uptimeMillis()
        var finger = x0
        val out = org.json.JSONArray()
        touch(MotionEvent.ACTION_DOWN, down, x0, y0)
        afterFrames(1)
        finger += lead
        touch(MotionEvent.ACTION_MOVE, down, finger, y0)
        afterFrames(2)
        val left = { onMain { nodes().firstOrNull { it.config.getOrNull(SemanticsProperties.TestTag) == tag }?.boundsInWindow?.left } }
        var last = left()
        for (frame in 1..frames) {
            val from = finger
            onMain { repeat(per) { finger += dx; dispatchTouch(MotionEvent.ACTION_MOVE, down, finger, y0) } }
            afterFrames(2)
            val at = left()
            out.put(JSONObject().put("frame", frame).put("finger", (finger - from).toDouble()).put("moved", if (at != null && last != null) (at - last).toDouble() else JSONObject.NULL))
            last = at
        }
        Thread.sleep(request.optLong("rest", 150))
        if (request.optBoolean("lift", true)) touch(MotionEvent.ACTION_UP, down, finger, y0)
        return out
    }

    /** Something with this tag (or, for `text:`, with this text in it) is on the screen. */
    private fun visible(what: String): Boolean = onMain {
        val shown = if (what.startsWith("text:")) nodes().firstOrNull { it.boundsInWindow.height > 0f && textOf(it).contains(what.removePrefix("text:")) }
        else nodes().firstOrNull { it.config.getOrNull(SemanticsProperties.TestTag) == what }
        shown != null && shown.boundsInWindow.height > 0f
    }

    private fun afterFrames(count: Int) {
        val done = java.util.concurrent.CountDownLatch(1)
        var left = count
        main.post {
            val choreographer = android.view.Choreographer.getInstance()
            choreographer.postFrameCallback(object : android.view.Choreographer.FrameCallback {
                override fun doFrame(frameTimeNanos: Long) {
                    if (--left <= 0) done.countDown() else choreographer.postFrameCallback(this)
                }
            })
        }
        done.await(2, java.util.concurrent.TimeUnit.SECONDS)
    }

    private fun timed(request: JSONObject): JSONObject {
        val until = request.optString("until").ifEmpty { null }
        val gone = request.optString("gone").ifEmpty { null }
        val timeout = request.optLong("timeout_ms", 5000)
        val point: Pair<Float, Float>? = if (request.optBoolean("back")) null else if (request.has("x")) request.getDouble("x").toFloat() to request.getDouble("y").toFloat() else onMain { boxOf(find(request)).center.let { it.x to it.y } }
        val down = SystemClock.uptimeMillis()
        var start: Long
        if (point == null) {
            start = SystemClock.uptimeMillis()
            onMain { pressBack() }
        } else {
            touch(MotionEvent.ACTION_DOWN, down, point.first, point.second)
            Thread.sleep(80) // a human tap lasts about this long
            start = SystemClock.uptimeMillis()
            touch(MotionEvent.ACTION_UP, down, point.first, point.second)
        }
        val deadline = start + timeout
        while (SystemClock.uptimeMillis() < deadline) {
            val ok = if (until != null) visible(until) else if (gone != null) !visible(gone) else true
            if (ok) {
                afterFrames(1)
                return JSONObject().put("ms", SystemClock.uptimeMillis() - start).put("at", start).put("ok", true)
            }
            Thread.sleep(2)
        }
        return JSONObject().put("ms", timeout).put("ok", false)
    }

    private fun tap(x: Float, y: Float) {
        val down = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, down, x, y)
        Thread.sleep(40)
        touch(MotionEvent.ACTION_UP, down, x, y)
    }

    /** The system back, as the gesture or the button sends it: to the window over the activity (a sheet, an alert) if there is one, else the activity. Runs on the main thread. */
    private fun pressBack() {
        windows().lastOrNull { it.over && it.touchable }?.let { win ->
            // The window's own back dispatcher (from API 33 a dialog gets no back key, the system calls its callback).
            val dispatcher = win.view.findViewTreeOnBackPressedDispatcherOwner()?.onBackPressedDispatcher
            if (dispatcher != null) { dispatcher.onBackPressed(); return }
        }
        (activity as? androidx.activity.ComponentActivity)?.onBackPressedDispatcher?.onBackPressed() ?: error("no window")
    }

    private fun tapAt(x: Float, y: Float) {
        val down = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, down, x, y)
        Thread.sleep(30)
        touch(MotionEvent.ACTION_UP, down, x, y)
    }

    /**
     * A double tap (down and up, then a second down within `gap` ms) whose second finger stays down and drags to the last
     * point: Android's double-tap-drag, which selects the word under the finger and extends the selection while it moves.
     */
    private fun doubleTapDrag(x1: Float, y1: Float, x2: Float, y2: Float, gap: Long, hold: Long, ms: Long) {
        tapAt(x1, y1)
        Thread.sleep(gap)
        val down = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, down, x1, y1)
        Thread.sleep(hold)
        val steps = 12
        for (i in 1..steps) {
            Thread.sleep(ms / steps)
            touch(MotionEvent.ACTION_MOVE, down, x1 + (x2 - x1) * i / steps, y1 + (y2 - y1) * i / steps)
        }
        Thread.sleep(150)
        touch(MotionEvent.ACTION_UP, down, x2, y2)
    }

    /** One touch that goes through the points in turn (down at the first, up at the last), settling a moment at each turn. */
    private fun swipePath(points: List<Pair<Float, Float>>, ms: Long) {
        val down = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, down, points[0].first, points[0].second)
        for (leg in 1 until points.size) {
            val (a, b) = points[leg - 1] to points[leg]
            for (i in 1..8) {
                Thread.sleep(ms / 8)
                touch(MotionEvent.ACTION_MOVE, down, a.first + (b.first - a.first) * i / 8, a.second + (b.second - a.second) * i / 8)
            }
            Thread.sleep(80)
        }
        Thread.sleep(150)
        touch(MotionEvent.ACTION_UP, down, points.last().first, points.last().second)
    }

    private fun swipe(x1: Float, y1: Float, x2: Float, y2: Float, ms: Long, fling: Boolean, hold: Long, rest: Long = 150, exactTimestamps: Boolean = false, steps: Int = 12) {
        val down = SystemClock.uptimeMillis()
        AppState.touchDownAt = down
        AppState.sheetAt = 0
        AppState.sheetRowsAt = 0
        touch(MotionEvent.ACTION_DOWN, down, x1, y1)
        // Held still after the touch-down first: a long press, then the drag.
        if (hold > 0) Thread.sleep(hold)
        for (i in 1..steps) {
            Thread.sleep(ms / steps)
            val eventAt = if (exactTimestamps) down + ms * i / steps else null
            touch(MotionEvent.ACTION_MOVE, down, x1 + (x2 - x1) * i / steps, y1 + (y2 - y1) * i / steps, eventAt)
        }
        // Held still a moment before lifting: no fling, so a drag moves the
        // content by what it covers and no more.
        // A flick (`fling`) lifts while still moving, so the content gets the finger's velocity.
        if (!fling) Thread.sleep(rest)
        touch(MotionEvent.ACTION_UP, down, x2, y2, if (exactTimestamps) down + ms else null)
    }

    companion object {
        const val PORT = 47100
        private const val TAG = "MorpheusBridge"
    }
}

/** The longest time between two frames since the last reset: a stall of the main thread shows here (the e2e reads it). */
object FrameWatch {
    @Volatile
    var max: Long = 0

    /** Frames since the reset, and how many came more than two refresh intervals after the one before (dropped frames). */
    @Volatile
    var frames: Int = 0

    @Volatile
    var janks: Int = 0

    private var last = 0L
    private var running = false

    fun reset() {
        max = 0
        frames = 0
        janks = 0
        last = 0
        start()
    }

    private fun start() {
        if (running) return
        running = true
        val choreographer = android.view.Choreographer.getInstance()
        choreographer.postFrameCallback(object : android.view.Choreographer.FrameCallback {
            override fun doFrame(frameTimeNanos: Long) {
                val now = frameTimeNanos / 1_000_000
                if (last != 0L && now - last > max) max = now - last
                if (last != 0L) { frames++; if (now - last > 34) janks++ }
                last = now
                choreographer.postFrameCallback(this)
            }
        })
    }
}
