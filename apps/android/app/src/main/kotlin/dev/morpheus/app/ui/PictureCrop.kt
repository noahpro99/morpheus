package dev.morpheus.app.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import dev.morpheus.app.RoomHooks
import dev.morpheus.app.read
import kotlinx.coroutines.launch

// The picture a page takes for itself (#880, #927): the phone's picker, and the crop in a square frame over the page it was opened
// from — a picker, not a settings page, so it keeps the crop's own controls (the Settings pages' rules do not reach it).

/**
 * A picture in a square frame to drag and zoom (the desktop's crop: `view_model::crop` through ffi). "Use" hands back
 * the square as a PNG; "Cancel" drops the picture.
 */
@Composable
private fun CropPicture(frame: uniffi.morpheus_ffi.CropFrame, onUse: (ByteArray) -> Unit, onCancel: () -> Unit) {
    val bitmap = remember(frame) {
        val bytes = frame.picture()
        android.graphics.BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
    }
    var tick by remember { mutableIntStateOf(0) }
    var framePx by remember { mutableFloatStateOf(1f) }
    val scope = rememberCoroutineScope()
    Column(Modifier.testTag("crop"), verticalArrangement = Arrangement.spacedBy(Space.md)) {
        Text(t("Drag the picture and zoom to choose what shows."), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        SurfaceBox(
            Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
                .clip(androidx.compose.foundation.shape.CircleShape)
                .onSizeChanged { framePx = it.width.toFloat() }
                .pointerInput(frame) {
                    detectDragGestures { change, drag ->
                        change.consume()
                        frame.panBy(drag.x, drag.y, framePx)
                        tick++
                    }
                }
                .testTag("crop-frame"),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
        ) {
            tick
            if (bitmap != null) {
                val offset = frame.offset(framePx)
                val shown = frame.shownSize(framePx)
                androidx.compose.foundation.Image(
                    bitmap, null,
                    Modifier
                        .offset { androidx.compose.ui.unit.IntOffset(offset.x.toInt(), offset.y.toInt()) }
                        .requiredSize(with(androidx.compose.ui.platform.LocalDensity.current) { shown.x.toDp() }, with(androidx.compose.ui.platform.LocalDensity.current) { shown.y.toDp() }),
                    contentScale = androidx.compose.ui.layout.ContentScale.FillBounds,
                )
            }
        }
        androidx.compose.material3.Slider(frame.zoomFraction().also { tick }, { frame.setZoomFraction(it); tick++ }, Modifier.testTag("crop-zoom"))
        Row(horizontalArrangement = Arrangement.spacedBy(Space.md)) {
            Button({ scope.launch { onUse(frame.cut()) } }, Modifier.testTag("crop-use")) { Text(t("Use this picture")) }
            TextButton(onCancel, Modifier.testTag("crop-cancel")) { Text(t("Cancel")) }
        }
    }
}

/** What a page does with a picture the person chose: the crop first, then the square. */
@Composable
internal fun rememberPicturePicker(onSquare: (ByteArray) -> Unit): PicturePicker {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var frame by remember { mutableStateOf<uniffi.morpheus_ffi.CropFrame?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val take: (ByteArray) -> Unit = { bytes ->
        val opened = uniffi.morpheus_ffi.openCrop(bytes)
        if (opened == null) error = t("That file is not a picture Morpheus can show.") else { frame = opened; error = null }
    }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) scope.launch { context.read(uri)?.let { take(it.bytes) } }
    }
    androidx.compose.runtime.DisposableEffect(Unit) {
        RoomHooks.picture = { _, bytes -> take(bytes) }
        onDispose { RoomHooks.picture = null }
    }
    return PicturePicker({ launcher.launch("image/*") }, frame, error, { frame = null }) { bytes -> frame = null; onSquare(bytes) }
}

internal class PicturePicker(val pick: () -> Unit, val frame: uniffi.morpheus_ffi.CropFrame?, val error: String?, val cancel: () -> Unit, val use: (ByteArray) -> Unit) {
    @Composable
    fun Show() {
        error?.let { Text(it, Modifier.testTag("page-error"), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
        frame?.let { CropPicture(it, use, cancel) }
    }
}
