@preconcurrency import BackgroundTasks
import SwiftUI
@preconcurrency import UserNotifications

/// Message notifications on the iPhone, Phase 1 (#1033): local notifications, no push. The words, who notifies (the homeserver's push rules: mutes,
/// mentions, the DMs setting), this device's switches and the room on screen are the core's (`watchNotices`, as Android's `previewPush`); this file
/// only hands each one to the system, asks for the permission, opens the room a tap names, sets the badge and schedules the background refresh.
///
/// While the app is in front nothing is posted (Android: `Push.visible`, the screen shows the message itself). When it goes to the background the
/// sync goes on for the grace period iOS allows, and what arrives then is posted; after that iOS decides when `BGAppRefreshTask` runs, which is
/// best effort: without APNs there is no way to be woken for a message.
@MainActor
final class Notifier: NSObject, UNUserNotificationCenterDelegate {
    static let shared = Notifier()
    static let refreshId = "dev.morpheus.ios.refresh"
    static let replyAction = "dev.morpheus.ios.reply"
    static let readAction = "dev.morpheus.ios.read"
    private static let category = "message"

    private(set) var status: UNAuthorizationStatus = .notDetermined
    /// A room a tap named, until the lists are there to open it.
    var roomToOpen: String?
    var onOpen: (@MainActor () -> Void)?
    private var watch: TaskHandle?
    private var bridge: NoticeBridge?

    /// At launch (before the first scene): the delegate, the actions and the background task, which iOS wants registered by then.
    func install() {
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        let read = UNNotificationAction(identifier: Self.readAction, title: "Mark as read", options: [])
        let reply = UNTextInputNotificationAction(identifier: Self.replyAction, title: "Reply", options: [], textInputButtonTitle: "Send", textInputPlaceholder: "Message")
        center.setNotificationCategories([UNNotificationCategory(identifier: Self.category, actions: [read, reply], intentIdentifiers: [], options: [])])
        BGTaskScheduler.shared.register(forTaskWithIdentifier: Self.refreshId, using: nil) { task in
            guard let task = task as? BGAppRefreshTask else { return }
            let box = Unchecked(task)
            Task { @MainActor in await Notifier.shared.refresh(box.value) }
        }
        Task { await refreshStatus() }
    }

    func refreshStatus() async {
        status = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus
    }

    /// The system's question (the first time only; after a refusal it is the system Settings' to change).
    @discardableResult
    func requestPermission() async -> Bool {
        let granted = (try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge])) ?? false
        await refreshStatus()
        return granted
    }

    /// Starts announcing what arrives (when signed in); `catchUp` is the background refresh, which also announces what came in meanwhile.
    func watch(_ core: Morpheus, catchUp: Bool = false) {
        watch?.cancel()
        let bridge = NoticeBridge { [weak self] item in Task { @MainActor in self?.post(item) } }
        self.bridge = bridge
        watch = try? core.watchNotices(listener: bridge, catchUp: catchUp)
    }

    func stopWatching() {
        watch?.cancel()
        watch = nil
    }

    private func post(_ item: NoticeItem) {
        // The app in front shows the message itself.
        guard UIApplication.shared.applicationState != .active, status == .authorized || status == .provisional else { return }
        let content = UNMutableNotificationContent()
        content.title = item.title
        content.body = item.body
        content.sound = item.sound ? .default : nil
        content.threadIdentifier = item.roomId
        content.categoryIdentifier = Self.category
        content.userInfo = ["room": item.roomId, "event": item.eventId]
        content.interruptionLevel = item.isMention ? .timeSensitive : .active
        for path in [item.imagePath, item.iconPath].compactMap({ $0 }) {
            // The system moves an attachment's file, so it gets a copy.
            let copy = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + "-" + URL(fileURLWithPath: path).lastPathComponent)
            if (try? FileManager.default.copyItem(atPath: path, toPath: copy.path)) != nil,
               let attachment = try? UNNotificationAttachment(identifier: "picture", url: copy) {
                content.attachments = [attachment]
                break
            }
        }
        // The event's id names the request: the same message is never announced twice.
        UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: item.eventId, content: content, trigger: nil))
    }

    /// The number on the icon: the core's unread count (rooms not muted).
    func setBadge(_ count: UInt64) {
        guard status == .authorized || status == .provisional else { return }
        UNUserNotificationCenter.current().setBadgeCount(Int(count))
    }

    /// A room is open: its notifications go, as Android's `forget`.
    func clear(room id: String) {
        let center = UNUserNotificationCenter.current()
        center.getDeliveredNotifications { delivered in
            let gone = delivered.filter { $0.request.content.threadIdentifier == id }.map(\.request.identifier)
            if !gone.isEmpty { center.removeDeliveredNotifications(withIdentifiers: gone) }
        }
    }

    // MARK: The grace period

    private var grace = UIBackgroundTaskIdentifier.invalid

    /// Leaving the app asks iOS for the time it allows a task to finish (about 30 s): the sync goes on, and what arrives is posted. Then the app is
    /// suspended and only the background refresh can wake it.
    func beginGrace() {
        guard grace == .invalid else { return }
        grace = UIApplication.shared.beginBackgroundTask(withName: "morpheus-sync") { [weak self] in Task { @MainActor in self?.endGrace() } }
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(25))
            self?.endGrace()
        }
    }

    func endGrace() {
        guard grace != .invalid else { return }
        UIApplication.shared.endBackgroundTask(grace)
        grace = .invalid
    }

    // MARK: Background refresh

    /// Asks iOS for a refresh no sooner than 15 minutes from now; iOS decides when (and whether) it runs.
    func scheduleRefresh() {
        let request = BGAppRefreshTaskRequest(identifier: Self.refreshId)
        request.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        try? BGTaskScheduler.shared.submit(request)
    }

    /// The system woke the app: sync for a short while, announce what came in since the app was last in front, and ask for the next one.
    private func refresh(_ task: BGAppRefreshTask) async {
        scheduleRefresh()
        let core = AppModel.sharedCore
        let wasRunning = core.account() != nil
        var signedIn = wasRunning
        if !signedIn { signedIn = ((try? await core.restoreSession()) ?? nil) != nil }
        guard signedIn else {
            task.setTaskCompleted(success: true)
            return
        }
        let expired = Flag()
        let box = Unchecked(task)
        task.expirationHandler = { _ = box; expired.raise() }
        watch(core, catchUp: true)
        // Give the sync its turn: until it runs, then a few seconds for the news to come through (the system allows about 30 s).
        let state = SyncState()
        let sync = try? core.watchSync(listener: state)
        for second in 0..<25 where !expired.raised {
            if second >= 4 && state.value == "running" { break }
            try? await Task.sleep(for: .seconds(1))
        }
        if !expired.raised { try? await Task.sleep(for: .seconds(3)) }
        sync?.cancel()
        core.noticesSeenNow()
        stopWatching()
        if !wasRunning && UIApplication.shared.applicationState == .background { try? await core.suspend() }
        task.setTaskCompleted(success: !expired.raised)
    }

    /// A tap on a notification: that chat opens (once the lists are there, on a cold start).
    func open(room: String) {
        roomToOpen = room
        onOpen?()
    }

    // MARK: UNUserNotificationCenterDelegate

    nonisolated func userNotificationCenter(_: UNUserNotificationCenter, willPresent _: UNNotification) async -> UNNotificationPresentationOptions {
        // Posted only while the app is away; one that arrives as it comes back is not shown over the screen.
        []
    }

    /// The completion-handler form, with the handler called on the main thread: the `async` form's thunk called it from a background thread, and UIKit
    /// (iOS 26) then raised "Call must be made on main thread" in its snapshot update and ended the app, so a tap on a notification crashed it (#1033).
    nonisolated func userNotificationCenter(_: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler completionHandler: @escaping () -> Void) {
        let info = response.notification.request.content.userInfo
        let room = info["room"] as? String
        let event = info["event"] as? String ?? ""
        let action = response.actionIdentifier
        let words = (response as? UNTextInputNotificationResponse)?.userText.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let done = Unchecked(completionHandler)
        Task { @MainActor in
            defer { done.value() }
            guard let room else { return }
            switch action {
            case Self.replyAction:
                if !words.isEmpty { Task { try? await replyFromPush(dataDir: AppModel.dataDir, roomId: room, text: words) } }
            case Self.readAction:
                Task { try? await readFromPush(dataDir: AppModel.dataDir, roomId: room, eventId: event) }
                self.clear(room: room)
            default:
                self.open(room: room)
            }
        }
    }
}

final class NoticeBridge: NoticeListener, @unchecked Sendable {
    let handler: @Sendable (NoticeItem) -> Void
    init(_ handler: @escaping @Sendable (NoticeItem) -> Void) { self.handler = handler }
    func onNotice(item: NoticeItem) { handler(item) }
}

/// The sync state the core last told.
final class SyncState: SyncListener, @unchecked Sendable {
    private let lock = NSLock()
    private var state = ""
    var value: String { lock.withLock { state } }
    func onSyncState(state: String) { lock.withLock { self.state = state } }
}

/// A value the system hands over on its own queue, used on the main actor only.
struct Unchecked<T>: @unchecked Sendable {
    let value: T
    init(_ value: T) { self.value = value }
}

/// Set once, from any thread (the background task's time is up).
final class Flag: @unchecked Sendable {
    private let lock = NSLock()
    private var set = false
    var raised: Bool { lock.withLock { set } }
    func raise() { lock.withLock { set = true } }
}
