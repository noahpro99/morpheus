package dev.morpheus.app

import android.os.Bundle
import androidx.fragment.app.FragmentActivity
import androidx.activity.compose.setContent
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.ui.graphics.toArgb
import androidx.lifecycle.ViewModel
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.launch
import androidx.lifecycle.ViewModelProvider
import dev.morpheus.app.ui.MorpheusTheme
import dev.morpheus.app.ui.Root

class MainActivity : FragmentActivity() {
    private var modelMade = false
    private val model: AppModel by viewModels {
        object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : ViewModel> create(modelClass: Class<T>): T =
                AppModel((application as MorpheusApp).morpheus.also { AppState.mark("app model: making") }, application as MorpheusApp).also { modelMade = true; AppState.mark("app model made") } as T
        }
    }

    private val bluetooth = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()) { model.needBluetooth.value = false }
    private val microphone = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()) { model.microphoneAnswered(it) }

    override fun onCreate(savedInstanceState: Bundle?) {
        AppState.mark("activity: onCreate")
        super.onCreate(savedInstanceState)
        // Nothing here waits for the Rust core (it starts on a thread of its own, see MorpheusApp): the model is
        // made when the first frame composes, by when the core is usually up (#317).
        dev.morpheus.app.ui.MaterialYou.refresh(this)
        bars()
        setContent {
            val app = model
            androidx.compose.runtime.LaunchedEffect(Unit) {
                launch { app.calls.needCamera.collect { if (it) camera.launch(android.Manifest.permission.CAMERA) } }
                launch { app.calls.needProjection.collect { if (it) projection.launch(projectionIntent()) } }
                launch { app.needBluetooth.collect { if (it) bluetooth.launch("android.permission.BLUETOOTH_CONNECT") } }
                launch { app.needMicrophone.collect { if (it != null) microphone.launch(android.Manifest.permission.RECORD_AUDIO) } }
            }
            val light = dev.morpheus.app.ui.themeIsLight()
            // (onCreate set the dark bars already: only a change of look needs this again.)
            val appliedLight = androidx.compose.runtime.remember { booleanArrayOf(false) }
            androidx.compose.runtime.LaunchedEffect(light) {
                if (light == appliedLight[0]) return@LaunchedEffect
                appliedLight[0] = light
                bars()
            }
            // A call with video leaves into a small window when the app is left (#433).
            androidx.compose.runtime.LaunchedEffect(Unit) {
                // (#529: only when a video is what is watched: on the call screen or in the floating window; see watchedVideo.)
                kotlinx.coroutines.flow.combine(app.calls.snapshot, app.calls.hiddenVideo, app.calls.focusedKey) { s, hidden, focus -> s != null && dev.morpheus.app.ui.watchedVideo(s, hidden, focus) != null }.collect { armed -> videoCall = armed; dev.morpheus.app.AppState.pipArmed = armed; pipParams() }
            }
            androidx.compose.runtime.LaunchedEffect(Unit) { app.calls.pipRequests.collect { enterPip() } }
            AppState.mark("activity: setContent")
            MorpheusTheme { Root(app) }
        }
        // The push registration and the permission prompt wait until the first frame is up.
        if (savedInstanceState == null) android.os.Looper.myQueue().addIdleHandler {
            dev.morpheus.app.push.Push.start(this)
            false
        }
        if (savedInstanceState == null) ShareInbox.receive(this, intent)
        handleSsoRedirect(intent)
        openRoomOf(intent)
    }

    /**
     * Edge to edge (#863): the status bar and the navigation bar are fully transparent, with no contrast scrim of the system's, and
     * their icons take the light or dark look of the screen beneath them. Every screen draws its own background under them.
     */
    private fun bars() {
        val light = dev.morpheus.app.ui.themeIsLight()
        val style = if (light) {
            SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT)
        } else {
            SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        }
        enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
        if (android.os.Build.VERSION.SDK_INT >= 29) {
            window.isStatusBarContrastEnforced = false
            window.isNavigationBarContrastEnforced = false
        }
        window.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(dev.morpheus.app.ui.themeBackground().toArgb()))
    }

    private var videoCall = false

    /** The small window's parameters: 16 by 9, taking the whole window as its source (a smooth change into it, #529), and on Android 12 entering by itself when a video is watched. */
    private fun pipBuilder(): android.app.PictureInPictureParams.Builder {
        val whole = android.graphics.Rect().also { this.window.decorView.getGlobalVisibleRect(it) }
        return android.app.PictureInPictureParams.Builder().setAspectRatio(android.util.Rational(16, 9)).setSourceRectHint(whole)
    }

    private fun pipParams() {
        val b = pipBuilder()
        if (android.os.Build.VERSION.SDK_INT >= 31) b.setAutoEnterEnabled(videoCall)
        try { setPictureInPictureParams(b.build()) } catch (_: Exception) {}
    }

    private fun enterPip() {
        try { enterPictureInPictureMode(pipBuilder().build()) } catch (_: Exception) {}
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (videoCall && !isInPictureInPictureMode) enterPip()
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: android.content.res.Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        if (modelMade) model.calls.setPip(isInPictureInPictureMode)
    }

    private val camera = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()) { model.calls.cameraAnswered(it) }
    private val projection = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult()) { model.calls.projectionAnswered(it.resultCode, it.data) }

    /** The system's dialog for capturing the screen: the whole screen only where Android lets the app say so (14 and up). */
    private fun projectionIntent(): android.content.Intent {
        val manager = getSystemService(android.media.projection.MediaProjectionManager::class.java)
        return if (android.os.Build.VERSION.SDK_INT >= 34) manager.createScreenCaptureIntent(android.media.projection.MediaProjectionConfig.createConfigForDefaultDisplay()) else manager.createScreenCaptureIntent()
    }

    override fun onStop() {
        super.onStop()
        // The lock-after clock starts when the app is left, and an unlocked chat left past its time closes while away (#935).
        if (modelMade) model.appBackgrounded() else AppState.setAppForeground(false)
        // The camera is for a call on screen: it stops when the app is left, unless picture-in-picture keeps the call in view.
        if (modelMade && !isInPictureInPictureMode) model.calls.appLeft()
    }

    override fun onStart() {
        super.onStart()
        // (The first start has nothing to bring back: the model is not made yet.)
        if (modelMade) {
            model.appForegrounded()
            model.calls.appBack()
            model.ringModel.onScreen()
            // A push app may have been installed while away (#685): re-check the background-notifications warning.
            model.refreshPushSetup()
        } else AppState.setAppForeground(true)
    }

    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        ShareInbox.receive(this, intent)
        handleSsoRedirect(intent)
        openRoomOf(intent)
    }

    /**
     * Single sign-on came back to us (#686): `morpheus://sso?loginToken=...`. The `loginToken` query parameter is
     * extracted ([SsoRedirect.loginToken]) and completes account login ([AppModel.onSsoRedirect] ->
     * `morpheus.loginToken`), restoring the app rather than sitting on a frozen loopback redirect.
     */
    private fun handleSsoRedirect(intent: android.content.Intent?) {
        if (intent?.action != android.content.Intent.ACTION_VIEW) return
        val url = intent.dataString ?: return
        if (!SsoRedirect.isSsoRedirect(url)) return
        val loginToken = SsoRedirect.loginToken(url) ?: return
        model.onSsoRedirect(loginToken)
    }

    /** A tap on a notification names the room to show. */
    private fun openRoomOf(intent: android.content.Intent?) {
        intent?.getStringExtra(Ringer.EXTRA_RING)?.let {
            // A ring that fills the screen shows over the lock screen.
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        }
        intent?.getStringExtra(Ringer.EXTRA_ANSWER)?.let { model.answerWhenSignedIn(it, intent.getStringExtra(Ringer.EXTRA_ANSWER_NAME).orEmpty()) }
        intent?.getStringExtra(dev.morpheus.app.push.Push.EXTRA_ROOM)?.let { model.openRoomWhenKnown(it) }
        // `morpheus://sso` is the single sign-on redirect ([handleSsoRedirect]), not a Matrix link to open.
        if (intent?.action == android.content.Intent.ACTION_VIEW) intent.dataString?.takeIf { !SsoRedirect.isSsoRedirect(it) }?.let { model.openLinkWhenSignedIn(it) }
    }
}
