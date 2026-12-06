package dev.morpheus.app.ui

import android.content.Context
import android.os.Handler
import android.os.Looper
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executors

/** Reads a QR code out of a greyscale (luminance) frame with ZXing (no Google Play services), giving back the code's raw bytes (#760). */
object QrDecoder {
    /** The bytes of the QR code in the frame, or null. `rowStride` is the distance between rows (a camera plane can be padded). */
    fun decode(luma: ByteArray, width: Int, height: Int, rowStride: Int = width): ByteArray? {
        if (width <= 0 || height <= 0 || rowStride < width || luma.size < rowStride * (height - 1) + width) return null
        val reader = MultiFormatReader().apply {
            setHints(
                mapOf(
                    DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
                    DecodeHintType.TRY_HARDER to true,
                    // One char per byte, so the text keeps the code's bytes exactly. BYTE_SEGMENTS alone would drop the
                    // run the encoder made alphanumeric mode (a desktop's code starts with "MATRIX").
                    DecodeHintType.CHARACTER_SET to "ISO-8859-1",
                ),
            )
        }
        val source = PlanarYUVLuminanceSource(luma, rowStride, height, 0, 0, width, height, false)
        for (candidate in listOf(source, source.invert())) {
            val result = try {
                reader.decodeWithState(BinaryBitmap(HybridBinarizer(candidate)))
            } catch (_: Exception) {
                null
            } ?: continue
            val text = result.text
            // A code that names a charset (an ECI, which a desktop's code has not) can give characters above 255.
            return if (text.any { it.code > 0xFF }) text.toByteArray(Charsets.UTF_8) else text.toByteArray(Charsets.ISO_8859_1)
        }
        return null
    }
}

/** Where a code that was seen goes: the open scanner sheet's handler. The camera's analyser and the e2e bridge's frames both come through [offer]. */
object QrScanBus {
    private val main = Handler(Looper.getMainLooper())

    @Volatile
    private var handler: ((ByteArray) -> Unit)? = null

    fun attach(h: ((ByteArray) -> Unit)?) {
        handler = h
    }

    /** A frame of luminance from any source: decoded, and the code handed on. True when a code was in it. */
    fun offerFrame(luma: ByteArray, width: Int, height: Int, rowStride: Int = width): Boolean {
        val bytes = QrDecoder.decode(luma, width, height, rowStride) ?: return false
        offer(bytes)
        return true
    }

    fun offer(bytes: ByteArray) {
        val h = handler ?: return
        main.post { h(bytes) }
    }
}

/** The live camera (CameraX) with the analyser on it, filling its box. A camera that will not open says so through [onError]. */
@Composable
fun QrCameraPreview(modifier: Modifier = Modifier, onError: (String) -> Unit) {
    val context: Context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val failed by rememberUpdatedState(onError)
    var bound by remember { mutableStateOf(false) }
    val executor = remember { Executors.newSingleThreadExecutor() }
    val view = remember {
        PreviewView(context).apply { implementationMode = PreviewView.ImplementationMode.COMPATIBLE }
    }
    DisposableEffect(owner) {
        val future = ProcessCameraProvider.getInstance(context)
        var provider: ProcessCameraProvider? = null
        future.addListener(
            {
                try {
                    val p = future.get()
                    provider = p
                    val preview = Preview.Builder().build().also { it.setSurfaceProvider(view.surfaceProvider) }
                    val analysis = ImageAnalysis.Builder()
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .build()
                        .also { it.setAnalyzer(executor) { image -> analyse(image) } }
                    p.unbindAll()
                    p.bindToLifecycle(owner, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
                    bound = true
                } catch (e: Exception) {
                    failed(e.message ?: e.toString())
                }
            },
            ContextCompat.getMainExecutor(context),
        )
        onDispose {
            provider?.unbindAll()
            executor.shutdown()
        }
    }
    AndroidView({ view }, modifier.testTag(if (bound) "qr-camera-preview" else "qr-camera-opening"))
}

private fun analyse(image: ImageProxy) {
    try {
        val plane = image.planes[0]
        val buffer = plane.buffer
        val data = ByteArray(buffer.remaining()).also { buffer.get(it) }
        QrScanBus.offerFrame(data, image.width, image.height, plane.rowStride)
    } finally {
        image.close()
    }
}
