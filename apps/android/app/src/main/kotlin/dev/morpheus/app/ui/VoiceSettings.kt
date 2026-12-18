package dev.morpheus.app.ui

import android.graphics.BitmapFactory
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.material3.Slider
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import dev.morpheus.app.MicTest
import dev.morpheus.app.MorpheusApp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.morpheus_ffi.cameraPreviewFrame
import uniffi.morpheus_ffi.cameraPreviewStart
import uniffi.morpheus_ffi.cameraPreviewStop

/**
 * Settings, Voice & Video (#442, #443): the camera shown before a call, the microphone's test with its level and its
 * volume, and the volume of each person you chose one for. The speaker has no volume of the app's (the volume keys are
 * the system's, #496); where the sound goes is picked in a call, from its speaker button.
 */
@Composable
internal fun VoicePage(app: AppModel, t: (String) -> String) {
    val inCall = app.calls.snapshot.collectAsState().value != null
    Column(Modifier.fillMaxWidth().testTag("voice-page"), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
        // Ordered for the thumb (#902): the microphone (its volume and test) and noise suppression are what a call
        // mostly needs, at the bottom; the camera, sensitivity and screen-share quality above them, and the volumes
        // kept for people (the least used) at the top.
        // The core lists the page from the lowest up; it is drawn from the top down.
        for (section in rememberScreen("settings:VoiceVideo").topDown()) when (section.id) {
            "kept-people" -> KeptPeople(app, t)
            "share-size", "share-fps" -> ScreenShareQuality(app, section)
            "camera" -> CameraCheck(app, t, inCall)
            "sensitivity" -> InputSensitivity(app, t)
            "noise" -> NoiseSuppression(app, t)
            "microphone" -> MicCheck(app, t, inCall)
        }
    }
}

@Composable
private fun CameraCheck(app: AppModel, t: (String) -> String, inCall: Boolean) {
    val context = LocalContext.current
    var on by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf(false) }
    var flips by remember { androidx.compose.runtime.mutableIntStateOf(0) }
    fun begin() {
        (context.applicationContext as MorpheusApp).camera
        failed = !cameraPreviewStart()
        on = !failed
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted -> if (granted) begin() else failed = true }
    DisposableEffect(Unit) { onDispose { cameraPreviewStop() } }
    // The camera is let go when the app leaves the screen too.
    val owner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    DisposableEffect(owner) {
        val watch = androidx.lifecycle.LifecycleEventObserver { _, event -> if (event == androidx.lifecycle.Lifecycle.Event.ON_STOP && on) { cameraPreviewStop(); on = false } }
        owner.lifecycle.addObserver(watch)
        onDispose { owner.lifecycle.removeObserver(watch) }
    }
    val camera = rememberScreen("settings:VoiceVideo", *listOfNotNull(if (inCall) "in-call" else null, if (on) "camera-on" else null, if (app.calls.canFlipCamera) "can-flip-camera" else null).toTypedArray()).part("camera")
    CoreGroup(camera) {
    if (inCall) {
        val busy = camera.row("camera-preview-busy")
        SettingsInfoRow(busy.label, "camera-preview-busy-row", headlineTag = busy.id, leading = leadingOf(busy))
    } else {
        CoreRow(
            camera.row("camera-preview"),
            onClick = {
                if (on) { cameraPreviewStop(); on = false }
                else if (androidx.core.content.ContextCompat.checkSelfPermission(context, android.Manifest.permission.CAMERA) == android.content.pm.PackageManager.PERMISSION_GRANTED) begin()
                else ask.launch(android.Manifest.permission.CAMERA)
            },
        )
        if (on && app.calls.canFlipCamera) CoreRow(camera.row("camera-preview-flip")) { app.calls.flipCamera(); flips++ }
    }
    }
    if (inCall) return
    if (failed) SettingsNote(t("The camera could not be opened."), tag = "camera-preview-failed", error = true)
    if (on) {
        var picture by remember { mutableStateOf<ImageBitmap?>(null) }
        LaunchedEffect(Unit) {
            var seen = -1L
            while (true) {
                val frame = withContext(Dispatchers.Default) { cameraPreviewFrame() }
                if (frame != null && frame.seq.toLong() != seen) {
                    seen = frame.seq.toLong()
                    picture = withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(frame.jpeg, 0, frame.jpeg.size)?.asImageBitmap() }
                }
                delay(100)
            }
        }
        val shown = picture
        Surface(Modifier.padding(horizontal = Space.lg).fillMaxWidth().height(220.dp).clip(RoundedCornerShape(Radius.card)), color = MaterialTheme.colorScheme.outlineVariant) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                if (shown != null) Image(shown, t("Camera preview"), Modifier.fillMaxWidth().testTag("camera-preview-picture"), contentScale = ContentScale.Fit)
                else Text("…", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
            }
        }
    }
}

@Composable
private fun MicCheck(app: AppModel, t: (String) -> String, inCall: Boolean) {
    val context = LocalContext.current
    var volume by remember { mutableFloatStateOf(app.calls.volumes().input) }
    val test = remember { MicTest { volume } }
    var on by remember { mutableStateOf(false) }
    var level by remember { mutableFloatStateOf(0f) }
    fun begin() { test.start(); on = true }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted -> if (granted) begin() }
    DisposableEffect(Unit) { MicTestState.current = test; onDispose { test.stop(); MicTestState.current = null } }
    val owner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    DisposableEffect(owner) {
        val watch = androidx.lifecycle.LifecycleEventObserver { _, event -> if (event == androidx.lifecycle.Lifecycle.Event.ON_STOP && on) { test.stop(); on = false } }
        owner.lifecycle.addObserver(watch)
        onDispose { owner.lifecycle.removeObserver(watch) }
    }
    LaunchedEffect(on) {
        while (on) {
            level = test.level
            if (!test.running) on = false
            delay(50)
        }
        level = 0f
    }
    val mic = rememberScreen("settings:VoiceVideo", *listOfNotNull(if (inCall) "in-call" else null, if (on) "mic-on" else null).toTypedArray()).part("microphone")
    CoreGroup(mic) {
    VolumeRow(mic.row("input-volume").label, "input-volume", volume) { volume = it; app.calls.setInputVolume(it) }
    if (inCall) {
        val busy = mic.row("mic-test-busy")
        SettingsInfoRow(busy.label, "mic-test-busy-row", headlineTag = busy.id, leading = leadingOf(busy))
    } else {
        CoreRow(
            mic.row("mic-test"),
            onClick = {
                if (on) { test.stop(); on = false }
                else if (androidx.core.content.ContextCompat.checkSelfPermission(context, android.Manifest.permission.RECORD_AUDIO) == android.content.pm.PackageManager.PERMISSION_GRANTED) begin()
                else ask.launch(android.Manifest.permission.RECORD_AUDIO)
            },
        )
        mic.row("mic-test-meter").let { meter -> SettingsMeter(meter.label, level, "${Math.round(level * 100)}%", meter.id, "mic-test-level", supporting = meter.supporting) }
    }
    }
    if (inCall) return
    test.problem?.let { SettingsNote(it, tag = "mic-test-failed", error = true) }
}

/** What the debug bridge reads of the running test. */
object MicTestState {
    @Volatile var current: MicTest? = null
}

/** The people this account gave a volume: each a row to change it again (the volume and silenced for me), kept as in a call. */
@Composable
private fun KeptPeople(app: AppModel, t: (String) -> String) {
    val people = remember { app.morpheus.keptPeople() }
    val names by dev.morpheus.app.People.names.collectAsState()
    if (people.isEmpty()) {
        SettingsTitle(t("People"))
        SettingsNote(t("Open a person's volume in a call and it is kept here."), tag = "kept-people-none")
        return
    }
    for (person in people) {
        LaunchedEffect(person.userId) { dev.morpheus.app.People.want(person.userId) }
        val local = person.userId.trimStart('@').substringBefore(':')
        var volume by remember(person.userId) { mutableFloatStateOf(person.volume) }
        var muted by remember(person.userId) { mutableStateOf(person.muted) }
        SettingsGroup(dev.morpheus.app.People.nameOf(person.userId, names), "kept-$local") {
            VolumeRow(t("Volume"), "kept-voice-$local", person.volume) { volume = it; app.calls.setPersonVolume(person.userId, it, muted) }
            ToggleRow(t("Muted for me"), muted, "kept-mute-$local") { _ -> muted = !muted; app.calls.setPersonVolume(person.userId, volume, muted) }
        }
    }
}

/**
 * Noise suppression (#434, #531): Off, Standard (the phone's own, WebRTC's) or Strong (DeepFilterNet 3, the desktop's model, run on the microphone the app captures),
 * for the microphone of the next call; a call going keeps what it began with.
 */
@Composable
private fun NoiseSuppression(app: AppModel, t: (String) -> String) {
    var choices by remember { mutableStateOf(app.calls.noiseChoices()) }
    val inCall = app.calls.snapshot.collectAsState().value != null
    CoreGroup(rememberScreen("settings:VoiceVideo").part("noise")) {
    for (choice in choices) {
        ChoiceRow(choice.label, choice.selected, "noise-${choice.key}", supporting = choice.about) {
            app.calls.setNoiseChoice(choice.key)
            choices = app.calls.noiseChoices()
        }
    }
    }
    // A call going made its microphone before this changed: say so (what it uses is what the call began with).
    val applied = if (inCall) app.calls.noiseApplied() else null
    if (applied != null && applied != choices.firstOrNull { it.selected }?.key) SettingsNote(t("This call keeps the setting it started with."), tag = "noise-suppression-next")
}

/** The shared screen's quality (#544): the size (720p, 1080p, Source) and the frame rate, two groups (#879), kept, used by the next share. */
@Composable
private fun ScreenShareQuality(app: AppModel, section: uniffi.morpheus_ffi.ScreenSection) {
    var sizes by remember { mutableStateOf(app.morpheus.shareResolutions()) }
    var rates by remember { mutableStateOf(app.morpheus.shareFrameRates()) }
    CoreGroup(section) {
        if (section.id == "share-size") {
            for (size in sizes) ChoiceRow(size.label, size.selected, "share-size-${size.key}") { app.morpheus.setShareResolution(size.key); sizes = app.morpheus.shareResolutions() }
        } else {
            for (rate in rates) ChoiceRow(rate.label, rate.selected, "share-fps-${rate.key}") { app.morpheus.setShareFrameRate(rate.key.toUInt()); rates = app.morpheus.shareFrameRates() }
        }
    }
}

/**
 * Input sensitivity (#545): the voice gate of the desktop's Voice & Video. The threshold is found automatically, or set (down to Off), and the
 * mic is let through above it in the next call, with the live level of the microphone test beside it. A phone starts with it off.
 */
@Composable
private fun InputSensitivity(app: AppModel, t: (String) -> String) {
    var kept by remember { mutableStateOf(app.morpheus.inputSensitivity()) }
    var db by remember { mutableFloatStateOf(kept.thresholdDb) }
    var heard by remember { mutableFloatStateOf(-100f) }
    LaunchedEffect(Unit) {
        while (true) {
            heard = MicTestState.current?.takeIf { it.running }?.levelDb ?: -100f
            delay(100)
        }
    }
    val gate = rememberScreen("settings:VoiceVideo").part("sensitivity")
    val threshold = gate.row("gate-threshold")
    val level = gate.row("gate-meter")
    CoreGroup(gate) {
        CoreToggle(gate.row("gate-auto"), kept.auto) { on ->
            app.morpheus.setInputSensitivity(on, db); kept = app.morpheus.inputSensitivity()
        }
        if (!kept.auto) {
            SettingsSlider(threshold.label, db, { db = it }, -100f..0f, if (db <= -99.5f) t("Off") else "${Math.round(db)} dB", "gate-threshold", "gate-threshold-value", onFinished = { app.morpheus.setInputSensitivity(false, db); kept = app.morpheus.inputSensitivity() })
        }
        // The microphone test's level, against the threshold: grey where the voice is not let through.
        SettingsMeter(
            level.label, (heard + 100f) / 100f, if (heard > -99f) "${Math.round(heard)} dB" else "—", level.id, "gate-level",
            supporting = if (heard > -99f) null else level.supporting,
            marker = if (kept.auto) null else (db + 100f) / 100f,
            muted = !kept.auto && db > heard,
        )
    }
}
