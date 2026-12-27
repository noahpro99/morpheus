import Foundation
import Observation
import UIKit

/// What the app knows: the session, the channel list. Everything else is Rust (crates/ffi).
@Observable
@MainActor
final class AppModel {
    enum Phase { case launching, signedOut, signedIn }

    var phase = Phase.launching
    var signingIn = false
    var error: String?
    var sidebar: Sidebar?
    var theme = Theme()

    /// Created off the main thread in `start()` (it touches the disk); every screen that uses it is behind the launching phase.
    let nav = Navigator()
    private(set) var morpheus: Morpheus!
    /// Whether the look in use is a light one (Light): it picks the system's own chrome (keyboard, alerts, status bar), never the system's setting.
    var themeIsLight = false
    /// Tests start from nothing (`-reset`): the data folder goes in `makeCore`, and what the app keeps in UserDefaults (the chats opened last, the look chosen)
    /// goes here, first: it survives the app being launched again on the same simulator, so one test's opened chat was the next one's highlighted row.
    nonisolated private static let defaultsReady: Bool = {
        if CommandLine.arguments.contains("-reset"), let id = Bundle.main.bundleIdentifier { UserDefaults.standard.removePersistentDomain(forName: id) }
        return true
    }()
    /// A look picked on the Appearance page: kept across launches, so the system's light or dark does not write over it.
    var themeChosen = AppModel.defaultsReady && UserDefaults.standard.bool(forKey: "theme-chosen") {
        didSet { UserDefaults.standard.set(themeChosen, forKey: "theme-chosen") }
    }
    /// The room opened last: its row is drawn selected on the lists (Android's "Last opened").
    var lastOpenedRoom: String?
    /// The chats opened last on each list, as the core keeps the record (what a swipe at the end of a list reopens and what each list marks).
    var lastChats = UserDefaults.standard.string(forKey: "last-chats") ?? "" {
        didSet { UserDefaults.standard.set(lastChats, forKey: "last-chats") }
    }
    /// The rail entry the channel list shows (Android's `scopeKey`): kept by the core (`kept_ui`) and read before the first frame, so what a person taps
    /// is never undone by a restore that comes later (#1006).
    var scopeKey = "rooms"
    /// The room that was open when the app last ended (#1010): reopened once, when the lists are known, and only if the person has not already gone somewhere.
    @ObservationIgnored var pendingRoom: String?
    /// The messages that mentioned me since the app started, newest last (the Inbox's Mentions, #448), watched from sign-in as Android's `rawMentions` is,
    /// so a mention that came before the Inbox was opened is there.
    var rawMentions: [MentionItem] = []
    private var seenMentions: Set<String> = []
    private var mentionTask: TaskHandle?
    /// Whether the Verify banner shows: this device is not verified, or cannot read the key backup yet (Android's `SecurityBanner`). It follows the
    /// security state as it changes (a reset, a recovery key, a verification), not only the first time it is read (#1001).
    var verifyBanner = false
    private var securityTask: TaskHandle?
    /// The QR sign-in on the sign-in screen (#969): the code to show, then each step; nil until the server answers.
    var qrState: QrSignInState?
    @ObservationIgnored var qrTask: Task<Void, Never>?
    /// Signing in another account beside this one (the sign-in screen over the lists).
    var addingAccount = false
    let defaultHomeserver: String
    private var sidebarTask: TaskHandle?
    private var syncTask: TaskHandle?
    /// The chat that is open, and whether the app is in front: a message in it is not announced while the person is looking at it.
    @ObservationIgnored private var openRoom: String?
    @ObservationIgnored private var appActive = true
    private var started = false
    nonisolated private let latest = Latest<Sidebar>()
    /// The rooms whose timelines stay open for a swipe back (Android's `KEPT_ROOMS`).
    static let keptRoomsLimit = 4
    @ObservationIgnored var keptRooms: [String: RoomModel] = [:]
    @ObservationIgnored var keptOrder: [String] = []

    init() {
        let env = ProcessInfo.processInfo.environment
        defaultHomeserver = env["MORPHEUS_HOMESERVER"] ?? "matrix.org"
        NotificationCenter.default.addObserver(forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in self?.forgetRoomModels() }
        }
    }

    /// The folder of everything the core keeps.
    nonisolated static var dataDir: String {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("morpheus", isDirectory: true).path
    }

    /// The one core of the process: the app's screens and the background refresh (which can wake the app with no screen) share it.
    nonisolated static let sharedCore: Morpheus = makeCore()

    /// The core and its folder, made away from the main thread: file work there stalled the first screen on slow disks.
    nonisolated private static func makeCore() -> Morpheus {
        let base = URL(fileURLWithPath: dataDir, isDirectory: true)
        // Tests start from nothing (`-reset`).
        if CommandLine.arguments.contains("-reset") {
            try? FileManager.default.removeItem(at: base)
        }
        try? FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        guard let core = try? Morpheus(dataDir: base.path) else {
            fatalError("the core did not start")
        }
        return core
    }

    func start() async {
        guard !started else { return }
        started = true
        morpheus = await Task.detached(priority: .userInitiated) { Self.sharedCore }.value
        applyTheme()
        let kept = morpheus.keptUi()
        scopeKey = kept.scope ?? "rooms"
        pendingRoom = kept.room
        if CommandLine.arguments.contains("-reset") {
            phase = .signedOut
            return
        }
        if let account = morpheus.account() { signedIn(account) } else if let account = try? await morpheus.restoreSession() {
            signedIn(account)
        } else {
            phase = .signedOut
        }
    }

    func signIn(homeserver: String, username: String, password: String) async {
        signingIn = true
        error = nil
        do {
            let account = try await morpheus.login(homeserver: homeserver, username: username, password: password)
            if addingAccount {
                sidebarTask?.cancel()
                sidebar = nil
                addingAccount = false
            }
            signedIn(account)
        } catch {
            self.error = Self.sentence(error)
        }
        signingIn = false
    }

    func signOut() async {
        sidebarTask?.cancel()
        try? await morpheus.logout()
        morpheus.forgetKeptUi()
        verifyBanner = false
        securityTask?.cancel()
        mentionTask?.cancel()
        mentionTask = nil
        Notifier.shared.stopWatching()
        Notifier.shared.setBadge(0)
        rawMentions = []
        seenMentions = []
        scopeKey = "rooms"
        pendingRoom = nil
        sidebar = nil
        phase = .signedOut
    }

    /// The look the core keeps, as Android reads `appearance()` at startup: Dark until a theme is picked (the core's default), whatever the
    /// system's light or dark is (sign-in, the launch screen and onboarding included).
    private func applyTheme() {
        guard let morpheus else { return }
        let look = morpheus.appearance()
        theme = Theme(look.palette)
        themeIsLight = look.palette.isLight
    }

    func signedIn(_: Account) {
        phase = .signedIn
        Task {
            let bridge = SidebarBridge { [weak self] sidebar in
                self?.latest.push(sidebar) { self?.sidebar = $0; self?.restorePendingRoom(); self?.openRoomFromNotice(); self?.updateBadge() }
            }
            sidebarTask = try? await morpheus.watchSidebar(listener: bridge)
            let mentions = MentionBridge { [weak self] items in Task { @MainActor in self?.rawMentions = items } }
            securityTask?.cancel()
            securityTask = try? await morpheus.watchSecurityChanges(listener: SecurityBridge { [weak self] in Task { @MainActor in await self?.refreshSecurity() } })
            mentionTask?.cancel()
            mentionTask = try? morpheus.watchMentions(listener: mentions)
            Notifier.shared.watch(morpheus)
        }
    }

    // The scope lists the screens show.
    var directMessages: [RoomItem] {
        sidebar?.scopes.filter { $0.kind == .dms }.flatMap { $0.sections.flatMap(\.rooms) } ?? []
    }

    var servers: [ScopeItem] {
        sidebar?.scopes.filter { $0.kind == .server } ?? []
    }

    func scope(_ key: String) -> ScopeItem? {
        sidebar?.scopes.first { $0.key == key }
    }
}

final class SidebarBridge: SidebarListener, @unchecked Sendable {
    let handler: @Sendable (Sidebar) -> Void
    init(_ handler: @escaping @Sendable (Sidebar) -> Void) { self.handler = handler }
    func onSidebar(sidebar: Sidebar) { handler(sidebar) }
}

/// Android's `Haptics` (#485), one for one: a tap on something that handled it (light), a swipe that goes through or a sheet let go (commit),
/// a step of a scrub (tick), taking hold of a handle (grab), the long press that opens a sheet (long press).
enum Haptics {
    static func selection() { UISelectionFeedbackGenerator().selectionChanged() }
    static func tap() { UIImpactFeedbackGenerator(style: .light).impactOccurred() }
    static func commit() { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
    static func tick() { UISelectionFeedbackGenerator().selectionChanged() }
    static func grab() { UIImpactFeedbackGenerator(style: .rigid).impactOccurred() }
    static func longPress() { UIImpactFeedbackGenerator(style: .heavy).impactOccurred() }
    static func sent() { UINotificationFeedbackGenerator().notificationOccurred(.success) }
}

/// Whole-snapshot feeds can fire many times a second while a sync settles; the screen takes the newest at most every 200 ms.
final class Latest<Value>: @unchecked Sendable {
    private let lock = NSLock()
    private var value: Value?
    private var scheduled = false

    func push(_ new: Value, apply: @escaping @MainActor (Value) -> Void) {
        lock.lock()
        value = new
        let first = !scheduled
        scheduled = true
        lock.unlock()
        guard first else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [self] in
            lock.lock()
            let next = value
            value = nil
            scheduled = false
            lock.unlock()
            if let next { MainActor.assumeIsolated { apply(next) } }
        }
    }
}

extension AppModel {
    /// What the rail shows: every scope but the direct messages (the servers, favourites, the bridged networks), as Android's rail does.
    var railScopes: [ScopeItem] {
        sidebar?.scopes.filter { $0.kind != .dms } ?? []
    }
}

extension AppModel {
    /// A theme picked on the Appearance page: it stays, whatever the system's light or dark does after.
    func choose(theme key: String) {
        themeChosen = true
        if let look = try? morpheus.setTheme(key: key) { theme = Theme(look.palette); themeIsLight = look.palette.isLight }
    }
}

extension AppModel {
    /// The invitations to rooms, servers and chats.
    var invites: [InviteItem] { sidebar?.invites ?? [] }

    func accept(invite: InviteItem) async { try? await morpheus.acceptInvite(roomIdOf: invite.id) }
    func decline(invite: InviteItem) async { try? await morpheus.declineInvite(roomIdOf: invite.id) }

    /// Another saved account becomes the signed-in one: the lists are watched again for it.
    func switchTo(account key: String) async {
        guard let account = try? await morpheus.switchAccount(key: key) else { return }
        forgetRoomModels()
        sidebarTask?.cancel()
        sidebar = nil
        signedIn(account)
    }

    /// What the screen does after a menu item ran in the core (the rest was done there). Returns text for an alert, if the item has one.
    func handle(_ outcome: MenuOutcome) async -> String? {
        switch outcome {
        case let .copy(text): UIPasteboard.general.string = text
        case let .leave(roomId, _): try? await morpheus.leaveRoom(roomId: roomId)
        case .signOut: await signOut()
        case .addAccount: addingAccount = true
        case let .notYet(label): return "\(label) is not on iPhone yet."
        case let .page(kind, roomId, extra):
            nav.push(.roomPage(kind: kind, roomId: roomId, extra: extra))
        default: break
        }
        return nil
    }
}

final class BrowserLauncher: UrlLauncher, @unchecked Sendable {
    func openUrl(url: String) -> Bool {
        guard let link = URL(string: url) else { return false }
        DispatchQueue.main.async { UIApplication.shared.open(link) }
        return true
    }
}

extension AppModel {
    func register(homeserver: String, username: String, password: String) async {
        signingIn = true
        error = nil
        do {
            finishSignIn(try await morpheus.register(homeserver: homeserver, username: username, password: password))
        } catch {
            self.error = "\(error)"
        }
        signingIn = false
    }

    /// Signed in: leaves the add-account state and shows the app.
    func finishSignIn(_ account: Account) {
        if addingAccount {
            sidebarTask?.cancel()
            sidebar = nil
            addingAccount = false
        }
        signedIn(account)
    }

    /// Whether the first-run steps are to be shown (not in the UI tests, which start from nothing every time).
    var onboardingDue: Bool {
        ProcessInfo.processInfo.environment["MORPHEUS_SKIP_ONBOARDING"] == nil && morpheus.onboardingDue()
    }
}

extension AppModel {
    /// A room was opened: it is the last chat of its list.
    func noteOpened(room id: String) {
        let scopes = sidebar?.scopes ?? []
        guard let scope = scopes.first(where: { $0.sections.contains { $0.rooms.contains { $0.id == id } } }),
              let room = scope.sections.flatMap(\.rooms).first(where: { $0.id == id }) else { return }
        lastOpenedRoom = id
        lastChats = lastChatsOpened(kept: lastChats, room: id, isDm: room.isDm, server: scope.kind == .server ? scope.key : nil)
    }
}

extension AppModel {
    /// The model of a room (or of a thread on it): the one that was open if it still is. A chat that comes back, by a swipe or a tap and back, is the
    /// same chat with the rows and place it rested with (Android's `roomModel`, #922, #901). The last four are kept; the eldest is closed.
    func roomModel(_ id: String, thread: String? = nil) -> RoomModel {
        let key = id + "|" + (thread ?? "")
        if let kept = keptRooms[key] {
            keptOrder.removeAll { $0 == key }
            keptOrder.append(key)
            return kept
        }
        let made = RoomModel()
        keptRooms[key] = made
        keptOrder.append(key)
        while keptOrder.count > Self.keptRoomsLimit {
            let eldest = keptOrder.removeFirst()
            keptRooms.removeValue(forKey: eldest)?.close()
        }
        return made
    }

    /// Lets every kept room go: another account is in front, or the app is short of memory.
    func forgetRoomModels() {
        let all = Array(keptRooms.values)
        keptRooms.removeAll()
        keptOrder.removeAll()
        for kept in all { kept.close() }
    }

    /// A room row being pressed has its timeline opened before the finger lifts, so the tap that opens it only slides it in (Android's `warm`,
    /// #901). Never a locked room: opening it would load its messages before the password.
    func warm(room id: String) {
        guard !morpheus.lockState(roomId: id).locked else { return }
        let kept = roomModel(id)
        Task { await kept.open(morpheus, roomId: id) }
    }
}

extension AppModel {
    /// The person chose a server: it is the one the list shows, and the one a restart shows.
    func selectScope(_ key: String) {
        scopeKey = key
        morpheus.keepUi(field: .scope, value: key)
    }

    /// A room that is open (or none) is what a restart comes back to.
    func keepOpenRoom(_ id: String?) {
        pendingRoom = nil
        openRoom = id
        morpheus.setRoomOnScreen(roomId: appActive ? id : nil)
        if let id { Notifier.shared.clear(room: id) }
        morpheus.keepUi(field: .room, value: id)
    }

    /// The chat that was open when the app ended comes back (Android's `openRoomWhenKnown`): once, from the first lists, in place with no slide,
    /// never over a page the person already opened and never a locked room.
    func restorePendingRoom() {
        guard let id = pendingRoom, let sidebar else { return }
        pendingRoom = nil
        guard nav.stack.isEmpty,
              let room = sidebar.scopes.flatMap({ $0.sections.flatMap(\.rooms) }).first(where: { $0.id == id }),
              !morpheus.lockState(roomId: id).locked else { return }
        nav.pushInPlace(.room(id: id, name: room.name))
    }
}

extension AppModel {
    /// The mentions not opened yet, leaving out chats locked with a password (Android's `mentions`).
    var mentions: [MentionItem] {
        rawMentions.filter { !seenMentions.contains($0.eventId) && !morpheus.lockState(roomId: $0.roomId).locked }
    }

    /// Opens the chat a mention is in; the mention is read, and the Inbox closes (Android's `openMention`).
    func openMention(_ item: MentionItem) {
        seenMentions.insert(item.eventId)
        if case .inbox? = nav.stack.last { nav.pop() }
        nav.push(.room(id: item.roomId, name: item.roomName))
    }
}

final class SecurityBridge: SecurityListener, @unchecked Sendable {
    let handler: @Sendable () -> Void
    init(_ handler: @escaping @Sendable () -> Void) { self.handler = handler }
    func onChange() { handler() }
}

extension AppModel {
    /// Reads the security state again and moves the Verify banner with it. Nothing shows until the backup's state is known.
    @discardableResult
    func refreshSecurity() async -> SecurityStatus? {
        guard let status = try? await morpheus.securityStatus() else { return nil }
        if status.recovery != .unknown { verifyBanner = !(status.deviceVerified && status.recovery != .needsKey) }
        return status
    }
}

extension AppModel {
    /// The app came to the front or went away. Away, nothing is on screen (so the open chat's messages are announced too) and the core is told what has
    /// been seen, for the background refresh.
    func appMoved(active: Bool) {
        appActive = active
        guard phase == .signedIn else { return }
        morpheus.setRoomOnScreen(roomId: active ? openRoom : nil)
        if active {
            Notifier.shared.endGrace()
            if let openRoom { Notifier.shared.clear(room: openRoom) }
            Task { await Notifier.shared.refreshStatus() }
        } else {
            morpheus.noticesSeenNow()
            Notifier.shared.scheduleRefresh()
            Notifier.shared.beginGrace()
        }
    }

    /// The number on the icon follows the unread messages (rooms not muted).
    func updateBadge() {
        Notifier.shared.setBadge(morpheus.badgeCount())
    }

    /// A tap on a notification opens that chat: from the lists, once they are there (a cold start waits for the first lists). A locked chat stays shut.
    func openRoomFromNotice() {
        guard phase == .signedIn, let id = Notifier.shared.roomToOpen, let sidebar else { return }
        Notifier.shared.roomToOpen = nil
        guard let room = sidebar.scopes.flatMap({ $0.sections.flatMap(\.rooms) }).first(where: { $0.id == id }),
              !morpheus.lockState(roomId: id).locked else { return }
        pendingRoom = nil
        if case let .room(open, _)? = nav.stack.last, open == id { return }
        nav.clear()
        nav.pushInPlace(.room(id: id, name: room.name))
    }
}
