package dev.morpheus.app

import android.content.Context
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Build
import dev.morpheus.app.ui.t
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.CallHandle
import uniffi.morpheus_ffi.CallListener
import uniffi.morpheus_ffi.CallPhase
import uniffi.morpheus_ffi.CallSnapshot
import uniffi.morpheus_ffi.Morpheus

/**
 * The call this account is in (one at a time). The call itself runs in Rust
 * (crates/ffi `calls`: signalling, media, who speaks, who is watched); this
 * keeps its latest [CallSnapshot], the speaker route, and the foreground
 * service that keeps the microphone working with the app in the background.
 */
class CallModel(private val morpheus: Morpheus, private val context: Context) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    init {
        CallSounds.audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    }

    /** The microphone, captured here while a call cleans it with the strong noise model (#531). */
    val micPump = MicPump()

    private val _snapshot = MutableStateFlow<CallSnapshot?>(null)

    /** What the call screen shows; null when there is no call. */
    val snapshot: StateFlow<CallSnapshot?> = _snapshot.asStateFlow()

    /** The full-screen call is open (otherwise a bar shows where the call is going). */
    private val _open = MutableStateFlow(false)
    val open: StateFlow<Boolean> = _open.asStateFlow()

    private val _pip = MutableStateFlow(false)

    /** The app is in a small picture-in-picture window (#433): the call shows only its main picture. */
    val pip: StateFlow<Boolean> = _pip.asStateFlow()

    private val _pipRequests = kotlinx.coroutines.flow.MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** The call screen asks the activity to enter picture-in-picture. */
    val pipRequests: kotlinx.coroutines.flow.SharedFlow<Unit> = _pipRequests
    fun enterPip() { _pipRequests.tryEmit(Unit) }

    private val _spot = MutableStateFlow(dev.morpheus.app.ui.FloatSpot(right = true, yFraction = 0.6f))

    /** Where the floating call window (#528, #532) rests: a side and a height, kept while the app runs and across its screens. */
    val floatSpot: StateFlow<dev.morpheus.app.ui.FloatSpot> = _spot.asStateFlow()
    fun setFloatSpot(spot: dev.morpheus.app.ui.FloatSpot) { _spot.value = spot }

    fun setPip(on: Boolean) { _pip.value = on; AppState.pip = on }

    private val _speaker = MutableStateFlow(true)

    /** The call plays from the loudspeaker (Discord-style) rather than the earpiece. */
    val speaker: StateFlow<Boolean> = _speaker.asStateFlow()

    private var handle: CallHandle? = null

    /** The room's icon (the server's for a channel, the room's own else), fetched once when the call joins (#867). */
    @Volatile private var picture: ByteArray? = null

    /** Whether a room is a direct message (set by the app model): only a DM rings, so only a DM has a ringback (#439). */
    var isDm: (String) -> Boolean = { false }

    /** The signed-in user's profile from the app model, for immediate avatar display (#672). */
    var ownProfile: (() -> uniffi.morpheus_ffi.OwnProfile?)? = null
    private var ringingSince: Long? = null
    private var lastRingback: Long? = null
    private var routed = false

    /** Hang-up was asked and the call is leaving in the background (#597): nothing it says brings the screen back. */
    @Volatile private var hangingUp = false

    /** A tick when the call is let go (a swipe down released, or back): the floating window measures how long until it is seen (#632). */
    private val _gesture = MutableStateFlow(0L)
    val gesture: StateFlow<Long> = _gesture.asStateFlow()
    fun letGo() {
        val now = android.os.SystemClock.elapsedRealtime()
        AppState.gestureAt = now
        AppState.floatVisibleMs = -1
        _gesture.value = now
    }

    private val _reopened = MutableStateFlow(0)
    val reopened: StateFlow<Int> = _reopened.asStateFlow()

    /** The floating window was tapped: the call opens again, and a slide that was taking its screen away stops (#632). */
    fun reopen() {
        _releasing.value = false
        show(true)
        _reopened.value++
    }

    private val _releasing = MutableStateFlow(false)

    /** The call screen is sliding away after a swipe down was let go: the floating window is already there beneath it (#597). */
    val releasing: StateFlow<Boolean> = _releasing.asStateFlow()
    fun releasing(on: Boolean) { _releasing.value = on }

    /** The room of the call going, or null. */
    val roomId: String? get() = _snapshot.value?.roomId

    fun join(roomId: String, roomName: String) {
    LeftCalls.clear(roomId)
        AppState.hangupAt = 0
        hangingUp = false
        if (_snapshot.value?.roomId == roomId && _snapshot.value?.phase != CallPhase.ENDED && _snapshot.value?.phase != CallPhase.FAILED) {
            _open.value = true
            return
        }
        // The call screen is up at once, joining; the first snapshot from the call replaces this (the screen waited for it, a third of a second on a phone).
        // Issue #672: immediately use known local profile picture so it never flashes a letter while connecting.
        val own = ownProfile?.invoke()
        val ownUserId = own?.userId ?: morpheus.account()?.userId.orEmpty()
        val ownName = own?.name ?: ownUserId.trimStart('@').substringBefore(':')
        val ownAvatar = own?.avatar
        val initialCards = if (ownUserId.isNotEmpty()) {
            listOf(uniffi.morpheus_ffi.CallCard(ownUserId, uniffi.morpheus_ffi.CardKind.PERSON, ownUserId, ownName, ownAvatar, false, false, null, false, emptyList(), null, ""))
        } else emptyList()
        val initialPeople = if (ownUserId.isNotEmpty()) {
            listOf(uniffi.morpheus_ffi.CallPerson(ownUserId, ownName, ownAvatar, true, false, false, false, false, false, false, true))
        } else emptyList()
        _snapshot.value = CallSnapshot(roomId, roomName, CallPhase.JOINING, null, false, false, false, uniffi.morpheus_ffi.callCanSendVideo(), uniffi.morpheus_ffi.callCanShareScreen(), initialPeople, initialCards, 0u, null)
        _open.value = true
        AppState.screen = "call"
        scope.launch {
            handle?.let { it.leave() }
            current = this@CallModel
            // The notification shows the room's picture (its server's for a channel), or its letter (#867).
            picture = try {
                morpheus.callPicture(roomId)?.icon
            } catch (e: Exception) {
                android.util.Log.w("MorpheusCalls", "the call's picture could not be had: $e")
                null
            }
            CallService.update(context, roomId, roomName, picture = picture)
            _open.value = true
            AppState.screen = "call"
            val listener = object : CallListener {
                override fun onCall(snapshot: CallSnapshot) {
                    scope.launch { changed(snapshot) }
                }
            }
            try {
                handle = morpheus.joinCall(roomId, listener)
                // A hang-up can come while the join is starting (the join suspends: the screen is already up and says
                // JOINING): the call it made then leaves too, and nothing of it comes back (#843).
                if (hangingUp && _snapshot.value == null) {
                    val joined = handle
                    ended()
                    _snapshot.value = null; _focused.value = null
                    joined?.leave()
                }
            } catch (e: Exception) {
                CallService.update(context, "", "")
                _open.value = false
                _snapshot.value = failure(roomId, roomName, e.sentence())
                releaseRoute()
            }
        }
    }

    private fun failure(roomId: String, roomName: String, why: String) = CallSnapshot(
        roomId, roomName, CallPhase.FAILED, why, false, false, false, uniffi.morpheus_ffi.callCanSendVideo(), uniffi.morpheus_ffi.callCanShareScreen(), emptyList(), emptyList(), 0u, null,
    )

    private fun changed(snapshot: CallSnapshot) {
        // Hung up from here: the call is already gone from the screen, whatever the call says on its way out.
        if (hangingUp) return
        val before = _snapshot.value
        val own = ownProfile?.invoke()
        val enriched = if (snapshot.phase == CallPhase.JOINING && own != null) {
            val cards = snapshot.cards.map { card ->
                if (card.userId == own.userId && card.avatar == null && own.avatar != null) {
                    uniffi.morpheus_ffi.CallCard(card.key, card.kind, card.userId, if (card.name == card.userId.trimStart('@').substringBefore(':')) own.name else card.name, own.avatar, card.speaking, card.alert, card.feed, card.streamMuted, card.watchers, card.watchersMore, card.watchedBy)
                } else card
            }
            val people = snapshot.people.map { person ->
                if (person.me && person.avatar == null && own.avatar != null) {
                    uniffi.morpheus_ffi.CallPerson(person.userId, if (person.name == person.userId.trimStart('@').substringBefore(':')) own.name else person.name, own.avatar, person.me, person.speaking, person.muted, person.deafened, person.alert, person.camera, person.screen, person.connecting)
                } else person
            }
            CallSnapshot(snapshot.roomId, snapshot.roomName, snapshot.phase, snapshot.error, snapshot.muted, snapshot.deafened, snapshot.camera, snapshot.canSendVideo, snapshot.canShareScreen, people, cards, snapshot.watchers, snapshot.startedMs)
        } else snapshot
        _snapshot.value = enriched
        CallSounds.changed(before, snapshot)
        if (snapshot.phase == CallPhase.ENDED || snapshot.phase == CallPhase.FAILED) LeftCalls.mark(snapshot.roomId)
        speakers.value = snapshot.roomId to snapshot.people.filter { it.speaking }.map { it.userId }.toSet()
        ringbackStep(snapshot)
        val sharingNow = snapshot.people.any { it.me && it.screen }
        val wasSharing = Streamer.sharing
        if (Streamer.sharing != sharingNow) { Streamer.sharing = sharingNow; Streamer.update(morpheus) }
        if (wasSharing && !sharingNow) {
            screenShare.stop()
            refreshCallNotification()
        }
        if (snapshot.phase == CallPhase.CONNECTED) micPump.start() else if (snapshot.phase == CallPhase.ENDED || snapshot.phase == CallPhase.FAILED) micPump.stop()
        // The notification's Mute and Deafen say what the call is now.
        if (before != null && (before.muted != snapshot.muted || before.deafened != snapshot.deafened) && snapshot.phase != CallPhase.ENDED) {
            CallService.update(context, snapshot.roomId, snapshot.roomName, snapshot.muted, snapshot.deafened, picture)
        }
        if (snapshot.phase == CallPhase.CONNECTED && !routed) {
            routed = true
            seedOutput()
            watchDevices()
        }
        if (snapshot.phase == CallPhase.ENDED) {
            ended()
            if (before?.roomId == null || before.roomId == snapshot.roomId) releaseRoute() // not when another call has taken over
        }
    }

    /** The ringback repeats while this call rings the other person: connected, in a DM, nobody else there. */
    private fun ringbackStep(snapshot: CallSnapshot) {
        val out = snapshot.phase == CallPhase.CONNECTED && isDm(snapshot.roomId) && snapshot.people.none { !it.me }
        if (!out) { ringingSince = null; lastRingback = null; return }
        if (ringingSince != null) return
        val since = System.currentTimeMillis()
        ringingSince = since
        scope.launch {
            while (_snapshot.value?.let { it.roomId == snapshot.roomId && it.phase == CallPhase.CONNECTED && it.people.none { p -> !p.me } } == true && ringingSince == since) {
                val elapsed = System.currentTimeMillis() - since
                if (CallSounds.ringbackDue(true, elapsed, lastRingback?.let { it - since })) {
                    lastRingback = since + elapsed
                    CallSounds.play("ringback")
                }
                kotlinx.coroutines.delay(500)
                if (elapsed > 31_000) break
            }
        }
    }

    /** The audio route the call set goes back to the system, once no call has audio (#599: a device set for the call, speaker, earpiece or headset, would stay chosen after it). */
    fun releaseRoute() {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
                audioManager?.clearCommunicationDevice()
                communicationSet = null
            }
        } catch (e: Exception) {
            android.util.Log.w("MorpheusCalls", "error releasing audio route: $e")
        }
    }

    private fun ended() {
        routed = false
        unwatchDevices()
        speakers.value = "" to emptySet()
        _hidden.value = emptySet()
        handle = null
        screenShare.stop()
        CallService.update(context, "", "")
        picture = null
        _open.value = false
        if (AppState.screen == "call") AppState.screen = "signed-in"
        current = null
    }

    fun show(open: Boolean) {
        _open.value = open
        AppState.screen = if (open) "call" else "signed-in"
    }

    fun toggleMute() = handle?.toggleMute()
    fun toggleDeafen() = handle?.toggleDeafen()
    /** Asked of the activity: the camera permission, before the camera is turned on. */
    val needCamera = MutableStateFlow(false)

    private var cameraPaused = false

    /** The camera button: on (asking for the permission first when it is not allowed) or off. */
    fun toggleCamera() {
        val on = _snapshot.value?.camera == true
        cameraPaused = false
        if (on) {
            handle?.setCamera(false)
        } else if (cameraAllowed()) {
            handle?.setCamera(true)
        } else {
            needCamera.value = true
        }
    }

    fun cameraAnswered(granted: Boolean) {
        needCamera.value = false
        if (granted) handle?.setCamera(true)
    }

    // ---- sharing the screen (#432)

    /** Asked of the activity: the system's permission dialog for capturing the screen. */
    val needProjection = MutableStateFlow(false)
    private var projectionResult: Pair<Int, android.content.Intent>? = null

    private val screenShare get() = (context.applicationContext as MorpheusApp).screen

    /** The share button: ends the share, or asks the system for the permission first. */
    fun toggleScreenShare() {
        if (_snapshot.value?.people?.any { it.me && it.screen } == true) stopScreenShare() else needProjection.value = true
    }

    /** The system answered: with its permission the foreground service starts, and the capture follows once it is up. */
    fun projectionAnswered(resultCode: Int, data: android.content.Intent?) {
        needProjection.value = false
        if (resultCode != android.app.Activity.RESULT_OK || data == null) return
        projectionResult = resultCode to data
        ScreenShareService.start(context)
    }

    /** The service is in the foreground (the system requires it before the projection is taken): capture and send. */
    fun projectionServiceUp() {
        val (code, data) = projectionResult ?: return
        projectionResult = null
        try {
            screenShare.take(code, data)
            handle?.setScreenShare(true)
        } catch (e: Exception) {
            android.util.Log.w("MorpheusCalls", "screen share did not start: $e")
            screenShare.stop()
            ScreenShareService.stop(context)
        }
    }

    fun stopScreenShare() {
        handle?.setScreenShare(false)
        screenShare.stop()
        refreshCallNotification()
    }

    /** The system ended the capture (its chip, another app taking the screen): the call stops sending it. */
    fun screenEnded() {
        handle?.setScreenShare(false)
        screenShare.stop()
        refreshCallNotification()
    }

    fun refreshCallNotification() {
        _snapshot.value?.let { snapshot ->
            if (snapshot.phase != CallPhase.ENDED && snapshot.roomId.isNotEmpty()) {
                CallService.update(context, snapshot.roomId, snapshot.roomName, snapshot.muted, snapshot.deafened, picture)
            }
        }
    }

    private fun cameraAllowed() = androidx.core.content.ContextCompat.checkSelfPermission(context, android.Manifest.permission.CAMERA) == android.content.pm.PackageManager.PERMISSION_GRANTED

    /** The app left the screen (not into picture-in-picture): the camera stops, and comes back with the app. */
    fun appLeft() {
        if (_snapshot.value?.camera == true) {
            cameraPaused = true
            handle?.setCamera(false)
        }
    }

    fun appBack() {
        if (cameraPaused) {
            cameraPaused = false
            if (cameraAllowed()) handle?.setCamera(true)
        }
    }

    /** The other camera (front or back), when the phone has both. */
    val canFlipCamera: Boolean get() = (context.applicationContext as MorpheusApp).camera.canSwitch()

    fun flipCamera() = (context.applicationContext as MorpheusApp).camera.flip()
    /** Watch or stop watching a shared screen: a card's key (one device's share) or a user ID (all of that person's). */
    fun watch(share: String, on: Boolean) = handle?.watch(share, on)

    /** People to ask into the call (#438, #803): friends first, then DM contacts. */
    suspend fun peopleSuggestions() = morpheus.peopleSuggestions("")

    /** Ask a friend into the call of [roomId]: a DM's own invite, or a message with the channel's link. */
    suspend fun invite(roomId: String, userId: String) = morpheus.inviteToCall(roomId, userId)
    fun frame(feed: String) = handle?.frame(feed)

    private val _hidden = MutableStateFlow<Set<String>>(emptySet())

    /** People whose camera is hidden on their card for now (#436): nothing of it is downloaded. */
    val hiddenVideo: StateFlow<Set<String>> = _hidden.asStateFlow()

    private val _focused = MutableStateFlow<String?>(null)

    /** The card focused on the call screen (#949): it is what the floating window and the picture-in-picture window show, and the call screen comes back focused on it. */
    val focusedKey: StateFlow<String?> = _focused.asStateFlow()
    fun focus(key: String?) { _focused.value = key }

    fun toggleHideVideo(userId: String) {
        val hide = userId !in _hidden.value
        _hidden.value = if (hide) _hidden.value + userId else _hidden.value - userId
        handle?.hideVideo(userId, hide)
    }

    /** How loud `userId`'s shared screen plays for me (0 to 2), or silent for me alone when [muted]; kept and applied now. */
    fun setStreamVolume(userId: String, volume: Float, muted: Boolean) {
        morpheus.keepStreamVolume(userId, volume, muted)
        handle?.setStreamVolume(userId, if (muted) 0f else volume)
    }

    fun hangUp() {
        AppState.floatAfterHangup = false
        AppState.hangupAt = android.os.SystemClock.elapsedRealtime()
        // A hang-up ends the call even while it is still starting: the join, when its handle comes, leaves it (#843).
        hangingUp = true
        val call = handle
        _snapshot.value?.roomId?.let { LeftCalls.mark(it) }
        if (call == null) {
            // A call that never got its handle (the join failed before it started): ending it still ends the call, its
            // service and the room it was in, not only its screen (#843).
            ended()
            _snapshot.value = null; _focused.value = null
            return
        }
        // The screen does not wait for the call to leave over the network (#597): the call is gone from it now, and leaves in the background.
        if (_snapshot.value?.phase == CallPhase.CONNECTED) CallSounds.play("leave")
        micPump.stop()
        if (Streamer.sharing) { Streamer.sharing = false; Streamer.update(morpheus) }
        ended()
        _snapshot.value = null; _focused.value = null
        scope.launch {
            call.leave()
            // Its audio is released now; a call joined in the meantime (a quick re-join) keeps its own device.
            if (_snapshot.value == null && handle == null) releaseRoute()
        }
    }

    /** Dismiss a call screen that says the call failed. */
    fun dismiss() {
        if (_snapshot.value?.phase == CallPhase.FAILED) {
            _snapshot.value = null; _focused.value = null
            _open.value = false
            CallService.update(context, "", "")
            if (AppState.screen == "call") AppState.screen = "signed-in"
        }
    }

    // ---- volumes (kept by the Rust core, as the desktop keeps them)

    fun personVolume(userId: String) = morpheus.personVolume(userId)

    /** How loud `userId`'s voice plays for me (0 to 2), or silent for me alone when [muted]; kept and applied now. */
    fun setPersonVolume(userId: String, volume: Float, muted: Boolean) {
        morpheus.keepPersonVolume(userId, volume, muted)
        handle?.setPersonVolume(userId, if (muted) 0f else volume)
    }

    fun volumes() = morpheus.callVolumes()

    /** Noise suppression (#434): kept, and used by the microphone of the next call; a call going keeps what it began with. */
    fun noiseChoices() = morpheus.noiseChoices()
    fun setNoiseChoice(key: String) = morpheus.setNoiseChoice(key)

    /** What the call going made its microphone with: `off`, `standard` or `strong`; null outside a call. */
    fun noiseApplied(): String? = morpheus.appliedNoiseChoice()
    fun noiseSuppressionApplied(): Boolean? = noiseApplied()?.let { it != "off" }
    fun setInputVolume(volume: Float) = morpheus.setCallInputVolume(volume)

    fun setOutputVolume(volume: Float) {
        morpheus.setCallOutputVolume(volume)
        handle?.setOutputVolume(volume)
    }

    // ---- where the sound goes

    /** A place the call's sound can go: the phone's loudspeaker or earpiece, or a headset. */
    data class Route(val key: String, val label: String, val on: Boolean, val kind: String = key)


    private var picked: String? = null

    /** The places to pick from now (a headset appears when it is plugged in or connected). */
    fun routes(): List<Route> {
        val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        // What was picked from here is what is chosen at once (the system switches later); with nothing picked the system's device says.
        val now = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) audio.communicationDevice else null
        val ids = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) audio.availableCommunicationDevices.map { "device-${it.id}" }.toSet() else emptySet()
        if (picked?.startsWith("device-") == true && picked != FAKE_DEVICE && picked !in ids) picked = null
        val chosen = picked ?: when {
            now == null -> if (_speaker.value) "speaker" else "earpiece"
            now.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> "speaker"
            now.type == AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> "earpiece"
            else -> "device-${now.id}"
        }
        val out = mutableListOf(
            Route("speaker", t("Loudspeaker"), chosen == "speaker"),
            Route("earpiece", t("Earpiece"), chosen == "earpiece"),
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            for (d in audio.availableCommunicationDevices) {
                val label = when (d.type) {
                    AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET -> d.productName.toString().ifBlank { t("Bluetooth") }
                    AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES -> t("Headphones")
                    AudioDeviceInfo.TYPE_USB_HEADSET, AudioDeviceInfo.TYPE_USB_DEVICE -> d.productName.toString().ifBlank { t("USB headset") }
                    else -> continue
                }
                out += Route("device-${d.id}", label, chosen == "device-${d.id}", when (d.type) {
                    AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET -> "bluetooth"
                    AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES -> "headphones"
                    else -> "usb"
                })
            }
        }
        AppState.fakeOutput?.let { kind -> out += Route(FAKE_DEVICE, t("Headset"), chosen == FAKE_DEVICE, kind) }
        return out
    }

    /** Send the call's sound to [key] (one of [routes]); a headset carries the microphone too. */
    fun chooseRoute(key: String) {
        picked = key
        when (key) {
            "speaker" -> { _speaker.value = true; route(true) }
            "earpiece" -> { _speaker.value = false; route(false) }
            FAKE_DEVICE -> {}
            else -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
                audio.availableCommunicationDevices.firstOrNull { "device-${it.id}" == key }?.let { audio.setCommunicationDevice(it); communicationSet = it.id }
            }
        }
    }

    /** The headsets connected now, key to kind (the made-up one of the debug bridge included). */
    private fun headsets(): Map<String, String> {
        val out = linkedMapOf<String, String>()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
            for (d in audio.availableCommunicationDevices) if (isExternal(d.type)) out["device-${d.id}"] = kindOf(d.type)
        }
        AppState.fakeOutput?.let { out[FAKE_DEVICE] = it }
        return out
    }

    private var seenHeadsets = emptySet<String>()
    private var deviceCallback: android.media.AudioDeviceCallback? = null

    /** Earbuds that connect during the call take it, one that goes hands it back to the phone (#816). */
    fun followDevices() {
        val now = headsets()
        val change = RoutePolicy.follow(seenHeadsets, now, picked)
        seenHeadsets = now.keys
        when (change) {
            is RoutePolicy.Change.To -> chooseRoute(change.key)
            RoutePolicy.Change.Phone -> { picked = null; route(_speaker.value) }
            RoutePolicy.Change.Same -> {}
        }
    }

    private fun watchDevices() {
        seenHeadsets = headsets().keys
        if (deviceCallback != null) return
        val callback = object : android.media.AudioDeviceCallback() {
            override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>) = followDevices()
            override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>) = followDevices()
        }
        deviceCallback = callback
        (context.getSystemService(Context.AUDIO_SERVICE) as AudioManager).registerAudioDeviceCallback(callback, android.os.Handler(android.os.Looper.getMainLooper()))
    }

    private fun unwatchDevices() {
        deviceCallback?.let { (context.getSystemService(Context.AUDIO_SERVICE) as AudioManager).unregisterAudioDeviceCallback(it) }
        deviceCallback = null
    }

    private fun kindOf(type: Int) = when (type) {
        AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET -> "bluetooth"
        AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES -> "headphones"
        else -> "usb"
    }

    fun toggleSpeaker() {
        picked = null
        _speaker.value = !_speaker.value
        route(_speaker.value)
    }

    /**
     * The call starts on the device the system already plays to (#599): a headset, Bluetooth or wired, as the person picked in Android;
     * with none connected, the loudspeaker. The picker in the call changes it for this call.
     */
    private fun seedOutput() {
        if (AppState.fakeOutput != null) { picked = FAKE_DEVICE; return }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
            val external = audio.availableCommunicationDevices.filter { isExternal(it.type) }.minByOrNull { RoutePolicy.rank(kindOf(it.type)) ?: 9 } ?: audio.communicationDevice?.takeIf { isExternal(it.type) }
            if (external != null) {
                picked = "device-${external.id}"
                audio.setCommunicationDevice(external)
                communicationSet = external.id
                return
            }
        }
        route(_speaker.value)
    }

    /** Sound to the loudspeaker or the earpiece. */
    private fun route(loud: Boolean) {
        val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val wanted = if (loud) AudioDeviceInfo.TYPE_BUILTIN_SPEAKER else AudioDeviceInfo.TYPE_BUILTIN_EARPIECE
            audio.availableCommunicationDevices.firstOrNull { it.type == wanted }?.let { audio.setCommunicationDevice(it); communicationSet = it.id }
        } else {
            @Suppress("DEPRECATION")
            audio.isSpeakerphoneOn = loud
        }
    }

    companion object {
        const val FAKE_DEVICE = "device-fake"

        /** The communication device this app asked the system for, until it gives it back (the platform reports its own default device when none is asked for, so this says whether the route is ours). */
        @Volatile var communicationSet: Int? = null

        /** Whether an audio device type is a headset the person plugged in or paired (not the phone's own loudspeaker or earpiece). */
        fun isExternal(type: Int) = when (type) {
            AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADSET,
            AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET, AudioDeviceInfo.TYPE_USB_DEVICE -> true
            else -> false
        }

        /** The call going, for the notification's Hang up. */
        @Volatile
        var current: CallModel? = null

        /** Who speaks in the call going, with its room (the channel list marks them, #441). */
        val speakers = MutableStateFlow("" to emptySet<String>())
    }
}
