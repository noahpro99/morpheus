package dev.morpheus.app

import dev.morpheus.app.ui.t
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.launchIn
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.Account
import uniffi.morpheus_ffi.Morpheus
import uniffi.morpheus_ffi.RoomItem
import uniffi.morpheus_ffi.Sidebar

/** Which screen the app is on. */
sealed interface Screen {
    fun name(): String = when (this) {
        Loading -> "loading"
        SignedOut -> "signed-out"
        is Restoring -> "restoring"
        is SignedIn -> "signed-in"
    }

    /** Looking for the last session. */
    data object Loading : Screen

    data object SignedOut : Screen

    /** A launch with a session: the last state is drawn from the cache while the session is restored (#309). */
    data class Restoring(val account: Account) : Screen

    data class SignedIn(val account: Account) : Screen
}

/** Signing in, restoring and signing out; the rest of the app lives under [Screen.SignedIn]. */
class AppModel(val morpheus: Morpheus, private val morpheusApp: MorpheusApp? = null) : ViewModel() {
    /** How many rooms whose timelines stay open for a swipe back (#901, #922). */
    private val KEPT_ROOMS = 4

    init {
        People.morpheus = morpheus
    }

    /** The call this account is in, if any (it outlives the screens). */
    val calls: CallModel = CallModel(morpheus, morpheusApp ?: error("an application")).also { call ->
        call.isDm = { id -> sidebar.value?.scopes?.firstOrNull { it.kind == uniffi.morpheus_ffi.ScopeKind.DMS }?.sections?.any { s -> s.rooms.any { it.id == id } } == true }
        call.ownProfile = { _own.value }
    }

    /** Calls ringing this account (a card on screen; the phone's notification away). */
    val ringModel = RingModel(morpheusApp ?: error("an application"))
    private var ringWatch: uniffi.morpheus_ffi.TaskHandle? = null

    /** Answer a ring: the call joins, and the ring is done. */
    fun answerRing(ring: uniffi.morpheus_ffi.IncomingRing) {
        ringModel.done(ring)
        startCall(ring.roomId, ring.caller)
    }

    fun declineRing(ring: uniffi.morpheus_ffi.IncomingRing) {
        ringModel.done(ring)
        viewModelScope.launch {
            try {
                morpheus.declineCall(ring.roomId, ring.notification)
            } catch (_: Exception) {
            }
        }
    }

    /** A notification's Answer: the call joins once the account is signed in. */
    private val pendingAnswer = MutableStateFlow<Pair<String, String>?>(null)

    fun answerWhenSignedIn(roomId: String, name: String) {
        pendingAnswer.value = roomId to name
    }

    /** Asked of the activity: the microphone permission, before a call joins. */
    val needMicrophone = MutableStateFlow<Pair<String, String>?>(null)
    /** Set once, the first time a call starts on Android 12+, to ask for Bluetooth: earbuds are only listed for the call with it (#816). */
    val needBluetooth = MutableStateFlow(false)

    /** A person's name for the call lists: their ID's local part until the profile comes. */
    fun nameOf(userId: String, known: Map<String, String>): String = People.nameOf(userId, known)
    val callNames: StateFlow<Map<String, String>> = People.names

    fun wantName(userId: String) = People.want(userId)

    /** Wakes the lock timer: a lock was just opened (the timer sleeps while none is open). */
    private val lockWake = kotlinx.coroutines.channels.Channel<Unit>(kotlinx.coroutines.channels.Channel.CONFLATED)
    fun locksChanged() {
        LockMarks.changed()
        lockWake.trySend(Unit)
    }

    /** The panes' room menu with this phone's wording: locking a chat uses the phone's own screen lock, not an app password. */
    fun androidRoomMenu(rows: List<uniffi.morpheus_ffi.MenuRow>): List<uniffi.morpheus_ffi.MenuRow> =
        rows.map { row -> if (row.id == "Lock with a password…") row.copy(id = "Lock with fingerprint…", label = t("Lock with fingerprint…")) else row }

    /** Time passed while the app was in the background: a room left open past the lock-after time closes now, and shows its blank lock screen. */
    fun appBackgrounded() {
        AppState.setAppForeground(false)
        roomsLocked(morpheus.lockTick(null))
    }

    fun appForegrounded() {
        AppState.setAppForeground(true)
        // Check the away time before looking at the room again (looking at it normally stops the clock).
        roomsLocked(morpheus.lockTick(null))
        locksChanged()
    }

    /** Close any open room the locks just closed, and put its blank lock screen over the lists. */
    private fun roomsLocked(closed: List<String>) {
        for (id in closed) lockOpenRoom(id)
    }

    private fun lockOpenRoom(roomId: String) {
        val room = _room.value ?: return
        if (room.id != roomId) return
        _room.value = null
        _warm.value = null
        _peeking.value = false
        keep("room", null)
        AppState.room = ""
        AppState.screen = _screen.value.name()
        _page.value = PageRequest("unlock", room.id, room.name)
    }

    /** After a lock was put on (or "Lock now"): if that room is the open one, it closes and asks for the phone's screen lock. */
    fun lockIfOpen(roomId: String) {
        if (_room.value?.id == roomId && morpheus.lockState(roomId).locked) lockOpenRoom(roomId)
    }

    /** Join the call in a room: after the microphone is allowed (asked first when it is not). */
    fun startCall(roomId: String, roomName: String) {
        val app = morpheusApp ?: return
        askBluetoothOnce(app)
        if (androidx.core.content.ContextCompat.checkSelfPermission(app, android.Manifest.permission.RECORD_AUDIO) == android.content.pm.PackageManager.PERMISSION_GRANTED) {
            calls.join(roomId, roomName)
        } else {
            needMicrophone.value = roomId to roomName
        }
    }

    private fun askBluetoothOnce(app: android.content.Context) {
        if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.S) return
        if (androidx.core.content.ContextCompat.checkSelfPermission(app, "android.permission.BLUETOOTH_CONNECT") == android.content.pm.PackageManager.PERMISSION_GRANTED) return
        val prefs = app.getSharedPreferences("ui-state", android.content.Context.MODE_PRIVATE)
        if (prefs.getBoolean("asked-bluetooth", false)) return
        prefs.edit().putBoolean("asked-bluetooth", true).apply()
        needBluetooth.value = true
    }

    fun microphoneAnswered(granted: Boolean) {
        val (roomId, roomName) = needMicrophone.value ?: return
        needMicrophone.value = null
        if (granted) calls.join(roomId, roomName)
    }

    /** A room a notification asked for; opened once the channel list has it. */
    private val pendingRoom = MutableStateFlow<String?>(null)

    fun openRoomWhenKnown(roomId: String) {
        pendingRoom.value = roomId
    }

    /** What the app keeps between launches: who, the tab, the server and the room that were open. */
    private val kept = morpheusApp?.getSharedPreferences("ui-state", android.content.Context.MODE_PRIVATE)
    private fun keep(key: String, value: String?) { kept?.edit()?.apply { if (value == null) remove(key) else putString(key, value) }?.apply() }

    // (pages are above)
    private val _screen = MutableStateFlow<Screen>(Screen.Loading)
    val screen: StateFlow<Screen> = _screen.asStateFlow()

    // Push setup onboarding (#685): no UnifiedPush distributor app installed -> background notifications are off.
    private val _needsPushSetup = MutableStateFlow(false)

    /** Signed in, no push distributor app installed, and the warning not dismissed: show the push-setup warning. */
    val needsPushSetup: StateFlow<Boolean> = _needsPushSetup.asStateFlow()

    /** Re-read whether a push distributor app is installed; re-checked on resume and after a distributor is added. */
    fun refreshPushSetup() {
        val app = morpheusApp ?: return
        val signedIn = _screen.value is Screen.SignedIn || _screen.value is Screen.Restoring
        val hasDistributor = dev.morpheus.app.push.Push.hasDistributor(app)
        _needsPushSetup.value = dev.morpheus.app.ui.shouldShowPushSetup(signedIn, hasDistributor, pushSetupDismissed())
    }

    /** The person chose "I'll do this later": remember it, stop warning. */
    fun dismissPushSetup() {
        kept?.edit()?.putBoolean(PUSH_SETUP_DISMISSED, true)?.apply()
        _needsPushSetup.value = false
    }

    private fun pushSetupDismissed(): Boolean = kept?.getBoolean(PUSH_SETUP_DISMISSED, false) ?: false

    /** Returns once the session is restored or signed in (a room opened from the cache waits for it). */
    suspend fun awaitSession() {
        _screen.first { it is Screen.SignedIn }
    }

    /** The room that is open, if one is. */
    private val _room = MutableStateFlow<RoomItem?>(null)
    val openRoom: StateFlow<RoomItem?> = _room.asStateFlow()

    // A room being pressed is composed off screen before the finger lifts, so the tap that opens it only has to slide it in (the first composition and
    // layout of a chat is most of what a tap waits for). It goes again if the press was not a tap.
    private val _warm = MutableStateFlow<RoomItem?>(null)
    val warmRoom: StateFlow<RoomItem?> = _warm.asStateFlow()

    fun warm(room: RoomItem) {
        // Never a locked room: composing it would load and expose its messages (to TalkBack, to a screenshot) before the password (#610).
        if (_room.value == null && AppState.warmEnabled && !morpheus.lockState(room.id).locked) _warm.value = room
    }

    fun cool() {
        _warm.value = null
    }

    /**
     * The rooms just left, their timelines still open (#922, #901): a chat that comes back (a swipe under the finger, a tap and
     * back) is the same chat with the rows it rested with. A timeline opened again for it starts from the newest page, so the
     * older rows it had loaded went away for a moment (and a date divider appeared at the page's start, the channel's "Today"),
     * under the finger's first move. Kept for the last few rooms; letting one go stops its Rust side.
     */
    private val keptRooms = object : java.util.LinkedHashMap<String, RoomModel>(8, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, RoomModel>): Boolean {
            if (size <= KEPT_ROOMS) return false
            eldest.value.close()
            return true
        }
    }

    /** The model of [room] (or of the thread on it), the one that was open if it still is: a chat drawn again keeps its rows (#922). */
    fun roomModel(room: RoomItem, threadRoot: String? = null): RoomModel {
        val key = room.id + "|" + (threadRoot ?: "")
        keptRooms[key]?.let { return it }
        val model = RoomModel(morpheus, room, threadRoot, ready = { awaitSession() })
        keptRooms[key] = model
        return model
    }

    /** Let every kept room go: another account is in front, or the app is short of memory (#901). */
    fun forgetRoomModels() {
        val models = keptRooms.values.toList()
        keptRooms.clear()
        models.forEach { it.close() }
    }

    /** Open a room; a locked one asks for its password first (a page), then opens through [openUnlocked]. */
    fun open(room: RoomItem) {
        if (morpheus.lockState(room.id).locked) {
            _page.value = PageRequest("unlock", room.id, room.name)
            return
        }
        openUnlocked(room)
    }

    fun openUnlocked(room: RoomItem) {
        slide.leaveSign = 0
        // A chat that opens (a tap or a peek) is not the one that was leaving: no keyboard space is kept for it (#835).
        slide.leavingInset = 0
        slide.leaving = false
        slide.listsQuiet = false
        _room.value = room
        keep("room", room.id)
        rememberRecent(room.id)
        // Opening a room reads it (#595): at once, as far as the list knows, from here (not from the screen: a quick back must not lose it).
        // The room's own receipt follows as its rows arrive. A chat that is only being peeked at (a swipe still under the finger, which may
        // turn back) is not read: [commitPeek] reads it if the finger lets go and it stays.
        if (!peekingNow) viewModelScope.launch { try { morpheus.readOpened(room.id) } catch (_: Exception) {} }
        val record = uniffi.morpheus_ffi.lastChatsOpened(_lastChats.value, room.id, room.isDm, if (room.isDm) null else serverOf(room.id))
        keep("last-chats", record)
        _lastChats.value = record
        // The room is in front of the person: its notification has been seen (#553).
        morpheusApp?.getSystemService(android.app.NotificationManager::class.java)?.cancel(room.id.hashCode())
        morpheusApp?.let { dev.morpheus.app.push.Push.forget(it, room.id) }
        AppState.room = room.id
        AppState.screen = "room"
    }

    private val _page = MutableStateFlow<PageRequest?>(null)

    /** The phone page a sheet item opened (invite, create, edit, privacy, reactions, report), drawn over the screen. */
    val page: StateFlow<PageRequest?> = _page.asStateFlow()

    fun openPage(request: PageRequest) {
        _page.value = request
    }

    fun closePage() {
        _page.value = null
    }

    private val _profile = MutableStateFlow<ProfileRequest?>(null)

    /** The profile sheet, if one is open: it opens at once with what is known and fills in as the card arrives (#488, #489). */
    val profile: StateFlow<ProfileRequest?> = _profile.asStateFlow()

    fun openProfile(userId: String, name: String, avatar: uniffi.morpheus_ffi.MediaHandle?, roomId: String? = null) {
        _profile.value = ProfileRequest(userId, name, avatar, roomId)
    }

    fun closeProfile() {
        _profile.value = null
    }

    private var sheetIds = 0
    private val _sheet = MutableStateFlow<SheetRequest?>(null)

    /** The long-press sheet, if one is open (every long press opens this one). */
    val sheet: StateFlow<SheetRequest?> = _sheet.asStateFlow()

    /**
     * Open the sheet with the rows `load` makes (the desktop's menu for the thing pressed). `onOutcome` is told what only
     * the screen can do (reply, edit, a reaction, delete). A tap that opens it (not a long press) has no haptic.
     */
    fun openSheet(
        title: String,
        longPress: Boolean = true,
        startFull: Boolean = false,
        quickReactions: List<String> = emptyList(),
        onOutcome: (uniffi.morpheus_ffi.MenuOutcome) -> Unit = {},
        /** Suspends until the menu should be built again (a pending message the server has now), then gives how; null never does. */
        refreshWhen: (suspend () -> (suspend () -> List<uniffi.morpheus_ffi.MenuRow>))? = null,
        load: suspend () -> List<uniffi.morpheus_ffi.MenuRow>,
    ) {
        viewModelScope.launch {
            val request = SheetRequest(++sheetIds, title, emptyList(), longPress, startFull, quickReactions, onOutcome, loading = true)
            _sheet.value = request
            try {
                request.rows = load()
                AppState.sheetRowsAt = android.os.SystemClock.uptimeMillis()
                request.loading = false
                if (refreshWhen != null) {
                    val reload = kotlinx.coroutines.withTimeoutOrNull(120_000) { refreshWhen() }
                    if (reload != null && _sheet.value === request) request.rows = reload()
                }
            } catch (e: Exception) {
                if (_sheet.value === request) _sheet.value = null
                _error.value = e.sentence()
            }
        }
    }

    // The menu of the room being pressed is asked for as the finger goes down, so its items are there when the long press opens the sheet (#554).
    private var menuPrefetch: Pair<String, kotlinx.coroutines.Deferred<List<uniffi.morpheus_ffi.MenuRow>>>? = null

    fun prefetchMenu(key: String, load: suspend () -> List<uniffi.morpheus_ffi.MenuRow>) {
        menuPrefetch?.second?.cancel()
        menuPrefetch = key to viewModelScope.async { load() }
    }

    suspend fun menu(key: String, load: suspend () -> List<uniffi.morpheus_ffi.MenuRow>): List<uniffi.morpheus_ffi.MenuRow> {
        val ready = menuPrefetch?.takeIf { it.first == key }
        menuPrefetch = null
        return ready?.second?.await() ?: load()
    }

    fun closeSheet() {
        _sheet.value = null
    }

    /** A quick reaction of a message sheet. */
    fun chooseReaction(key: String) {
        val request = _sheet.value ?: return
        closeSheet()
        request.onOutcome(uniffi.morpheus_ffi.MenuOutcome.React(key))
    }

    /** The row at `path` of the open sheet was chosen: do it here, or tell the screen. */
    fun chooseSheetItem(path: String) {
        val request = _sheet.value ?: return
        closeSheet()
        if (path == "reorder") { openReorder(); return }
        if (path.startsWith("reorder-channels:")) { openPage(PageRequest("channel-order", path.removePrefix("reorder-channels:"))); return }
        if (path == "select-messages") { request.onOutcome(uniffi.morpheus_ffi.MenuOutcome.Page("select-messages", "", "")); return }
        viewModelScope.launch {
            try {
                when (val outcome = morpheus.runMenuItem(path)) {
                    is uniffi.morpheus_ffi.MenuOutcome.Done -> { refreshRail(); _room.value?.id?.let { lockIfOpen(it) } }
                    is uniffi.morpheus_ffi.MenuOutcome.Copy -> {
                        val clipboard = morpheusApp?.getSystemService(android.content.Context.CLIPBOARD_SERVICE) as? android.content.ClipboardManager
                        clipboard?.setPrimaryClip(android.content.ClipData.newPlainText("", outcome.text))
                    }
                    is uniffi.morpheus_ffi.MenuOutcome.CopyImage -> {
                        val copied = morpheusApp?.copyImage(outcome.bytes, outcome.mime) == true
                        dev.morpheus.app.ui.Toasts.say(if (copied) t("Image copied") else t("Could not copy the image"), "image-copied")
                    }
                    is uniffi.morpheus_ffi.MenuOutcome.ShowTheme -> {
                        _themeCodeToTry.value = outcome.code
                        closeRoom() // Settings is under an open chat
                        openSettings()
                        openSettingsPage("Appearance")
                    }
                    is uniffi.morpheus_ffi.MenuOutcome.Leave -> leaveRoomUndoable(outcome.roomId, outcome.name)
                    is uniffi.morpheus_ffi.MenuOutcome.Switched -> accountChanged()
                    is uniffi.morpheus_ffi.MenuOutcome.AddAccount -> beginAddAccount()
                    is uniffi.morpheus_ffi.MenuOutcome.SignOut -> askSignOut()
                    is uniffi.morpheus_ffi.MenuOutcome.Page -> if (outcome.kind == "edit-profile") { openSettings(); openSettingsPage("Account", null) } else _page.value = PageRequest(outcome.kind, outcome.roomId, outcome.extra)
                    is uniffi.morpheus_ffi.MenuOutcome.NotYet -> _error.value = t("%{name} is not on the phone yet.", "name" to outcome.label)
                    else -> request.onOutcome(outcome)
                }
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    /** A theme code a message offered: Settings > Appearance has it ready to use (null once used or left). */
    private val _themeCodeToTry = MutableStateFlow<String?>(null)
    val themeCodeToTry: StateFlow<String?> = _themeCodeToTry.asStateFlow()

    fun themeCodeTried() {
        _themeCodeToTry.value = null
    }

    private val _settingsOpen = MutableStateFlow(false)
    val settingsOpen: StateFlow<Boolean> = _settingsOpen.asStateFlow()

    /** The Settings group open (`Account`, `Appearance`, ...), or null on the list of groups; the setting a search found. */
    private val _settingsPage = MutableStateFlow<String?>(null)
    val settingsPage: StateFlow<String?> = _settingsPage.asStateFlow()
    private val _settingsAnchor = MutableStateFlow<String?>(null)
    val settingsAnchor: StateFlow<String?> = _settingsAnchor.asStateFlow()

    /** The group last opened, for the session: the list marks it and a swipe left on the list brings it back (#613). */
    private val _lastSettingsPage = MutableStateFlow<String?>(null)
    val lastSettingsPage: StateFlow<String?> = _lastSettingsPage.asStateFlow()

    /** [animate] false when a swipe left already brought the page in under the finger (#1018): it is then at rest, not slid in again. */
    fun openSettingsPage(group: String?, anchor: String? = null, animate: Boolean = true) {
        AppState.settingsPageEnter = animate
        _settingsPage.value = group
        if (group != null) _lastSettingsPage.value = group
        _settingsAnchor.value = anchor
    }

    /** The Settings search (#631) is open over the Settings list: the quick switcher limited to settings. */
    private val _settingsSearch = MutableStateFlow(false)
    val settingsSearchOpen: StateFlow<Boolean> = _settingsSearch.asStateFlow()
    fun openSettingsSearch() { _settingsSearch.value = true }
    fun closeSettingsSearch() { _settingsSearch.value = false }

    // ---- first-run setup (#934) ------------------------------------------------------------
    // A device that has never been set up shows a short flow after its first sign-in: the theme, the layout,
    // your profile, notifications. The steps and the "seen" mark are Rust's (`view_model::onboarding`), shared
    // with the desktop; this draws them with the Settings rows. Reopening it from Settings > Help shows the
    // same overlay over Settings, not over the lists.

    private val _onboarding = MutableStateFlow<uniffi.morpheus_ffi.OnboardingStep?>(null)

    /** The setup step on screen, or null when the flow is closed. */
    val onboarding: StateFlow<uniffi.morpheus_ffi.OnboardingStep?> = _onboarding.asStateFlow()

    /** Whether the flow was opened from Settings > Help (it closes back onto Settings). */
    @Volatile var onboardingReopened = false
        private set

    /** Shows the flow after this sign-in when this device has never seen it. */
    fun maybeOpenOnboarding() {
        if (_onboarding.value != null) return
        if (morpheus.onboardingDue()) _onboarding.value = uniffi.morpheus_ffi.OnboardingStep.THEME
    }

    /** Settings > Help: show the flow again from the first step. */
    fun openOnboarding() {
        onboardingReopened = true
        _onboarding.value = uniffi.morpheus_ffi.OnboardingStep.THEME
    }

    /** The step on screen, if the flow is up. */
    fun onboardingStep(): uniffi.morpheus_ffi.OnboardingStep? = _onboarding.value

    /** Next: the following step, or the end of the flow after the last one. */
    fun onboardingNext() {
        val step = _onboarding.value ?: return
        val next = step.next(morpheus.onboardingSteps())
        if (next == null) finishOnboarding() else _onboarding.value = next
    }

    /** Back: the step before this one; nothing on the first. */
    fun onboardingBack() {
        val step = _onboarding.value ?: return
        _onboarding.value = step.previous(morpheus.onboardingSteps())
    }

    /** Skip / Set up later / Done: keep what was picked and land on the lists (or on Settings when reopened). */
    fun finishOnboarding() {
        if (_onboarding.value == null) return
        markOnboardingSeen()
        _onboarding.value = null
        onboardingReopened = false
    }

    /** The setup is done on this device, whatever is on screen (also the e2e harness's way past it). */
    fun markOnboardingSeen() {
        try { morpheus.markOnboardingSeen() } catch (_: Exception) {}
        _onboarding.value = null
        onboardingReopened = false
    }

    private fun uniffi.morpheus_ffi.OnboardingStep.previous(steps: List<uniffi.morpheus_ffi.OnboardingStep>): uniffi.morpheus_ffi.OnboardingStep? {
        val at = steps.indexOf(this)
        return if (at > 0) steps[at - 1] else null
    }

    private fun uniffi.morpheus_ffi.OnboardingStep.next(steps: List<uniffi.morpheus_ffi.OnboardingStep>): uniffi.morpheus_ffi.OnboardingStep? {
        val at = steps.indexOf(this)
        return if (at >= 0 && at + 1 < steps.size) steps[at + 1] else null
    }
    fun settingsSearch(query: String): List<uniffi.morpheus_ffi.SwitcherHit> = uniffi.morpheus_ffi.switcherSearchSettings(query)

    /** A hit of the Settings search: its page, scrolled to the setting (#626); the search closes, Back is Settings. */
    fun pickSettingsHit(hit: uniffi.morpheus_ffi.SwitcherHit) {
        closeSettingsSearch()
        if (hit.page.isNotEmpty()) openSettingsPage(hit.page, hit.anchor.ifEmpty { null })
    }

    /** [animate] false when a swipe already brought Settings in under the finger (#878): it is then at rest at once, not slid in again. */
    fun openSettings(animate: Boolean = true) {
        _settingsSearch.value = false
        AppState.settingsEnter = animate
        AppState.settingsUnderSeen = false
        _settingsPage.value = null
        _settingsOpen.value = true
        AppState.screen = "settings"
    }

    private val _bridgesOpen = MutableStateFlow(false)
    val bridgesOpen: StateFlow<Boolean> = _bridgesOpen.asStateFlow()

    fun openBridges() {
        _bridgesOpen.value = true
        AppState.screen = "bridges"
    }

    fun closeBridges() {
        _bridgesOpen.value = false
        AppState.screen = "settings"
    }

    fun closeSettings() {
        _settingsSearch.value = false
        // Back from a group is the list of groups.
        if (_settingsPage.value != null && !_bridgesOpen.value) {
            _settingsPage.value = null
            return
        }
        _bridgesOpen.value = false
        _settingsOpen.value = false
        AppState.screen = _screen.value.name()
    }

    /** The look in use (a theme, or a custom colour); the palette it makes is what every screen draws with. */
    private val _appearance = MutableStateFlow(morpheus.appearance().also { dev.morpheus.app.ui.applyTheme(it.palette) })
    val appearance: StateFlow<uniffi.morpheus_ffi.Appearance> = _appearance.asStateFlow()

    /** Left server rail and top-down lists layout (#655), kept on this device. */
    private val _leftRail = MutableStateFlow(
        kept?.getBoolean("left_rail", false) ?: false
    )
    val leftRail: StateFlow<Boolean> = _leftRail.asStateFlow()

    /** Chat bubbles (#894): messages as Material 3 bubbles, yours on the right; off is today's layout. Shared with the other apps. */
    private val _chatBubbles = MutableStateFlow(run { morpheus.startChatBubbles(); morpheus.chatBubbles() })
    val chatBubbles: StateFlow<Boolean> = _chatBubbles.asStateFlow()

    fun setChatBubbles(on: Boolean) {
        morpheus.setChatBubbles(on)
        _chatBubbles.value = morpheus.chatBubbles()
    }

    fun setLeftRail(on: Boolean) {
        kept?.edit()?.putBoolean("left_rail", on)?.apply()
        _leftRail.value = on
    }

    private val _uiZoom = MutableStateFlow(morpheus.uiZoom())

    /** The zoom of the app's sizes and text (#542), kept on this device. */
    val uiZoom: StateFlow<uniffi.morpheus_ffi.UiZoom> = _uiZoom.asStateFlow()

    /** A step up (1), down (-1) or back to 100% (0). */
    fun stepZoom(direction: Int) { _uiZoom.value = morpheus.stepUiZoom(direction) }

    fun useAppearance(look: uniffi.morpheus_ffi.Appearance) {
        dev.morpheus.app.ui.applyTheme(look.palette)
        _appearance.value = look
    }

    /** The language picked; screens read it so their words change with it. */
    private val _language = MutableStateFlow(run { morpheus.startLanguage(); morpheus.startClock(); dev.morpheus.app.ui.Words.morpheus = morpheus; dev.morpheus.app.ui.Words.changed(); morpheus.languageChoice() })
    val language: StateFlow<String> = _language.asStateFlow()

    fun useLanguage(code: String) {
        morpheus.setLanguage(code)
        dev.morpheus.app.ui.Words.changed()
        _language.value = code
    }

    /** The words for `key` in the language in use. */
    fun t(key: String): String = morpheus.translate(key)

    private val _reorderOpen = MutableStateFlow(false)
    val reorderOpen: StateFlow<Boolean> = _reorderOpen.asStateFlow()

    fun openReorder() {
        _reorderOpen.value = true
        refreshRail()
        AppState.screen = "reorder-servers"
    }

    fun closeReorder() {
        _reorderOpen.value = false
        AppState.screen = _screen.value.name()
    }

    private val _railRows = MutableStateFlow<List<uniffi.morpheus_ffi.RailRowItem>>(emptyList())

    /** The rail as the account keeps it: servers and folders of servers, in order. */
    val railRows: StateFlow<List<uniffi.morpheus_ffi.RailRowItem>> = _railRows.asStateFlow()

    fun refreshRail() {
        viewModelScope.launch {
            try {
                _railRows.value = morpheus.railRows()
            } catch (_: Exception) {
            }
        }
    }

    /** Change the account's rail, then show what it is now. */
    private fun changeRail(change: suspend () -> Unit) {
        viewModelScope.launch {
            try {
                change()
                _railRows.value = morpheus.railRows()
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    fun moveToFolder(spaceId: String, folderId: String?) = changeRail { morpheus.moveServerToFolder(spaceId, folderId) }
    fun moveOutOfFolder(spaceId: String) = changeRail { morpheus.moveServerOutOfFolder(spaceId) }
    fun renameFolder(folderId: String, name: String) = changeRail { morpheus.renameFolder(folderId, name) }

    /** Put the rail's entries in this order (a server's ID, or `folder:<id>`) on every device. */
    fun setRailOrder(ids: List<String>) {
        viewModelScope.launch {
            try {
                morpheus.setRailOrder(ids)
                _railRows.value = morpheus.railRows()
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    /** The quick switcher (the bottom search bar of each list, #500, #455), over whatever is on screen. */
    private val _switcherOpen = MutableStateFlow(false)
    val switcherOpen: StateFlow<Boolean> = _switcherOpen.asStateFlow()

    fun openSwitcher() { _switcherOpen.value = true }

    fun closeSwitcher() { _switcherOpen.value = false }

    /** What the switcher shows for `query`, best first (the core's palette match, shared with the desktop's Ctrl+K). */
    fun switcherSearch(query: String): List<uniffi.morpheus_ffi.SwitcherHit> =
        morpheus.switcherSearch(query, recentRooms(), _room.value?.id, false)

    suspend fun shareSearch(query: String): List<uniffi.morpheus_ffi.SwitcherHit> =
        morpheus.shareSearch(query)

    fun startDmForShare(userId: String, onReady: (String) -> Unit) {
        viewModelScope.launch {
            try {
                val roomId = morpheus.startDm(userId)
                onReady(roomId)
                openRoomWhenKnown(roomId)
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    /** The rooms opened last, newest first (kept across launches). */
    private fun recentRooms(): List<String> = kept?.getString("recent-rooms", null).orEmpty().split('\n').filter { it.isNotEmpty() }

    private fun rememberRecent(roomId: String) {
        keep("recent-rooms", (listOf(roomId) + recentRooms().filter { it != roomId }).take(20).joinToString("\n"))
    }

    /** What a row of the switcher does. */
    fun pickSwitcherHit(hit: uniffi.morpheus_ffi.SwitcherHit) {
        closeSwitcher()
        when (hit.kind) {
            uniffi.morpheus_ffi.SwitcherKind.SERVER -> { selectScope("space:" + hit.id); selectTab(Tab.Servers) }
            uniffi.morpheus_ffi.SwitcherKind.CHANNEL, uniffi.morpheus_ffi.SwitcherKind.DM -> openRoomWhenKnown(hit.id)
            uniffi.morpheus_ffi.SwitcherKind.SETTING -> openSettingsHit(hit)
            uniffi.morpheus_ffi.SwitcherKind.ACTION -> when {
                hit.id == "Inbox" -> openInbox()
                hit.id.startsWith("Settings") -> openSettingsHit(hit)
                else -> openNew()
            }
        }
    }

    /** A setting (or a settings page) picked in the switcher: that page, scrolled to the setting, as the search inside Settings does (#626); the home when it names none. */
    private fun openSettingsHit(hit: uniffi.morpheus_ffi.SwitcherHit) {
        openSettings()
        if (hit.page.isNotEmpty()) openSettingsPage(hit.page, hit.anchor.ifEmpty { null })
    }

    /** The inbox the bell opens: invites, and the rooms with news. */
    private val _inboxOpen = MutableStateFlow(false)
    val inboxOpen: StateFlow<Boolean> = _inboxOpen.asStateFlow()

    fun openInbox() {
        _inboxOpen.value = true
        AppState.screen = "inbox"
    }

    fun closeInbox() {
        _inboxOpen.value = false
        AppState.screen = _screen.value.name()
    }

    private val _newOpen = MutableStateFlow(false)
    val newOpen: StateFlow<Boolean> = _newOpen.asStateFlow()

    fun openNew() {
        _newOpen.value = true
        AppState.screen = "new"
    }

    fun closeNew() {
        _newOpen.value = false
        AppState.screen = _screen.value.name()
    }

    /** A room just made, joined or messaged: leave the New screen and open it once the list has it. */
    fun openNewRoom(roomId: String) {
        closeNew()
        openRoomWhenKnown(roomId)
    }

    /** Mark these rooms read (the open list's "mark all read"). */
    fun markRoomsRead(roomIds: List<String>) {
        viewModelScope.launch {
            try {
                morpheus.markRoomsRead(roomIds)
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    /** Pin a DM to the top, or close it until a new message (on every device). */
    fun setDmMark(roomId: String, kind: String, on: Boolean) {
        viewModelScope.launch {
            try {
                morpheus.setDmMark(roomId, kind, on)
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    /** Mute a room for `ms` milliseconds (0: until turned back on), or turn its notifications back on (null). */
    fun muteRoom(roomId: String, ms: ULong?) {
        viewModelScope.launch {
            try {
                if (ms == null) morpheus.unmuteRoom(roomId) else morpheus.muteRoom(roomId, ms)
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    /** Ignore someone (their messages fold away) or stop, on every device. */
    fun setIgnored(userId: String, ignored: Boolean) {
        People.ignored.value = if (ignored) People.ignored.value + userId else People.ignored.value - userId
        viewModelScope.launch {
            try {
                morpheus.setIgnored(userId, ignored)
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    /** A "More channels" row: join it and open it once the list has it (the server overview is gone, #861). */
    fun joinUnjoined(roomId: String, via: List<String>) {
        viewModelScope.launch {
            try {
                morpheus.joinChannel(roomId, via)
                openRoomWhenKnown(roomId)
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    fun answerInvite(roomId: String, accept: Boolean) {
        viewModelScope.launch {
            try {
                if (accept) morpheus.acceptInvite(roomId) else morpheus.declineInvite(roomId)
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }


    /** The open chat's place between the screen's edges (#464). */
    val slide = ChatSlide()

    /** What a swipe along `list` would do now (the last chats are kept across launches). */
    fun swipeStep(list: uniffi.morpheus_ffi.SwipeList, fingerLeft: Boolean): uniffi.morpheus_ffi.SwipeStep {
        var step = uniffi.morpheus_ffi.listSwipe(_lastChats.value, list, fingerLeft, _scopeKey.value)
        // The chat last opened can be one that is gone (left, deleted, another account's): a swipe to it would go nowhere, so it is as if there were none (#688).
        if (step is uniffi.morpheus_ffi.SwipeStep.Open) {
            val target = (step as uniffi.morpheus_ffi.SwipeStep.Open).room
            val known = sidebar.value?.scopes.orEmpty().any { scope -> scope.sections.any { s -> s.rooms.any { it.id == target } } }
            if (!known && sidebar.value != null) step = uniffi.morpheus_ffi.SwipeStep.Nothing
        }
        AppState.lastSwipe = "$list left=$fingerLeft scope=${_scopeKey.value} last=${_lastChats.value} step=$step sidebar=${sidebar.value != null}"
        if (step is uniffi.morpheus_ffi.SwipeStep.Nothing) {
            // A server nothing was opened in yet opens its default channel (#506), the desktop's pick (view-model default_channel);
            // with no history and no such channel, a swipe left still opens a channel: the bottom one in the reversed list,
            // i.e. the first text channel, else the first channel (the top on desktop) (#688).
            if (list == uniffi.morpheus_ffi.SwipeList.SERVERS && fingerLeft) {
                // (The rail entry shown: a server, or Rooms, Favorites, a network.)
                val shown = sidebar.value?.scopes.orEmpty().filter { it.kind != uniffi.morpheus_ffi.ScopeKind.DMS }
                val server = shown.firstOrNull { it.key == _scopeKey.value } ?: shown.firstOrNull()
                val rooms = server?.sections?.flatMap { it.rooms }.orEmpty()
                val pick = uniffi.morpheus_ffi.defaultChannel(rooms.map { it.isVoice })?.let { rooms[it.toInt()] } ?: rooms.firstOrNull { !it.isVoice } ?: rooms.firstOrNull()
                pick?.let { return uniffi.morpheus_ffi.SwipeStep.Open(it.id) }
            }
            // A swipe right onto the DMs with no DM opened yet opens the bottom DM in the reversed list (the top on desktop) (#688).
            if (list == uniffi.morpheus_ffi.SwipeList.DMS && !fingerLeft) {
                val dms = sidebar.value?.scopes?.firstOrNull { it.kind == uniffi.morpheus_ffi.ScopeKind.DMS }?.sections?.flatMap { it.rooms }.orEmpty()
                dms.firstOrNull()?.let { return uniffi.morpheus_ffi.SwipeStep.Open(it.id) }
            }
        }
        return step
    }

    /** The rail entry (server) a channel belongs to: the one shown when it is in that, else the first that lists it (#499). */
    private fun serverOf(roomId: String): String {
        val servers = sidebar.value?.scopes.orEmpty().filter { it.kind != uniffi.morpheus_ffi.ScopeKind.DMS && it.sections.any { s -> s.rooms.any { r -> r.id == roomId } } }
        return servers.firstOrNull { it.key == _scopeKey.value }?.key ?: servers.firstOrNull()?.key ?: _scopeKey.value
    }

    /** The channel last opened in this server (its row is marked in the list). */
    fun lastChannelIn(server: String, record: String): String? = uniffi.morpheus_ffi.lastChatInServer(record, server)

    /** The chats opened last, as the view-model keeps them (a server's last channel is marked in its list; #499). */
    private val _lastChats = MutableStateFlow(kept?.getString("last-chats", null).orEmpty())
    val lastChats: StateFlow<String> = _lastChats.asStateFlow()

    /** The chat a drag along a list is bringing in opens under the finger now (it follows it); false when it did not open (a locked room asks first). */
    fun peekChat(roomId: String): Boolean {
        val bar = sidebar.value ?: return false
        val room = bar.scopes.flatMap { it.sections }.flatMap { it.rooms }.firstOrNull { it.id == roomId } ?: return false
        peekingNow = true
        try { open(room) } finally { peekingNow = false }
        val opened = _room.value?.id == roomId
        _peeking.value = opened
        return opened
    }

    private var peekingNow = false
    private val _peeking = MutableStateFlow(false)

    /** A chat is being peeked at: its swipe is still under the finger, so nothing of it is read (not by the list, not by the screen's own receipt). */
    val peeking: StateFlow<Boolean> = _peeking.asStateFlow()

    /** The finger let go and the peeked chat stays: it is opened now, and read (#595, #633). */
    fun commitPeek() {
        val room = _room.value ?: return
        if (!_peeking.value) return
        _peeking.value = false
        viewModelScope.launch { try { morpheus.readOpened(room.id) } catch (_: Exception) {} }
    }

    fun closeRoom() {
        // The lists let go of the focus while the chat closes (#852): Compose hands a closed chat's focus to the first
        // focusable left, and a list row that took it was scrolled into view (a hardware keyboard's, non-touch mode) as
        // the list showed, so the list moved. See ChatSlide.listsQuiet.
        slide.listsQuiet = true
        _peeking.value = false
        _room.value = null
        _warm.value = null
        keep("room", null)
        AppState.room = ""
        AppState.screen = _screen.value.name()
    }

    /** Encryption: made at sign-in, stopped at sign-out. */
    private val _security = MutableStateFlow<SecurityModel?>(null)
    val security: StateFlow<SecurityModel?> = _security.asStateFlow()
    private var securityScope: kotlinx.coroutines.CoroutineScope? = null

    private val _securityOpen = MutableStateFlow(false)
    val securityOpen: StateFlow<Boolean> = _securityOpen.asStateFlow()

    /**
     * Whether a page, sheet or chat covers the lists (#898): the idle peek toward the DMs waits while one does (and
     * while the keyboard is up, which the lists' screen reads for itself).
     */
    val listsCovered: StateFlow<Boolean> = kotlinx.coroutines.flow.combine(
        openRoom, sheet, inboxOpen, newOpen, settingsOpen, reorderOpen, securityOpen, switcherOpen,
    ) { values -> values.any { it != null && it != false } }
        .stateIn(viewModelScope, SharingStarted.Eagerly, false)

    fun openSecurity() {
        _securityOpen.value = true
        AppState.screen = "security"
    }

    fun closeSecurity() {
        _securityOpen.value = false
        AppState.screen = _screen.value.name()
    }

    private fun signedInChanged(screen: Screen) {
        securityScope?.cancel()
        ringWatch?.cancel()
        ringWatch = null
        if (screen is Screen.SignedIn) viewModelScope.launch {
            try {
                ringWatch = morpheus.watchRings(ringModel)
            } catch (_: Exception) {
            }
        }
        pendingAnswer.value?.let { (room, name) -> if (screen is Screen.SignedIn) { pendingAnswer.value = null; startCall(room, name) } }
        if (screen is Screen.SignedIn) viewModelScope.launch {
            try {
                People.ignored.value = morpheus.ignoredPeople().toSet()
            } catch (_: Exception) {
            }
        } else People.ignored.value = emptySet()
        _securityOpen.value = false
        if (screen is Screen.SignedIn) {
            val scope = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.SupervisorJob() + kotlinx.coroutines.Dispatchers.Main)
            securityScope = scope
            _security.value = SecurityModel(morpheus, scope) { openSecurity() }
        } else {
            securityScope = null
            _security.value = null
        }
    }

    private val _signingIn = MutableStateFlow(false)
    val signingIn: StateFlow<Boolean> = _signingIn.asStateFlow()

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    /** Which rail entry the channel list shows (`ScopeItem.key`). */
    private val _scopeKey = MutableStateFlow(kept?.getString("scope", null) ?: "rooms")
    val scopeKey: StateFlow<String> = _scopeKey.asStateFlow()

    fun selectScope(key: String) {
        keep("scope", key)
        _scopeKey.value = key
        if (key.startsWith("space:")) morpheus.loadSpaceRooms(key)
    }

    fun loadSpaceRooms(key: String) {
        if (key.startsWith("space:")) morpheus.loadSpaceRooms(key)
    }

    /** The bottom bar's tab the signed-in home shows. */
    private val _tab = MutableStateFlow(kept?.getString("tab", null)?.let { name -> Tab.entries.firstOrNull { it.name == name } } ?: Tab.Servers)
    val tab: StateFlow<Tab> = _tab.asStateFlow()

    /** Swipes to the DMs so far (#898): after a few the idle peek toward them has taught the gesture and stops (remembered). */
    private val _dmSwipes = MutableStateFlow(kept?.getString("dm-swipes", null)?.toIntOrNull() ?: 0)
    val dmSwipes: StateFlow<Int> = _dmSwipes.asStateFlow()

    fun noteSwipedToDms() {
        if (_dmSwipes.value >= IDLE_PEEK_SWIPES) return
        val swipes = _dmSwipes.value + 1
        keep("dm-swipes", swipes.toString())
        _dmSwipes.value = swipes
    }

    fun selectTab(tab: Tab) {
        if (tab == Tab.Dms && _tab.value != Tab.Dms) noteSwipedToDms()
        keep("tab", tab.name)
        // The bar on a room's channels pane: a tab leaves the room for it.
        if (_room.value != null) closeRoom()
        _tab.value = tab
    }
    /** The list of the last run, read once: the first frame draws it (no skeleton for data that is kept; #317). */
    private val startBar: Sidebar? = if (kept?.getString("account", null)?.split("\n")?.size == 3) morpheus.cachedSidebar() else null

    /** The active channel list; mutable so it can be cleared at once on account change (#689): no other account's rows show while loading. */
    private val _rawSidebar = MutableStateFlow<Sidebar?>(startBar)

    /** Reset flag (#689): bumped when the signed-in account changes, restarting the list and clearing it at once. */
    private val _sidebarReset = MutableStateFlow(0)

    /** The channel list while signed in; [_rawSidebar] is fed from the Rust side's updates. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private val rawSidebarUpstream = kotlinx.coroutines.flow.combine(_screen, _sidebarReset) { screen, _ -> screen }
        .flatMapLatest {
            when (it) {
                is Screen.SignedIn -> morpheus.sidebars()
                // The list of the last run, until the session is back.
                is Screen.Restoring -> kotlinx.coroutines.flow.flow { startBar?.let { bar -> emit(bar) } }
                else -> emptyFlow()
            }
        }

    /** The messages that mentioned me since the app started, newest first (the Inbox's Mentions, #448). */
    @OptIn(ExperimentalCoroutinesApi::class)
    private val rawMentions: StateFlow<List<uniffi.morpheus_ffi.MentionItem>> = _screen
        .flatMapLatest { if (it is Screen.SignedIn) morpheus.mentions() else emptyFlow() }
        .stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())

    private val seenMentions = MutableStateFlow<Set<String>>(emptySet())

    /** The mentions not opened yet, leaving out chats locked with a password. */
    val mentions: StateFlow<List<uniffi.morpheus_ffi.MentionItem>> = kotlinx.coroutines.flow.combine(rawMentions, seenMentions) { all, seen ->
        all.filter { it.eventId !in seen && !morpheus.lockState(it.roomId).locked }
    }.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())

    /** Open the chat a mention is in; the mention is read. */
    fun openMention(item: uniffi.morpheus_ffi.MentionItem) {
        seenMentions.value += item.eventId
        closeInbox()
        openRoomWhenKnown(item.roomId)
    }

    private val _linkPreview = MutableStateFlow<uniffi.morpheus_ffi.LinkTarget?>(null)

    /** The room a Matrix link named that I am not in: its preview page reads it (#454). */
    val linkPreview: StateFlow<uniffi.morpheus_ffi.LinkTarget?> = _linkPreview.asStateFlow()

    /** Open a Matrix link (matrix.to or matrix:): a person, a chat I am in, or a preview of a room with Join or Ask to join. Returns false when `url` is not one. */
    fun openMatrixLink(url: String): Boolean {
        if (_screen.value !is Screen.SignedIn || !morpheus.isMatrixLink(url)) return false
        AppState.lastMatrixLink = url
        viewModelScope.launch {
            try {
                val target = morpheus.resolveLink(url)
                when (target.kind) {
                    "user" -> openProfile(target.id, target.id, null)
                    "chat" -> openNewRoom(morpheus.startDm(target.id))
                    "room" -> openRoomWhenKnown(target.id)
                    "preview" -> { _linkPreview.value = target; openPage(PageRequest("link-preview", target.id)) }
                }
            } catch (e: Exception) { _error.value = e.sentence(); dev.morpheus.app.ui.Toasts.say(e.sentence(), "link-error", long = true) }
        }
        return true
    }

    /** Rooms just left, out of the lists while "Undo" is on offer (#415). */
    private val leftRooms = MutableStateFlow<Set<String>>(emptySet())

    val sidebar: StateFlow<Sidebar?> = kotlinx.coroutines.flow.combine(_rawSidebar, leftRooms) { bar, left ->
        if (bar == null || left.isEmpty()) bar
        else bar.copy(scopes = bar.scopes.map { scope -> scope.copy(sections = scope.sections.map { section -> section.copy(rooms = section.rooms.filter { it.id !in left }) }) })
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), startBar)

    /** Leave a room with a few seconds to take it back: it goes from the lists now and is left when the toast has gone. */
    fun leaveRoomUndoable(roomId: String, name: String) {
        leftRooms.value = leftRooms.value + roomId
        if (_room.value?.id == roomId) closeRoom()
        dev.morpheus.app.ui.Toasts.undoable(
            t("Left #%{name}", "name" to name),
            onUndo = { leftRooms.value = leftRooms.value - roomId },
            onCommit = {
                viewModelScope.launch {
                    try { morpheus.leaveRoom(roomId) } catch (e: Exception) { _error.value = e.sentence() }
                    leftRooms.value = leftRooms.value - roomId
                }
            },
        )
    }

    /** A link that started the app or came while it was closed: opened once I am signed in. */
    fun openLinkWhenSignedIn(url: String) {
        viewModelScope.launch { _screen.first { it is Screen.SignedIn }; openMatrixLink(url) }
    }

    init {
        AppState.matrixLinks = { openMatrixLink(it) }
        AppState.skipOnboarding = { markOnboardingSeen() }
        // Feed the active list from the Rust side; a cleared list (#689) stays empty until the new account's data arrives.
        rawSidebarUpstream.onEach { _rawSidebar.value = it }.launchIn(viewModelScope)
        _screen.onEach { AppState.screen = it.name(); if (it is Screen.SignedIn) { AppState.sessionBack(); loadOwnProfile(); startUpdateChecks(); Streamer.update(morpheus); LeftCalls.me = it.account.userId; maybeOpenOnboarding() } else _onboarding.value = null; signedInChanged(it) }.launchIn(viewModelScope)
        kotlinx.coroutines.flow.combine(pendingRoom, sidebar) { id, bar -> id to bar }.onEach { (id, bar) ->
            val room = bar?.scopes?.flatMap { it.sections }?.flatMap { it.rooms }?.firstOrNull { it.id == id }
            if (room != null) {
                pendingRoom.value = null
                open(room)
            }
        }.launchIn(viewModelScope)
        // Time passes for the password locks: an open one closes after the time away from it.
        // (Only while one is open: with none, nothing to count and the loop sleeps until an unlock wakes it.)
        viewModelScope.launch {
            while (true) {
                if (morpheus.lockHasOpen()) {
                    kotlinx.coroutines.delay(500)
                    AppState.lockTicks++
                    roomsLocked(morpheus.lockTick(if (AppState.foreground) _room.value?.id else null))
                } else {
                    lockWake.receive()
                }
            }
        }
        // A session and a list from the last run: draw them now, restore the session behind them.
        kept?.getString("account", null)?.split("\n")?.takeIf { it.size == 3 }?.let { (user, server, device) ->
            val bar = startBar ?: return@let
            AppState.mark("cached list read")
            _screen.value = Screen.Restoring(Account(userId = user, homeserver = server, deviceId = device))
            // The room that was open is drawn from its kept rows too (#313); it goes live once the session is back.
            kept?.getString("room", null)?.let { id ->
                bar.scopes.flatMap { it.sections }.flatMap { it.rooms }.firstOrNull { it.id == id }?.let { room ->
                    if (!morpheus.lockState(room.id).locked) {
                        _room.value = room
                    AppState.room = room.id
                    }
                }
            }
        }
        viewModelScope.launch {
            _screen.value = try {
                morpheus.restoreSession()?.let {
                    morpheusApp?.registerPushNow()
                    keep("account", listOf(it.userId, it.homeserver, it.deviceId).joinToString("\n"))
                    Screen.SignedIn(it)
                } ?: Screen.SignedOut
            } catch (e: Exception) {
                _error.value = e.sentence()
                Screen.SignedOut
            }
            // Where the last run ended: the room that was open comes back.
            if (_screen.value is Screen.SignedIn) kept?.getString("room", null)?.let { openRoomWhenKnown(it) } else _room.value = null
        }
    }

    fun signIn(homeserver: String, username: String, password: String) = enter { morpheus.login(homeserver.trim(), username.trim(), password) }

    /** Create an account on the homeserver with a username and password, and sign in to it (#768); the error says when registration is disabled. */
    fun createAccount(homeserver: String, username: String, password: String) = enter { morpheus.register(homeserver.trim(), username.trim(), password) }

    private fun enter(open: suspend () -> uniffi.morpheus_ffi.Account) {
        if (_signingIn.value) return
        _signingIn.value = true
        _error.value = null
        viewModelScope.launch {
            try {
                val account = open()
                _adding.value = false
                keep("account", listOf(account.userId, account.homeserver, account.deviceId).joinToString("\n"))
                _screen.value = Screen.SignedIn(account)
                morpheusApp?.registerPushNow()
            } catch (e: Exception) {
                _error.value = e.sentence()
            } finally {
                _signingIn.value = false
            }
        }
    }

    private val _qrState = MutableStateFlow<uniffi.morpheus_ffi.QrSignInState?>(null)
    /** The QR sign-in on the sign-in screen (#818): the code to show, then each step; null until the server answers. */
    val qrState: StateFlow<uniffi.morpheus_ffi.QrSignInState?> = _qrState.asStateFlow()
    private var qrJob: kotlinx.coroutines.Job? = null

    /** Start (again) the QR sign-in at `homeserver`; another device that is signed in scans the code (#818). */
    fun startQrSignIn(homeserver: String) {
        qrJob?.cancel()
        _qrState.value = null
        if (homeserver.isBlank()) return
        qrJob = viewModelScope.launch {
            try {
                val account = morpheus.qrSignIn(homeserver.trim(), object : uniffi.morpheus_ffi.QrSignInListener {
                    override fun onState(state: uniffi.morpheus_ffi.QrSignInState) { _qrState.value = state }
                })
                _adding.value = false
                keep("account", listOf(account.userId, account.homeserver, account.deviceId).joinToString("\n"))
                _screen.value = Screen.SignedIn(account)
                morpheusApp?.registerPushNow()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                // A server without OAuth cannot do it: the screen says so, and the form stays as it is.
                if (_qrState.value !is uniffi.morpheus_ffi.QrSignInState.Unavailable) _qrState.value = uniffi.morpheus_ffi.QrSignInState.Unavailable(e.sentence())
            }
        }
    }

    /** The check code the other device shows, typed on this one's sign-in screen. */
    fun submitQrCheckCode(code: String): Boolean = morpheus.qrSignInCheckCode(code)

    /** The sign-in screen left: the QR sign-in stops. */
    fun stopQrSignIn() { qrJob?.cancel(); qrJob = null; _qrState.value = null }

    /** The homeserver a single sign-on is in progress with (`morpheus://sso` comes back to it; #686). */
    @Volatile private var pendingSsoHomeserver: String? = null

    /**
     * Sign in through the homeserver's single sign-on page (#450, #686): the browser opens it and the homeserver
     * redirects back to `morpheus://sso?loginToken=...`, which [onSsoRedirect] completes. A custom scheme, not a
     * `http://127.0.0.1` loopback: Android freezes the app in the background while the browser is in front, which
     * would stall the loopback redirect ("compat SSO login expired"). The pending homeserver is kept for the redirect.
     */
    fun signInSso(homeserver: String) {
        if (_signingIn.value) return
        _signingIn.value = true
        _error.value = null
        val server = homeserver.trim()
        viewModelScope.launch {
            try {
                // The homeserver the sign-on started at; `morpheus://sso` carries no homeserver back.
                pendingSsoHomeserver = server
                // `morpheus://sso`, not a loopback address (Android would not wake us to answer it; #686).
                val url = morpheus.ssoUrl(server, "morpheus://sso")
                // The external browser (or a custom tab); `openLink` returns the message when no app can open it.
                val problem = morpheusApp?.openLink(url)
                if (problem != null) { pendingSsoHomeserver = null; _error.value = problem }
                // Completion comes back as a `morpheus://sso` intent (see MainActivity); `onSsoRedirect` finishes.
                _signingIn.value = false
            } catch (e: Exception) {
                pendingSsoHomeserver = null
                _error.value = e.sentence()
                _signingIn.value = false
            }
        }
    }

    /** Single sign-on came back to the app (`morpheus://sso?loginToken=...`; #686): `loginToken` completes account login. */
    fun onSsoRedirect(loginToken: String) {
        val homeserver = pendingSsoHomeserver ?: run { _error.value = "No single sign-on is in progress"; return }
        _signingIn.value = true
        _error.value = null
        viewModelScope.launch {
            try {
                val account = morpheus.loginToken(homeserver, loginToken)
                pendingSsoHomeserver = null
                _adding.value = false
                keep("account", listOf(account.userId, account.homeserver, account.deviceId).joinToString("\n"))
                _screen.value = Screen.SignedIn(account)
                morpheusApp?.registerPushNow()
            } catch (e: Exception) {
                _error.value = e.sentence()
            } finally {
                _signingIn.value = false
            }
        }
    }

    private val _adding = MutableStateFlow(false)

    /** The sign-in screen is up to add another account, over the signed-in one (back cancels it). */
    val addingAccount: StateFlow<Boolean> = _adding.asStateFlow()

    fun beginAddAccount() { _adding.value = true }

    fun cancelAddAccount() { _adding.value = false }

    private val _own = MutableStateFlow<uniffi.morpheus_ffi.OwnProfile?>(null)

    /** Who is signed in, as they show (name and picture). */
    val ownProfile: StateFlow<uniffi.morpheus_ffi.OwnProfile?> = _own.asStateFlow()

    private val _ownKey = MutableStateFlow(kept?.getString("own-avatar-key", null))

    /** The key of my picture, kept: it is drawn from the disk at once at the next launch. */
    val ownAvatarKey: StateFlow<String?> = _ownKey.asStateFlow()

    private val _status = MutableStateFlow("")

    /** Keep a note about someone (also when the card that held it has gone). */
    fun saveNote(userId: String, note: String) {
        viewModelScope.launch {
            try { morpheus.setNote(userId, note) } catch (e: Exception) { _error.value = e.sentence() }
        }
    }

    private val _nicknameVersion = MutableStateFlow(0)

    /** Counts the nickname changes made here: lists read once (the members) read again on it. */
    val nicknameVersion: StateFlow<Int> = _nicknameVersion.asStateFlow()

    fun nicknamesChanged() {
        _nicknameVersion.value += 1
    }

    /** My status message (empty for none). */
    val ownStatus: StateFlow<String> = _status.asStateFlow()

    fun refreshStatus() {
        viewModelScope.launch {
            try { _status.value = morpheus.ownStatus() } catch (_: Exception) {}
        }
    }

    private val _update = MutableStateFlow<uniffi.morpheus_ffi.UpdateOffer?>(null)

    /** A newer release than this one, when the release feed names one (#447). */
    val update: StateFlow<uniffi.morpheus_ffi.UpdateOffer?> = _update.asStateFlow()

    private val _whatsNew = MutableStateFlow<uniffi.morpheus_ffi.WhatsNew?>(null)

    /** The patch notes of the version just updated to, shown once (#578). */
    val whatsNew: StateFlow<uniffi.morpheus_ffi.WhatsNew?> = _whatsNew.asStateFlow()

    /** Ask whether the popup is due (a debug build may name the version it pretends to be: `adb shell setprop` is not readable, so the bridge sets it). */
    fun checkWhatsNew(running: String? = null) {
        viewModelScope.launch { try { _whatsNew.value = morpheus.whatsNew(running) } catch (_: Exception) {} }
    }

    fun whatsNewSeen(running: String? = null) {
        _whatsNew.value = null
        morpheus.whatsNewSeen(running)
    }

    private var updateChecks: kotlinx.coroutines.Job? = null

    /** Ask the release feed now and then (every six hours while the app is signed in). */
    private fun startUpdateChecks() {
        AppState.recheckUpdate = { viewModelScope.launch { checkForUpdate() } }
        checkWhatsNew()
        updateChecks?.cancel()
        updateChecks = viewModelScope.launch {
            while (true) {
                checkForUpdate()
                kotlinx.coroutines.delay(6 * 60 * 60 * 1000L)
            }
        }
    }

    /** Build the bug report page (the diagnostics filled in) and hand it to `open`. */
    fun reportBug(os: String, device: String, open: (String) -> Unit) {
        viewModelScope.launch { try { open(morpheus.bugReportUrl(os, device)) } catch (e: Exception) { _error.value = e.sentence() } }
    }

    /** Ask the release feed whether a newer release is out. */
    suspend fun checkForUpdate() {
        try { _update.value = morpheus.checkForUpdate() } catch (_: Exception) {}
    }

    /** Read my name and picture again (after they were changed). */
    fun refreshOwnProfile() = loadOwnProfile()

    private fun loadOwnProfile() {
        viewModelScope.launch {
            try {
                val profile = morpheus.ownProfile()
                _own.value = profile
                _ownKey.value = profile.avatarKey
                keep("own-avatar-key", profile.avatarKey)
            } catch (_: Exception) {
            }
        }
    }

    /**
     * Another account is the signed-in one now: drop the active list at once (#689) so no old account's DMs/servers
     * show while the new one loads; `bar?.loaded` is false and the scope empty, so `DmsPane`/`ServersPane` show skeletons.
     */
    fun clearSidebar() {
        _rawSidebar.value = null
        _sidebarReset.value += 1
    }

    /** Another account is the signed-in one now (the ffi switched): start from its lists. */
    fun accountChanged() {
        val account = morpheus.account() ?: return
        forgetRoomModels()
        _room.value = null
        _newOpen.value = false
        AppState.room = ""
        _own.value = null
        _ownKey.value = null
        listOf("room", "last-chats", "scope", "own-avatar-key").forEach { keep(it, null) }
        keep("account", listOf(account.userId, account.homeserver, account.deviceId).joinToString("\n"))
        // Clear the old account's list before switching screens so skeletons show during the switch, not stale rows (#689).
        clearSidebar()
        _screen.value = Screen.SignedIn(account)
        viewModelScope.launch { morpheusApp?.registerPushNow() }
    }

    /** The next stored account, after this one (a double tap on You); nothing when there is only this one. */
    fun nextAccount() {
        viewModelScope.launch {
            try {
                val accounts = morpheus.savedAccounts()
                if (accounts.size < 2) return@launch
                val at = accounts.indexOfFirst { it.active }
                morpheus.switchAccount(accounts[(at + 1) % accounts.size].key)
                accountChanged()
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    /** The account switcher (#628): its sheet, and the question asked first when a call is going (switching ends it). */
    private val _accountSheet = MutableStateFlow(false)
    val accountSheetOpen: StateFlow<Boolean> = _accountSheet.asStateFlow()
    private val _switchCallAsk = MutableStateFlow(false)
    val switchCallAsk: StateFlow<Boolean> = _switchCallAsk.asStateFlow()
    fun openAccountSwitcher() { if (calls.snapshot.value != null) _switchCallAsk.value = true else _accountSheet.value = true }
    fun closeAccountSheet() { _accountSheet.value = false }
    fun cancelSwitchCall() { _switchCallAsk.value = false }
    fun confirmSwitchWithCall() { _switchCallAsk.value = false; calls.hangUp(); _accountSheet.value = true }
    fun switchAccountTo(key: String) {
        viewModelScope.launch {
            try {
                morpheus.switchAccount(key)
                accountChanged()
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }

    /** Signing out asks first (#627): every way of it comes here, and the question is [SignOutDialog]. */
    private val _signOutAsk = MutableStateFlow(false)
    val signOutAsk: StateFlow<Boolean> = _signOutAsk.asStateFlow()
    fun askSignOut() { _signOutAsk.value = true }
    fun cancelSignOut() { _signOutAsk.value = false }
    fun confirmSignOut() { _signOutAsk.value = false; signOutNow() }

    private fun signOutNow() {
        // The screen goes first: its listeners stop with it, and the sign-in
        // screen is there while the server is told.
        forgetRoomModels()
        _newOpen.value = false
        // A signed-out app starts on the lists when someone signs in again: none of the pushed screens stay over them (#934).
        _settingsSearch.value = false
        _settingsPage.value = null
        _bridgesOpen.value = false
        _settingsOpen.value = false
        // The next sign-in starts on Servers and its Rooms scope, as a fresh device does.
        _scopeKey.value = "rooms"
        _tab.value = Tab.Servers
        _room.value = null
        AppState.room = ""
        _screen.value = Screen.SignedOut
        listOf("account", "room", "last-chats", "scope", "tab").forEach { keep(it, null) }
        viewModelScope.launch {
            try {
                morpheus.logout()
            } catch (e: Exception) {
                _error.value = e.sentence()
            }
        }
    }
}

/** What the account says about people, for every screen: who is ignored. */
object People {
    val ignored = MutableStateFlow<Set<String>>(emptySet())

    /** People's names as the profiles say them, fetched once each (the screens show the ID's local part until then). */
    val names = MutableStateFlow<Map<String, String>>(emptyMap())

    /** Their pictures (a person with none is not in the map), fetched with the name. */
    val avatars = MutableStateFlow<Map<String, uniffi.morpheus_ffi.MediaHandle>>(emptyMap())
    private val asked = HashSet<String>()
    var morpheus: Morpheus? = null
    private val scope = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.SupervisorJob() + kotlinx.coroutines.Dispatchers.Main)

    fun nameOf(userId: String, known: Map<String, String>): String = known[userId] ?: userId.trimStart('@').substringBefore(':')

    /** Ask for someone's name and picture, once (a lookup that fails is asked again a few times). The picture is the room member's when a room is named, as the senders' are. */
    fun want(userId: String, room: String? = null) {
        val app = morpheus ?: return
        val key = if (room != null) "$room\u0000$userId" else userId
        if (!asked.add(key)) return
        // The name and the picture are asked apart: one failing must not take the other with it.
        scope.launch {
            runCatching { names.value = names.value + (userId to app.displayName(userId)) }
        }
        scope.launch {
            var tries = 0
            while (true) {
                try {
                    val got = app.personAvatarIn(room ?: "", userId)
                    if (got != null) {
                        avatars.value = avatars.value + (userId to got)
                        return@launch
                    }
                    // A room member's picture may arrive in /sync right after their read receipt (#855): retry briefly when room-scoped.
                    if (room == null || ++tries >= 5) return@launch
                    kotlinx.coroutines.delay(1500L * tries)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    if (++tries >= 4) {
                        asked.remove(key)
                        return@launch
                    }
                    kotlinx.coroutines.delay(2000L * tries)
                }
            }
        }
    }
}

/** The kept-key remembering a dismissed push-setup warning (#685). */
private const val PUSH_SETUP_DISMISSED = "push-setup-dismissed"

/** How many swipes to the DMs it takes before the idle peek toward them is no longer needed (#898). */
internal const val IDLE_PEEK_SWIPES = 3

/** What the e2e bridge reports as the app's state (debug builds read it; nothing else does). */
object AppState {
    /** The sync state the offline bar last saw ("running", "offline", ...), for the bridge. */
    @Volatile
    var sync = ""

    /** Opens a Matrix link in the app (set by the model; `Context.openLink` asks it first). */
    @Volatile
    var matrixLinks: ((String) -> Boolean)? = null

    /** Asks the release feed again now (the debug bridge calls it after pointing the feed at a test server). */
    @Volatile
    var recheckUpdate: (() -> Unit)? = null

    /** A stand-in for the homeserver's account page address (the debug bridge sets it; null means ask the homeserver). */
    @Volatile
    var manageUrl: String? = null

    /** The app is in picture-in-picture (the debug bridge reads it). */
    @Volatile
    var pip: Boolean = false

    /** A video of the call is being watched, so leaving the app goes into picture-in-picture (#529; the debug bridge reads it). */
    @Volatile
    var pipArmed: Boolean = false

    /** Pictures of the phone's screen handed to the call since the app started (#432; the debug bridge reads it). */
    @Volatile
    var screenFrames: Long = 0

    /** What the debug bridge adds to the clock the room screen reads, to see a day roll over (0 otherwise). */
    @Volatile
    var clockOffsetMs: Long = 0L

    /** What the debug bridge adds to every request for older messages, to see the list while one is slow (0 otherwise). */
    @Volatile
    var olderDelayMs: Long = 0L

    /** The share picker's send to this chat fails, as a room that is gone would (#858; the debug bridge sets it). */
    @Volatile
    var shareFail: String? = null

    /** What the debug bridge adds before a profile card is fetched, to see the sheet open while it loads (0 otherwise; #489). */
    @Volatile
    var profileDelayMs: Long = 0L

    /** What the debug bridge adds before the invite page's people suggestions are read, to see its skeleton rows (0 otherwise; #868). */
    @Volatile
    var peopleDelayMs: Long = 0L

    /** What the debug bridge holds a room search back by, to see its skeleton rows (0 otherwise; the search waits 250 ms for typing to stop; #891). */
    @Volatile
    var searchDelayMs: Long = 0L

    /** What the debug bridge holds the Notifications page's defaults back by, to see its skeleton rows (0 otherwise; #914). */
    @Volatile
    var notifyDelayMs: Long = 0L

    /** The e2e bridge holds a message picture back this long (so its blur placeholder can be seen). */
    @Volatile
    var imageDelayMs: Long = 0L

    /** The e2e bridge gives a link's card these words instead of asking the homeserver (null = ask it), after `previewDelayMs` (#852). */
    @Volatile
    var previewSite: String? = null
    @Volatile
    var previewTitle: String? = null
    @Volatile
    var previewDescription: String? = null
    @Volatile
    var previewDelayMs: Long = 0L

    @Volatile
    var screen: String = "loading"

    /** The last matrix.to or matrix: link the app opened itself (for the tests: it was handled in the app, not handed to a browser). */
    @Volatile var lastMatrixLink: String? = null

    /** The Material 3 colour scheme in use as (role, fill, foreground) ARGB, and where it came from (`palette` or `dynamic`): the debug bridge reports them. */
    @Volatile
    var colourPairs: List<Triple<String, Int, Int>> = emptyList()

    /** The debug bridge hides the push-setup card (an emulator has no push app, so it always sits under the status bar): tests of what the top of the screen draws. */
    val pushSetupHidden = kotlinx.coroutines.flow.MutableStateFlow(false)

    /** The setup flow is skipped for a test that only wanted a signed-in app (#934): mark it seen and close it. */
    @Volatile
    var skipOnboarding: (() -> Unit)? = null

    /** The idle peek toward the DMs (#898) may run: the tests that measure the lists turn it off, since it moves them after a still wait. */
    val idlePeek = kotlinx.coroutines.flow.MutableStateFlow(true)

    @Volatile
    var colourSource: String = "palette"

    /** One letter avatar drawn on screen: glyph, circle size (dp), fill/ink ARGB, and ink bounds inside the circle (dp; #847). */
    data class AvatarLetter(val text: String, val size: Float, val fill: Int, val ink: Int, val left: Float, val top: Float, val right: Float, val bottom: Float)

    val avatarLetters = java.util.Collections.synchronizedList(mutableListOf<AvatarLetter>())

    /** The last web link opened from a message (the debug bridge reports it). */
    @Volatile
    var lastLink: String = ""

    /** The last link a push app was added through (an `obtainium://add/...` link, F-Droid link) before the phone was asked to open it (#743; the debug bridge reports it). */
    var lastPushLink: String = ""

    /** What the last list swipe worked out (the debug bridge reports it; #688). */
    @Volatile var lastSwipe: String = ""

    /** The call screen keeps the display on (video is being watched; the debug bridge reports it). */
    @Volatile
    var keepScreenOn: Boolean = false

    /** How long the lists' left or right pane swipe took to settle after it was let go (ms; the debug bridge reports it, #552). */
    @Volatile
    var lastPaneMs: Long = -1

    /** The alpha the dark scrim under the call screen had at each frame of its last pull down (the debug bridge reports it, #572). */
    val scrimTrail = java.util.concurrent.CopyOnWriteArrayList<Float>()

    fun noteScrim(alpha: Float, rest: Boolean) {
        if (rest) return
        // A new pull starts the trail again: the scrim only ever falls during a pull, so a rise is the next one.
        if (scrimTrail.lastOrNull()?.let { alpha > it + 0.02f } == true) scrimTrail.clear()
        scrimTrail.add(alpha)
    }

    /** Whether the signed-in lists are composed (the debug bridge reports it, #572). */
    @Volatile
    var behindComposed = false

    /** Whether a room (a chat) is composed (the debug bridge reports it, #572). */
    @Volatile
    var chatComposed = false

    /** How long the call screen took to go after a swipe down was let go (ms; the debug bridge reports it, #552). */
    @Volatile
    var lastDismissMs: Long = -1

    /** #613 (the debug bridge reports it): Settings home was drawn under a page as it went. */
    @Volatile var settingsUnderSeen = false
    /** #912 (the debug bridge reports it): the chat was drawn under a page (Search, Pins, Info) that covers it. */
    @Volatile var chatUnderSeen = false
    /** Whether the Settings screen being opened slides in (a tap) or is already in place (a swipe brought it, #878). */
    @Volatile var settingsEnter = true

    /** Whether the Settings page now opening slides in (a tap) or is already in place (a swipe brought it, #1018). */
    @Volatile var settingsPageEnter = true

    /** #599 (the debug bridge sets it): the kind (bluetooth, headphones) of a made-up headset the system plays to, or null. */
    @Volatile var fakeOutput: String? = null

    /** #597 (the debug bridge reports them): when a swipe down was let go, how long after it the floating call window was composed (-1: not yet); when hang-up was asked, and whether the window was composed after that. */
    @Volatile var releasedAt: Long = 0
    @Volatile var floatShownMs: Long = -1
    @Volatile var hangupAt: Long = 0
    @Volatile var floatAfterHangup = false

    /** #632 (the debug bridge reports them): when the call was let go (a swipe down released or back), how long until the floating window could be SEEN (not under the sliding call screen; -1 until then), and how many times the window was made and thrown away (one made at the release must live on through the slide's end). */
    @Volatile var gestureAt: Long = 0
    @Volatile var floatVisibleMs: Long = -1
    @Volatile var floatCreated = 0
    @Volatile var floatDisposed = 0
    @Volatile var callPanelOpen = false
    @Volatile var callPanelTop = 0f
    @Volatile var floatBottom = 0f
    @Volatile var floatOnTop = false
    @Volatile var floatNote = ""
    @Volatile var floatDrawnTop = 0f
    @Volatile var floatDrawnBottom = 0f
    @Volatile var floatRestTop = 0f
    @Volatile var floatTaps = 0

    /** The last theme code handed to the share sheet (the debug bridge reports it). */
    @Volatile
    var lastShare: String = ""

    /** The last text a button copied for sharing (an invite link; the debug bridge reports it). */
    @Volatile
    var lastCopy: String = ""

    /** Times the keyboard was asked for and put away by a swipe (the debug bridge reports them; #344). */
    @Volatile
    var imeShown: Int = 0

    @Volatile
    var imeHidden: Int = 0

    /** When (uptime ms) the finger last left the room pager, and when the keyboard was last asked for and put away: the debug bridge reports the lags (#379). */
    @Volatile
    var imeLiftAt: Long = 0

    @Volatile
    var imeShownAt: Long = 0

    @Volatile
    var imeHiddenAt: Long = 0

    /** Where the room pane (1) and the lists pane (0) were at each layout while they slid (the debug bridge reports it; #333). */
    val slideLog = java.util.concurrent.ConcurrentLinkedQueue<Pair<Int, Float>>()

    fun slide(pane: Int, x: Float) {
        slideLog.add(pane to x)
        while (slideLog.size > 300) slideLog.poll()
    }

    /** #1029: the progress (0 to 1) of every message arrival that has run, frame by frame, for the debug bridge (the sampler is too slow to catch 220 ms). */
    val arrivalLog = java.util.concurrent.ConcurrentLinkedQueue<Float>()

    /** The bottom bar's two buttons at each frame of a swipe between the lists: how far the swipe is (0 DMs, 1 Servers), your picture's alpha and the server icon's (the debug bridge reports it; #596). */
    val barFadeLog = java.util.concurrent.ConcurrentLinkedQueue<Triple<Float, Float, Float>>()

    fun barFade(at: Float, me: Float, server: Float) {
        if (barFadeLog.lastOrNull() == Triple(at, me, server)) return
        barFadeLog.add(Triple(at, me, server))
        while (barFadeLog.size > 300) barFadeLog.poll()
    }

    /** Pictures fetched over the network (not found on the disk), and avatars drawn (the debug bridge reports both; #334). */
    @Volatile
    var imageFetches: Int = 0

    /** Custom emoji pictures drawn so far (the e2e checks a message's emoji came out as pictures). */
    @Volatile
    var emotesDrawn: Int = 0

    @Volatile
    var avatarsDrawn: Int = 0

    /** How many times a picture that is known (it has a key) was drawn as its first-letter stand-in: a flash of the list's pictures (#659; the debug bridge reports it). */
    @Volatile var avatarPlaceholders: Int = 0

    /** The app is on screen (set by the activity's start and stop): background work waits for it. */
    @Volatile
    var foreground: Boolean = true

    /** The same, for screens that must only show the phone's prompt while the app is in front (Compose observes it). */
    val foregroundFlow = kotlinx.coroutines.flow.MutableStateFlow(true)
    fun setAppForeground(value: Boolean) {
        foreground = value
        foregroundFlow.value = value
    }

    /** The bridge's stand-in for the phone's BiometricPrompt (debug builds): what the next prompt answers, whether the phone has a screen lock (null = ask Android). */
    @Volatile
    var biometricResult: Boolean? = null
    @Volatile
    var biometricAvailable: Boolean? = null
    @Volatile
    var biometricPrompts: Int = 0

    /** Times the password locks were ticked and the offline bar sampled since the app started (the debug bridge reads them: an idle app must not poll). */
    @Volatile
    var lockTicks: Int = 0

    @Volatile
    var offlineSamples: Int = 0

    /** Times the security status was asked of the server since the app started (the debug bridge reads it: an idle app must not poll, #battery). */
    @Volatile
    var securityPolls: Int = 0

    /** Long-press haptics fired (the debug bridge reports it; #325). */
    @Volatile
    var haptics: Int = 0

    /** What each haptic was (tap, commit, tick, grab, long_press), in order (the debug bridge reports it; #485). */
    val hapticLog: MutableList<String> = java.util.Collections.synchronizedList(ArrayList())

    /** When the debug bridge's last touch went down, and when a long press opened a sheet (uptime ms; #530). */
    /** When each stage of a step came (uptime ms, the first time since the last reset; the debug bridge reports them, for flow timing). */
    val stages: MutableMap<String, Long> = java.util.concurrent.ConcurrentHashMap()

    fun stage(name: String, last: Boolean = false) {
        val now = android.os.SystemClock.uptimeMillis()
        if (last) stages[name] = now else stages.putIfAbsent(name, now)
    }

    /** Rooms being pressed are composed off screen before the tap (AppModel.warm); the bridge can turn it off to compare. */
    @Volatile
    var warmEnabled: Boolean = true

    /** The classes of the overscroll effects the lists that fit use (the debug bridge reports them: they must be the platform's, #573). */
    val overscrollEffects: MutableSet<String> = java.util.Collections.synchronizedSet(LinkedHashSet())

    /** How often a scroll towards older messages started with an empty box (#526; the debug bridge reports it). */
    @Volatile
    var olderScrolls: Int = 0

    /** The open timelines' scroll states by their list tag ("timeline", "thread-timeline"): the debug bridge samples a list's position every 10 ms (#864). */
    val timelineScrolls = java.util.concurrent.ConcurrentHashMap<String, androidx.compose.foundation.lazy.LazyListState>()

    @Volatile
    var touchDownAt: Long = 0

    @Volatile
    var sheetAt: Long = 0

    /** When the open sheet's items arrived (the debug bridge reports how long after the sheet that was; #554). */
    @Volatile
    var sheetRowsAt: Long = 0

    /** The room on screen (the debug bridge reports it). */
    @Volatile
    var room: String = ""

    /** A spinner or skeleton was drawn since the process started (the debug bridge reports it; #309). */
    @Volatile
    var loadingSeen: Boolean = false

    /** Milliseconds from the process start to the first channel list drawn with content (0: none yet). */
    @Volatile
    var firstListMs: Long = 0

    /** Milliseconds from the process start to the first room drawn with messages (0: none yet; #313). */
    @Volatile
    var firstRoomMs: Long = 0

    /** Milliseconds from the process start to the session being restored (0: not yet). */
    @Volatile
    var sessionMs: Long = 0

    fun roomDrawn() {
        if (firstRoomMs == 0L) firstRoomMs = android.os.SystemClock.elapsedRealtime() - android.os.Process.getStartElapsedRealtime()
    }

    fun sessionBack() {
        if (sessionMs == 0L) { sessionMs = android.os.SystemClock.elapsedRealtime() - android.os.Process.getStartElapsedRealtime(); mark("session restored") }
    }

    fun listDrawn() {
        if (firstListMs == 0L) { firstListMs = android.os.SystemClock.elapsedRealtime() - android.os.Process.getStartElapsedRealtime(); mark("first list drawn") }
    }

    /** Named points of the start, in ms from the process start (the debug bridge reports them; #317). */
    val marks = java.util.concurrent.ConcurrentLinkedQueue<Pair<String, Long>>()

    fun mark(name: String) {
        if (marks.none { it.first == name }) marks.add(name to android.os.SystemClock.elapsedRealtime() - android.os.Process.getStartElapsedRealtime())
    }
}

/** The three places of the bottom bar. */
enum class Tab { Servers, Dms, Profile }


/** An open long-press sheet: its rows and what to do with what only the screen can. */
/** Whose profile sheet is open: what is known before the card is fetched. */
class ProfileRequest(val userId: String, val name: String, val avatar: uniffi.morpheus_ffi.MediaHandle?, val roomId: String?)

class SheetRequest(
    val id: Int,
    val title: String,
    rows: List<uniffi.morpheus_ffi.MenuRow>,
    val longPress: Boolean,
    val startFull: Boolean,
    val quickReactions: List<String>,
    val onOutcome: (uniffi.morpheus_ffi.MenuOutcome) -> Unit,
    loading: Boolean = false,
) {
    /** The rows come after the sheet is up (the menu may ask the server: the sheet opens at the long-press timeout, #530). */
    var rows by androidx.compose.runtime.mutableStateOf(rows)
    var loading by androidx.compose.runtime.mutableStateOf(loading)
}

/** A page of the phone for a sheet item: what kind, which room (or server, or folder), a name where it matters, the message it is about. */
class PageRequest(val kind: String, val roomId: String, val extra: String = "", val message: uniffi.morpheus_ffi.MessageItem? = null)

/**
 * Where the open chat is between the screen's edges (#464): 1 covers the screen, 0 is off it at the chat's edge (`view_model::list_swipes::chat_edge`:
 * a DM at the left, a channel at the right). A finger drag sets it while the finger is down (`dragging`); otherwise Root animates it to where the
 * chat is (open or not).
 */
class ChatSlide {
    /** Which edge a chat that a drag is sending off goes to: -1 left, 1 right, 0 its own (a DM left, a channel right; #469). */
    var leaveSign by androidx.compose.runtime.mutableIntStateOf(0)
    val f = androidx.compose.animation.core.Animatable(0f)
    var dragging by androidx.compose.runtime.mutableStateOf(false)
    /**
     * How far the window's safe drawing area came above the bottom edge when the chat's swipe began (px): the chat keeps
     * that space for as long as it is leaving, so it is laid out at its final size before it moves and nothing in it
     * re-lays-out as the keyboard goes and the list behind it grows (#835).
     */
    var leavingInset by androidx.compose.runtime.mutableIntStateOf(0)
    /** The same bottom without the keyboard (the window's own bars): what the chat keeps is the difference, the keyboard (#835). */
    var leavingBase by androidx.compose.runtime.mutableIntStateOf(0)
    /**
     * The chat's own pane swipe has begun (#835): the chat keeps its size and its composer buttons as they were while it
     * leaves, so nothing in it re-lays-out as the keyboard goes and the list behind it takes the whole height. Cleared when
     * the swipe springs back or another chat opens.
     */
    var leaving by androidx.compose.runtime.mutableStateOf(false)
    /**
     * The lists take no focus while a chat closes (#852): a chat that goes lets go of the focus it had (its composer's, or the
     * keyboard's), Compose gives it to the first focusable left — the topmost row of the list, half cut — and scrolls that row
     * into view as the list shows, so the list moved. True from the close until a couple of frames after the list is revealed.
     */
    var listsQuiet by androidx.compose.runtime.mutableStateOf(false)
    /**
     * The room whose composer and room's own bottom have been measured once (#908): the timeline's rest depends on where
     * the floating composer and the room's bottom edge are, which only a layout knows. A chat brushed in (a peek) is
     * composed on the very frame its pane reaches the finger, so drawn right then its messages rest where the unmeasured
     * inset leaves them — 144 dp low — and jump up a frame later. Root draws the pane as the chat only once its room has
     * measured itself, so its first drawn frame is its resting one. Cleared when the page is let go.
     */
    var measured by androidx.compose.runtime.mutableStateOf<String?>(null)
    /**
     * The chat keeps the keyboard's whole room as it is swiped away (#835): it had a keyboard up under it when the swipe began,
     * so the app above is laid out as if the keyboard were already gone and the chat is given that room whole, navigation bar
     * and all (the keyboard covered the bar too), and the bar's room is not asked for again under it (#908).
     */
    val keepingKeyboard: Boolean get() = leaving && leavingInset > leavingBase
}

/**
 * Which chats are locked with the phone's screen lock (#935): the lists draw a fingerprint on their rows (#942). The rows read
 * [epoch] so they redraw when a lock is set or taken off ([AppModel.locksChanged]); the answer itself is the shared model's.
 */
object LockMarks {
    val epoch = MutableStateFlow(0)
    fun changed() { epoch.value++ }
    fun has(roomId: String): Boolean = People.morpheus?.lockState(roomId)?.hasLock ?: false
}
