import Observation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers

final class TimelineBridge: TimelineListener, @unchecked Sendable {
    let handler: @Sendable ([TimelineRow]) -> Void
    init(_ handler: @escaping @Sendable ([TimelineRow]) -> Void) { self.handler = handler }
    func onRows(rows: [TimelineRow]) { handler(rows) }
}

@Observable
@MainActor
final class RoomModel {
    var rows: [TimelineRow] = []
    var atStart = false
    var loadingOlder = false
    var failed: String?
    private(set) var timeline: RoomTimeline?
    private var opening: Task<Void, Never>?
    nonisolated private let latest = Latest<[TimelineRow]>()

    /// The people of the room by user ID: their pictures for the read receipts.
    var people: [String: MemberItem] = [:]

    func loadPeople() async {
        guard let rows = try? await timeline?.members() else { return }
        var map: [String: MemberItem] = [:]
        for case let .member(member) in rows { map[member.userId] = member }
        people = map
    }

    func preview(_ url: String) async -> PreviewCard? {
        #if DEBUG
        if let fixture = MorpheusTestBridge.previewFixture { // (the e2e suite answers a card itself, after a wait like a real fetch)
            if fixture.ms > 0 { try? await Task.sleep(nanoseconds: fixture.ms * 1_000_000) }
            return PreviewCard(url: url, site: fixture.site, title: fixture.title, description: fixture.description, image: nil, imageWidth: nil, imageHeight: nil)
        }
        #endif
        return (try? await timeline?.linkPreview(url: url)) ?? nil
    }

    /// How far from the newest end the timeline rested when it was left scrolled away from it (nil at the newest end), so a chat that comes back is put exactly there.
    var restOffset: CGFloat?
    var visibleKeys: Set<String> = []
    /// The messages drawn with their name header: a row keeps it for the run, even when a page landing above makes it a continuation (#924, #922, as Android's DrawnHeaders), so no row shrinks under the reader.
    @ObservationIgnored var drawnHeaders: Set<String> = []
    func keepingHeader(_ message: MessageItem) -> MessageItem {
        if message.showHeader { drawnHeaders.insert(message.eventId ?? message.key); return message }
        guard drawnHeaders.contains(message.eventId ?? message.key) else { return message }
        var held = message
        held.showHeader = true
        return held
    }
    private var opened = false

    /// Opens the timeline once: a kept room that comes back is already open, with its rows (Android's kept rooms, #922).
    func open(_ morpheus: Morpheus, roomId: String, thread: String? = nil) async {
        if opened { await opening?.value; return }
        opened = true
        let task = Task { await self.openNow(morpheus, roomId: roomId, thread: thread) }
        opening = task
        await task.value
    }

    /// Lets the room go: its timeline stops (the eldest of the kept rooms, or every one on another account or a memory warning).
    func close() {
        typingTask?.cancel()
        typingTask = nil
        timeline = nil
        opened = false
        rows = []
    }

    private func openNow(_ morpheus: Morpheus, roomId: String, thread: String?) async {
        let bridge = TimelineBridge { [weak self] rows in
            if Marks.on, let text = Marks.pending {
                let echoed = rows.contains { if case let .message(m) = $0 { m.plainText == text } else { false } }
                Marks.mark("rows arrived: \(rows.count) rows, echo of the sent message \(echoed ? "in them" : "not in them")")
            }
            #if DEBUG
            if rows.isEmpty { DispatchQueue.main.async { if self?.rows.isEmpty == false { MorpheusTestBridge.note("rows arrived: 0 (the core snapshot is empty) after \(self?.rows.count ?? 0)") } } }
            #endif
            self?.latest.push(rows) {
                #if DEBUG
                if let was = self?.rows.count, $0.count < was, self?.loadingOlder == true || $0.isEmpty { MorpheusTestBridge.note("rows dropped \(was) -> \($0.count) (older page loading: \(self?.loadingOlder == true))") }
                #endif
                self?.rows = $0
                if Marks.on, Marks.pending != nil { Marks.mark("rows applied to the screen: \($0.count)") }
            }
        }
        #if DEBUG
        // The e2e and the simulator checks hold the first rows back, as a slow network does (#1007).
        if let ms = UInt64(ProcessInfo.processInfo.environment["MORPHEUS_OPEN_DELAY_MS"] ?? ""), ms > 0 { try? await Task.sleep(nanoseconds: ms * 1_000_000) }
        #endif
        do {
            if let thread {
                timeline = try await morpheus.openThread(roomId: roomId, rootEventId: thread, listener: bridge)
            } else {
                timeline = try await morpheus.openRoom(roomId: roomId, listener: bridge)
            }
            try? await timeline?.markRead()
        } catch {
            failed = "\(error)"
        }
    }

    /// Who is typing, as a line ("alice is typing"), nil when nobody is.
    var typing: String?
    private var typingTask: TaskHandle?
    private var lastTypingPing = Date.distantPast

    func watchTyping() async {
        let bridge = TypingBridge { [weak self] line in Task { @MainActor in self?.typing = line } }
        typingTask = try? await timeline?.watchTyping(listener: bridge)
    }

    /// Tell the room the person is typing (at most every 3 s), or has stopped.
    func typingChanged(empty: Bool) {
        if empty {
            lastTypingPing = .distantPast
            Task { try? await timeline?.stopTyping() }
        } else if Date().timeIntervalSince(lastTypingPing) > 3 {
            lastTypingPing = Date()
            Task { try? await timeline?.renewTyping() }
        }
    }

    func suggestions(for draft: String) async -> [SuggestionItem] {
        await timeline?.suggest(draft: draft) ?? []
    }

    func sendGallery(_ files: [GalleryFile], caption: String = "") async {
        await opening?.value
        try? await timeline?.sendGallery(caption: caption, files: files)
    }

    func sendFile(name: String, mime: String, bytes: Data) async {
        await opening?.value
        try? await timeline?.sendFile(name: name, mime: mime, bytes: bytes)
    }

    func loadOlder() async {
        guard let timeline, !loadingOlder, !atStart else {
            Marks.mark("loadOlder asked, not run (\(self.timeline == nil ? "no timeline" : loadingOlder ? "one is running" : "at the start"))")
            return
        }
        loadingOlder = true
        Marks.mark("loadOlder started with \(rows.count) rows")
        #if DEBUG
        if MorpheusTestBridge.olderDelayMs > 0 { try? await Task.sleep(nanoseconds: MorpheusTestBridge.olderDelayMs * 1_000_000) } // (the e2e suite holds each older page back)
        #endif
        if let reached = try? await timeline.loadOlder() { atStart = reached }
        #if DEBUG
        MorpheusTestBridge.note("loadOlder: \(rows.count) rows, at start \(atStart)")
        #endif
        loadingOlder = false
        Marks.mark("loadOlder done: at the start \(atStart), \(rows.count) rows now")
    }

    func send(_ text: String) async {
        // A message sent while the room is still opening waits for it, never dropped.
        Marks.pending = text
        Marks.mark("send called (the room is \(timeline == nil ? "still opening" : "open"))")
        await opening?.value
        Marks.mark("the room is open, sending")
        try? await timeline?.sendText(body: text)
        Marks.mark("sendText returned")
    }

    func reply(_ text: String, to eventId: String) async {
        await opening?.value
        try? await timeline?.sendReply(body: text, replyTo: eventId)
    }

    func edit(_ eventId: String, to text: String) async {
        try? await timeline?.editMessage(eventIdOf: eventId, body: text)
    }

    func delete(_ eventId: String) async {
        try? await timeline?.deleteMessage(eventIdOf: eventId)
    }

    /// The pills this screen's own taps added (`eventId|key`): the reader's own input shows at once and may grow the row (#938); anyone else's waits (#1016).
    var tappedReactions: Set<String> = []

    func react(_ eventId: String, _ key: String) async {
        tappedReactions.insert("\(eventId)|\(key)")
        Marks.mark("react \(key) on \(eventId) asked")
        do {
            try await timeline?.toggleReaction(eventIdOf: eventId, key: key)
            Marks.mark("react returned")
        } catch {
            Marks.mark("react failed: \(error)")
        }
    }
}

/// What the composer is doing: a new message, a reply to one, or a replacement of one of mine.
enum ComposerMode {
    case message
    case reply(MessageItem)
    case edit(MessageItem)
}

struct RoomView: View {
    @Environment(AppModel.self) private var model
    /// The room's model is a kept one (see `AppModel.roomModel`): the chat that comes back is the same model with its rows.
    private var room: RoomModel { model.roomModel(roomId, thread: thread) }
    @State private var draft = ""
    @State private var mode = ComposerMode.message
    @State private var sentCount = 0
    /// The newest row when the room first had rows: a message that comes after it rises in (#1029); the first load and older pages never do.
    @State private var baselineKey: String?
    @State private var nearBottom = true
    @State private var followLast = false
    /// The newest row the reader had when they went away from the newest end: what came after it is counted on the way back (#1020).
    @State private var awayFrom: String?
    /// Set once the person has scrolled: older messages are loaded by scrolling up to them, never as the room opens (a page asked for
    /// while it opens holds up the send of the first message behind it).
    @State private var scrolled = false
    @State private var sheet: RoomSheet?
    @State private var suggestions: [SuggestionItem] = []
    @State private var showEmoji = false
    @State private var showPhotos = false
    @State private var photos: [PhotosPickerItem] = []
    @State private var showFiles = false
    @State private var showCamera = false
    @State private var newVisible = false
    @State private var menuMessage: MessageItem?
    @State private var profileOf: ProfileTarget?
    @State private var memberMenuOf: MessageItem?
    @State private var shieldOf: MessageItem?
    @State private var composerHeight: CGFloat = 60
    /// The bar at the top of the screen (the timeline takes no safe areas), the bottom of the scroll view and the top of the composer, in the room's space.
    @State private var topInset: CGFloat = 0
    @State private var bottomInset: CGFloat = 0
    /// What the floating composer covers at the bottom of the (full-bleed) scroll view: itself and what is under it (the home indicator, or the keyboard).
    private var composerFootprint: CGFloat { composerHeight + bottomInset }
    @State private var chipsWidth: CGFloat = UIScreen.main.bounds.width - 24
    @State private var position = ScrollPosition(edge: .top)
    @State private var distanceFromNewest: CGFloat = 0
    @State private var jumping = false
    @State private var timelineContentHeight: CGFloat = 0
    @State private var timelineViewport: CGFloat = 0
    @Environment(\.openRoute) private var openRoute
    @Environment(\.startCall) private var startCall
    @FocusState private var composing: Bool
    let roomId: String
    let title: String
    /// Set when this is a thread: the event the replies hang from.
    var thread: String?

    var body: some View {
        // The timeline is FLIPPED (#1017): the scroll view and each row are turned over vertically, the newest message is the list's first item
        // (at its start, which is the screen's bottom) and an older page goes in at the END: a page that lands moves nothing that is drawn, with
        // no anchor arithmetic. Everything that has a direction below is written in the list's own: "start" is the newest end, "end" the oldest.
        VStack(spacing: 0) {
            ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 4) {
                    // Where the composer floats and, at the far end, the bar at the top: the scroll view takes no safe areas, so these are all there is.
                    Color.clear.frame(height: max(0, composerFootprint)).accessibilityHidden(true)
                    // Nothing yet: placeholders where the messages will be (Android's `SkeletonRows(7)`), never a blank page (#1007).
                    if room.rows.isEmpty, room.failed == nil { TimelineSkeleton().scaleEffect(y: -1) }
                    ForEach(Array(room.rows.reversed().enumerated()), id: \.element.key) { index, row in
                        rowView(row)
                            .scaleEffect(y: -1)
                            // VoiceOver reads oldest to newest, the order of the screen: the list's own order is newest first.
                            .accessibilitySortPriority(Double(index))
                            // The oldest row to come on screen asks for the page before it.
                            .onAppear {
                                if row.key == room.rows.first?.key { Marks.mark("the first row came on screen (scrolled \(scrolled))") }
                                room.visibleKeys.insert(row.key)
                                if scrolled, row.key == room.rows.first?.key { Task { await room.loadOlder() } }
                            }
                            .onDisappear { room.visibleKeys.remove(row.key) }
                            // The room's start, as Android's 1 dp marker above the first row (no layout of its own: it moves nothing).
                            .background(alignment: .top) {
                                if room.atStart, row.key == room.rows.first?.key {
                                    Color.clear.frame(height: 1).accessibilityElement().accessibilityLabel("Start of the conversation").testID("timeline-start")
                                }
                            }
                    }
                    if !room.atStart {
                        OlderSkeleton(loading: room.loadingOlder)
                            .scaleEffect(y: -1)
                            // On screen (and again after each page that lands while it still is): the page before is asked for.
                            .task(id: room.rows.count) { if scrolled { await room.loadOlder() } }
                            .onTapGesture { Task { await room.loadOlder() } }
                            .accessibilityAddTraits(.isButton)
                    } else {
                        // At the room's start the skeleton's place stays (empty, as Android keeps its height drawn invisible, #944): nothing at the end moves when the start is reached.
                        Color.clear.frame(height: OlderSkeleton.height).accessibilityHidden(true)
                    }
                    Color.clear.frame(height: topInset).accessibilityHidden(true)
                }
                // A message that arrives or is sent at the newest end while the reader follows it: the rows above ease up instead of jumping (only while following, and never for
                // the first load or older pages, which go in off screen: animating those moved the room open at its oldest end). The loading rows fade out as the first load
                // lands and the start marker takes the skeleton's place by fading (AGENTS.md section 4, #1029).
                .eases(arrivalKey)
                .eases(room.rows.isEmpty)
                .eases(room.atStart)
                .padding(.horizontal)
            }
            .modifier(LoadsWhenNearTheEnd(scrolled: $scrolled, typing: composing, rowCount: room.rows.count) { Task { await room.loadOlder() } })
            .coordinateSpace(name: "timeline")
            .modifier(HardScrollEdges())
            .scrollDismissesKeyboard(.immediately)
            .testID("timeline")
            .testProbe("timeline", "<timeline>")
            .ignoresSafeArea()
            .scaleEffect(y: -1)
            .scrollPosition($position)
            // Until the person scrolls, the list rests at its start (the newest message): the first measures of the composer must not leave it elsewhere.
            .onChange(of: composerFootprint) { _, _ in if !scrolled { position.scrollTo(edge: .top) } }
            .onChange(of: room.rows.count) { _, _ in if !scrolled { position.scrollTo(edge: .top) } }
            .onScrollGeometryChange(for: TimelineMetrics.self) { geometry in
                // The distance from the newest end: the offset itself (the list starts there).
                TimelineMetrics(distance: geometry.contentOffset.y + geometry.contentInsets.top,
                                content: geometry.contentSize.height, viewport: geometry.containerSize.height)
            } action: { _, now in
                distanceFromNewest = now.distance
                timelineContentHeight = now.content
                timelineViewport = now.viewport
                nearBottom = now.distance < 200
                // The jump has landed: following the newest is on again.
                if jumping, now.distance < 4 { jumping = false }
            }
            // A chat that comes back (a kept room) is put where it rested, when it was left scrolled away from the newest end.
            .onAppear {
                guard let rest = room.restOffset else { return }
                // The person had scrolled: the list does not rest at its start again as the composer is measured (that put a chat back at the newest end).
                scrolled = true
                DispatchQueue.main.async { position.scrollTo(y: rest) }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { if abs(distanceFromNewest - rest) > 2 { position.scrollTo(y: rest) } }
            }
            .onDisappear {
                room.restOffset = nearBottom ? nil : distanceFromNewest
            }
            // A new message shows when the person is near the newest end, and always after they sent one.
            .onChange(of: nearBottom) { _, near in awayFrom = near ? nil : room.rows.last?.key }
            .onChange(of: followLast) { _, now in if now { awayFrom = nil } }
            .onChange(of: room.rows.last?.key) { _, _ in
                // Something new arrived while a jump is going: the target moves with it.
                if jumping { position.scrollTo(edge: .top) }
            }
            .onChange(of: room.rows.last?.key) { _, key in
                guard let key, nearBottom || followLast else { return }
                followLast = false
                Marks.mark("scrolled to the newest message (near the bottom: \(nearBottom))")
                proxy.scrollTo(key, anchor: .top)
            }
            }
        }
        .coordinateSpace(name: "room")
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.top } action: { topInset = $0 }
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.bottom } action: { bottomInset = $0 }
        // The floating composer rides on the keyboard (the container's safe area), over the timeline's last screen.
        .overlay(alignment: .bottom) { composer }
        // The way to the newest message.
        .overlay(alignment: .bottomTrailing) {
            ZStack {
            if !nearBottom, !room.rows.isEmpty {
                Button {
                    Haptics.tap()
                    jumpToPresent()
                } label: {
                    Image(systemName: "chevron.down").font(.body.bold()).frame(width: geometry.target, height: geometry.target).accessibilityHidden(true)
                        .contentShape(Circle())
                }
                .glass(in: Circle(), interactive: true)
                .overlay(alignment: .topTrailing) {
                    if arrivedWhileAway > 0 {
                        Text(String(arrivedWhileAway)).font(.caption2.bold()).foregroundStyle(model.theme.onAccent)
                            .padding(.horizontal, 6).frame(minWidth: 18, minHeight: 18)
                            .background(model.theme.accent, in: Capsule())
                            .offset(x: 4, y: -4)
                            .testID("new-while-away")
                    }
                }
                .eases(arrivedWhileAway > 0)
                .padding(.trailing, geometry.side).padding(.bottom, composerHeight + geometry.side)
                .accessibilityLabel("Scroll to latest")
                .testID("scroll-to-latest")
                .transition(.scale(scale: 0.8).combined(with: .opacity))
            }
            }
            // The button fades and scales in and out (#1029); its transition was declared but nothing drove it. A timed ease, not a spring: the spring's tail kept
            // the view alive after it had faded, and it went in one more frame.
            .eases(nearBottom)
        }
        .background(model.theme.surface)
        .overlay {
            if let page = sheet {
                RoomSheetView(sheet: page, roomId: roomId, title: title, timeline: room.timeline)
                    .swipePage(back: { sheet = nil }, overlay: true)
                    .zIndex(1)
            }
        }
        .animation(Motion.slide, value: sheet)
        .sheet(item: $profileOf) { person in
            ProfileCardSheet(target: person, roomId: roomId, openRoom: { id, name in openRoute(.room(id: id, name: name)) })
        }
        .sheet(item: $shieldOf) { message in
            if let flag = message.shield {
                ShieldSheet(message: message, shield: flag,
                            profile: { profileOf = ProfileTarget(userId: message.senderId, name: message.senderName, avatar: message.senderAvatar) },
                            learnMore: { openRoute(.settingsPage("Security")) })
            }
        }
        .sheet(item: $memberMenuOf) { message in
            MenuSheet(title: message.senderName, load: { try await model.morpheus.memberMenuRows(roomId: roomId, userId: message.senderId) }, outcome: { outcome in
                if case let .openRoom(id) = outcome { openRoute(.room(id: id, name: message.senderName)) }
            })
        }
        .sheet(item: $menuMessage) { message in
            MenuSheet(title: message.senderName, load: { try await model.morpheus.messageMenuRows(roomId: roomId, message: message) }, outcome: { outcome in
                switch outcome {
                case .reply: actions.reply(message)
                case .thread: actions.thread(message)
                case .edit: actions.edit(message)
                case .delete: if let id = message.eventId { actions.delete(id) }
                case let .react(key): if let id = message.eventId { actions.react(id, key) }
                default: break
                }
            }, quickReactions: screenQuickReactions())
        }
        .photosPicker(isPresented: $showPhotos, selection: $photos, maxSelectionCount: 10, matching: .images)
        .onChange(of: photos) { _, items in if !items.isEmpty { Task { await attach(items) } } }
        .fileImporter(isPresented: $showFiles, allowedContentTypes: [.item]) { result in
            if case let .success(url) = result { Task { await attach(file: url) } }
        }
        .fullScreenCover(isPresented: $showCamera) {
            CameraPicker { data in Task { await room.sendGallery([GalleryFile(name: "photo.jpg", mime: "image/jpeg", bytes: data)]) } }.ignoresSafeArea()
        }
        .onAppear { if draft.isEmpty { draft = model.morpheus.draft(key: draftKey) ?? "" } }
        .task {
            await room.open(model.morpheus, roomId: roomId, thread: thread)
            await room.watchTyping()
            await room.loadPeople()
        }
        .sensoryFeedback(.success, trigger: sentCount)
        .onChange(of: room.rows.last?.key, initial: true) { _, key in if baselineKey == nil, let key { baselineKey = key } }
    }

    @ViewBuilder
    private func rowView(_ row: TimelineRow) -> some View {
        switch row {
        case let .message(message):
            MessageView(message: room.keepingHeader(message), actions: actions, newest: row.key == room.rows.last?.key,
                        arrives: baselineKey != nil && row.key == room.rows.last?.key && row.key != baselineKey)
        case let .date(_, timestampMs):
            HStack(spacing: 10) {
                Rectangle().fill(model.theme.muted.opacity(0.3)).frame(height: 1)
                Text(model.morpheus.dayLabel(timestampMs: timestampMs, nowMs: UInt64(Date().timeIntervalSince1970 * 1000)))
                    .font(.caption.weight(.semibold)).foregroundStyle(model.theme.muted).fixedSize()
                    .testID("date")
                Rectangle().fill(model.theme.muted.opacity(0.3)).frame(height: 1)
            }
            .padding(.vertical, 10)
        case .start:
            Text("This is the beginning of the room.").font(.footnote).foregroundStyle(model.theme.muted)
                .frame(maxWidth: .infinity).padding(.vertical, 8)
                .testID("room-start")
        case .new:
            HStack(spacing: 8) {
                Rectangle().fill(model.theme.danger).frame(height: 1)
                Text("New").font(.caption.bold()).foregroundStyle(model.theme.danger)
                    .testID("new-messages")
            }
            .onAppear { newVisible = true }
            .onDisappear { newVisible = false }
        }
    }

    private var actions: MessageActions {
        MessageActions(
            reply: { message in mode = .reply(message); composing = true },
            edit: { message in
                mode = .edit(message)
                draft = message.plainText
                composing = true
            },
            delete: { id in Task { await room.delete(id) } },
            react: { id, key in Task { await room.react(id, key) } },
            tappedReaction: { id, key in room.tappedReactions.contains("\(id)|\(key)") },
            more: { menuMessage = $0 },
            shield: { shieldOf = $0 },
            profile: { profileOf = ProfileTarget(userId: $0.senderId, name: $0.senderName, avatar: $0.senderAvatar) },
            person: { profileOf = $0 },
            memberMenu: { memberMenuOf = $0 },
            thread: { message in if let id = message.eventId { openRoute(.thread(roomId: roomId, root: id, name: title)) } },
            reader: { room.people[$0] },
            preview: { await room.preview($0) }
        )
    }

    /// The floating composer: glass over the timeline, the reply or edit chip above the field, and the field with the send button inside
    /// one rounded shape (the send button is a circle inset in it, so the radii are concentric: 18 + 4 = 22).
    private var composer: some View {
        VStack(alignment: .leading, spacing: 8) {
            // The line of who is typing keeps its place whether or not anyone is, so it never moves the rows above it.
            Text(room.typing ?? "").font(.caption).foregroundStyle(model.theme.muted).lineLimit(1)
                .padding(.leading, 8).frame(height: 16)
                .opacity(room.typing == nil ? 0 : 1)
                .animation(.easeOut(duration: 0.2), value: room.typing == nil)
                .accessibilityHidden(room.typing == nil)
                .testID("typing")
            if !suggestions.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(Array(suggestions.enumerated()), id: \.offset) { _, item in
                            Button {
                                Haptics.selection()
                                draft = item.draftAfter
                            } label: {
                                HStack(spacing: 6) {
                                    Text(item.label).font(.subheadline)
                                    if let detail = item.detail, item.label != detail, detail.count < 24 {
                                        Text(detail).font(.caption).foregroundStyle(model.theme.muted)
                                    }
                                }
                                .padding(.horizontal, 12).frame(minHeight: 44)
                            }
                            .glass(in: Capsule(), interactive: true)
                            .testID("suggestion")
                        }
                    }
                }
            }
            if let banner = modeBanner {
                HStack(spacing: 6) {
                    Image(systemName: modeSymbol).font(.footnote).foregroundStyle(model.theme.accent).accessibilityHidden(true)
                    Text(banner).font(.footnote).foregroundStyle(model.theme.text).lineLimit(1)
                        .testID("composer-mode")
                    Button { cancelMode() } label: {
                        Image(systemName: "xmark.circle.fill").foregroundStyle(model.theme.muted).accessibilityHidden(true)
                            .frame(minWidth: 44, minHeight: 44)
                            .contentShape(Rectangle())
                    }
                    .padding(.vertical, -12)
                    .accessibilityLabel("Cancel")
                    .testID("composer-cancel")
                }
                .padding(.leading, 12).padding(.trailing, 2)
                .glass(in: Capsule())
                .transition(.opacity.combined(with: .scale(scale: 0.95, anchor: .bottomLeading)))
            }
            // The message row's columns decide where everything sits (#761): the + button's centre is on the avatar column's centre and the typed text
            // starts on the message text's line; the buttons are concentric with the pill (the core's `concentric_end_cap_inset`).
            HStack(alignment: .bottom, spacing: 8) {
                HStack(alignment: .bottom, spacing: 0) {
                    Menu {
                        Button { showPhotos = true } label: { Label("Photo Library", systemImage: "photo.on.rectangle") }
                        Button { showCamera = true } label: { Label("Take Photo", systemImage: "camera") }
                            .disabled(!UIImagePickerController.isSourceTypeAvailable(.camera))
                        Button { showFiles = true } label: { Label("Choose File", systemImage: "doc") }
                    } label: {
                        Image(systemName: "plus").font(.body.weight(.semibold)).frame(width: geometry.target, height: geometry.target)
                            .contentShape(Rectangle())
                            .accessibilityHidden(true)
                    }
                    .accessibilityLabel(coreScreen("composer-bar").part("composer-bar").row("attach").label)
                    .testID("attach")
                    TextField("", text: $draft, prompt: placeholder, axis: .vertical)
                        .lineLimit(1...5)
                        .focused($composing)
                        .onChange(of: draft) { _, now in
                            Marks.mark("the draft has \(now.count) characters")
                            model.morpheus.setDraft(key: draftKey, text: now)
                            room.typingChanged(empty: now.isEmpty)
                        }
                        .padding(.horizontal, geometry.textGap)
                        .frame(minHeight: geometry.target)
                        .testID("composer")
                    Button { composing = false; withAnimation(Motion.slide) { showEmoji.toggle() } } label: {
                        Image(systemName: "face.smiling").font(.body).frame(width: geometry.target, height: geometry.target).contentShape(Rectangle())
                            .accessibilityHidden(true)
                    }
                    .accessibilityLabel(coreScreen("composer-bar").part("composer-bar").row("emoji-button").label)
                    .testID("emoji-button")
                }
                .padding(geometry.inset)
                .filledGlassBackground(in: RoundedRectangle(cornerRadius: CGFloat(screenTokens().pillRadius), style: .continuous))
                if canSend {
                    // Beside the pill, 8 pt from it, level with its buttons.
                    Button(action: send) {
                        Image(systemName: "arrow.up").font(.body.bold())
                            .accessibilityHidden(true)
                            .frame(width: geometry.target, height: geometry.target)
                            .foregroundStyle(model.theme.onAccentSolid)
                            .background(model.theme.accentSolid, in: Circle())
                            .contentShape(Rectangle())
                    }
                    .padding(.bottom, geometry.inset)
                    .accessibilityLabel(coreScreen("composer-bar").part("composer-bar").row("send").label)
                    .testID("send")
                    .transition(.scale.combined(with: .opacity))
                }
            }
            .eases(canSend)
            if showEmoji { EmojiPanel(pick: { draft += $0 }, backspace: { if !draft.isEmpty { draft.removeLast() } }).transition(.move(edge: .bottom)) }
            // They slide up and expand in (Medium2, emphasized decelerate), and out (Short4, emphasized accelerate), as Android's do.
            if !composing, thread == nil {
                chips.transition(.asymmetric(
                    insertion: .move(edge: .bottom).combined(with: .opacity).animation(.timingCurve(0.05, 0.7, 0.1, 1, duration: 0.3)),
                    removal: .move(edge: .bottom).combined(with: .opacity).animation(.timingCurve(0.3, 0, 0.8, 0.15, duration: 0.2))))
            }
        }
        .padding(.horizontal, geometry.side)
        .padding(.bottom, 6)
        .animation(.easeOut(duration: 0.2), value: modeBanner)
        .animation(.easeOut(duration: 0.2), value: suggestions.isEmpty)
        .eases(suggestions.map(\.label))
        .frame(maxWidth: .infinity, alignment: .leading)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { composerHeight = $0 }
        .testProbe("composer", "<composer>")
        .task(id: draft) {
            // Emoji shortcodes and @mentions: the core suggests, choosing one is the draft with it in.
            try? await Task.sleep(for: .milliseconds(120))
            guard !Task.isCancelled else { return }
            suggestions = draft.isEmpty ? [] : await room.suggestions(for: draft)
        }
    }

    /// A draft is kept for each room (and thread) until it is sent, by the core (the desktop's drafts file).
    private var draftKey: String { "draft-\(roomId)-\(thread ?? "")" }

    /// The composer's placeholder: the room's name, then its lock, closed when it is encrypted and open when it is not (Android's `ChatLabel`, #966).
    private var placeholder: Text {
        // swiftlint:disable:next accessibility_label_for_image
        Text(title + " ") + Text(Image(systemName: roomIsEncrypted ? "lock.fill" : "lock.open")) // (an accessibility accessory of the placeholder text)
    }

    /// The way back to the newest message, always (Android's `jumpToPresent`, #864): whatever the list is doing (a fling, older pages loading, the keyboard
    /// moving), the running motion is replaced; a long way is first brought to about 1400 pt above the newest, then the rest is one animated motion; a
    /// message that arrives meanwhile is followed. The button is never disabled.
    private func jumpToPresent() {
        jumping = true
        awayFrom = nil
        followLast = true
        if distanceFromNewest > 2500 {
            position.scrollTo(y: 1400)
        }
        withAnimation(.easeOut(duration: 0.35)) { position.scrollTo(edge: .top) }
    }

    /// How many messages have come in since the reader went away from the newest end.
    private var arrivedWhileAway: Int {
        guard let held = awayFrom, let index = room.rows.firstIndex(where: { $0.key == held }) else { return 0 }
        return room.rows[(index + 1)...].filter { if case .message = $0 { true } else { false } }.count
    }

    private var hasUnread: Bool { room.rows.contains { if case .new = $0 { true } else { false } } }

    /// Photos picked, a file chosen or a picture taken: sent through the core.
    private func attach(_ items: [PhotosPickerItem]) async {
        var files: [GalleryFile] = []
        for item in items {
            guard let data = try? await item.loadTransferable(type: Data.self) else { continue }
            let type = item.supportedContentTypes.first
            let ext = type?.preferredFilenameExtension ?? "jpg"
            files.append(GalleryFile(name: "photo-\(files.count + 1).\(ext)", mime: type?.preferredMIMEType ?? "image/jpeg", bytes: data))
        }
        photos = []
        if !files.isEmpty { await room.sendGallery(files) }
    }

    private func attach(file url: URL) async {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        guard let data = try? Data(contentsOf: url) else { return }
        let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        await room.sendFile(name: url.lastPathComponent, mime: mime, bytes: data)
    }

    /// The composer's arithmetic, ported from Android's (RoomScreen.kt, #761): formulas on the shared tokens, never literals.
    private var geometry: ComposerGeometry {
        let t = screenTokens()
        let inset = CGFloat(concentricEndCapInset(outer: t.pillRadius, size: t.target))
        let side = CGFloat(t.spaceLg + t.avatar / 2 - t.target / 2) - inset
        let textGap = CGFloat(t.spaceLg + t.avatar + t.spaceMd) - (side + inset + CGFloat(t.target))
        return ComposerGeometry(target: CGFloat(t.target), inset: inset, side: side, textGap: textGap)
    }

    /// The newest row while a message that came in after the room opened is being followed at the newest end; nil otherwise (the animation of the rows is keyed on it).
    private var arrivalKey: String? {
        guard let base = baselineKey, let last = room.rows.last?.key, last != base, nearBottom || followLast else { return nil }
        return last
    }

    private var canSend: Bool { !draft.trimmingCharacters(in: .whitespaces).isEmpty }

    private var modeSymbol: String {
        if case .edit = mode { return "pencil" }
        return "arrowshape.turn.up.left"
    }

    private var modeBanner: String? {
        switch mode {
        case .message: nil
        case let .reply(message): "Replying to \(message.senderName)"
        case .edit: "Editing message"
        }
    }

    private func cancelMode() {
        if case .edit = mode { draft = "" }
        mode = .message
    }

    private func send() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        Marks.mark("send tapped: the draft has \(text.count) characters, mode \(mode)")
        guard !text.isEmpty else { return }
        draft = ""
        model.morpheus.setDraft(key: draftKey, text: "")
        sentCount += 1
        followLast = true
        let current = mode
        mode = .message
        Task {
            switch current {
            case .message: await room.send(text)
            case let .reply(message):
                if let id = message.eventId { await room.reply(text, to: id) } else { await room.send(text) }
            case let .edit(message):
                if let id = message.eventId { await room.edit(id, to: text) }
            }
        }
    }
}

/// What a long press on a message can do.
struct MessageActions {
    var reply: (MessageItem) -> Void
    var edit: (MessageItem) -> Void
    var delete: (String) -> Void
    var react: (String, String) -> Void
    var tappedReaction: (String, String) -> Bool = { _, _ in false }
    var more: (MessageItem) -> Void = { _ in }
    var shield: (MessageItem) -> Void = { _ in }
    var profile: (MessageItem) -> Void = { _ in }
    var person: (ProfileTarget) -> Void = { _ in }
    var memberMenu: (MessageItem) -> Void = { _ in }
    var thread: (MessageItem) -> Void = { _ in }
    var reader: (String) -> MemberItem? = { _ in nil }
    var preview: (String) async -> PreviewCard? = { _ in nil }
}

extension MessageItem {
    /// The text a message carries, for edit and copy.
    var plainText: String {
        switch self.body {
        case let .text(text, _):
            return text
        case let .notice(text, _):
            return text
        case let .emote(text, _):
            return text
        case let .image(image):
            return image.caption
        case let .gallery(gallery):
            return gallery.caption.isEmpty ? "\(gallery.items.count) pictures" : gallery.caption
        case let .file(file):
            return file.name
        case let .other(summary):
            return summary
        }
    }
}

struct MessageView: View {
    @Environment(AppModel.self) private var model
    let message: MessageItem
    let actions: MessageActions
    /// The newest row of a timeline that follows its end: it may grow and push the timeline up (AGENTS.md section 4).
    var newest = false
    /// This row has just arrived at the newest end: it rises and fades in over 220 ms (#1029), drawn only, so nothing moves.
    var arrives = false
    @State private var entered: CGFloat?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private var shown: CGFloat { entered ?? ((!arrives || reduceMotion) ? 1 : 0) }
    /// Everything in the row that can change after it is drawn, as one value the row eases on.
    private var look: String {
        let kind = switch message.body {
        case .text: "text"
        case .notice: "notice"
        case .emote: "emote"
        case .image: "image"
        case .gallery: "gallery"
        case .file: "file"
        case .other: "other"
        }
        let pills = shownReactions.map { "\($0.key) \($0.count) \($0.mine)" }.joined(separator: ",")
        let flags = [message.showHeader, message.shield != nil, message.shield?.red ?? false, message.mentionsMe, message.replyTo != nil, message.sending, message.edited]
        return [kind, message.plainText, "\(flags)", pills, message.readBy.joined(separator: ","), message.previewUrl ?? "", message.thread?.latest ?? "", message.thread?.count ?? ""].joined(separator: "|")
    }
    /// The reactions this row was drawn with: another person's first reaction waits while the row is on screen (#1016, as Android's `reactionsWhileVisible`).
    @State private var drawnReactions: [ReactionItem]?
    @State private var who: ReactionItem?
    @State private var seen = false
    /// The reaction pill is 28 pt at the default size (#920) and grows with the text (the largest sizes, where a fixed 28 cut the emoji and the count off).
    @ScaledMetric(relativeTo: .title3) private var chipHeight: CGFloat = 28

    /// The quick reactions of the long-press menu.

    var body: some View {
        // Android's columns (RoomScreen.kt): a 16 pt gutter (the list's), a 40 pt picture, 12 pt, then the text: the text starts at 68 pt, the picture's
        // centre is at 36 pt, and the composer is aligned to the same numbers (#761).
        HStack(alignment: .top, spacing: CGFloat(screenTokens().spaceMd)) {
            // The picture stands beside a group's first message; the rows after it keep the column.
            Group {
                if message.showHeader {
                    Avatar(name: message.senderName, media: message.senderAvatar, size: CGFloat(screenTokens().avatar))
                        .pictureActions(tap: { actions.profile(message) }, longPress: { actions.memberMenu(message) })
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel(message.senderName)
                        .accessibilityAddTraits(.isButton)
                        .testID("msg-avatar")
                } else {
                    Color.clear.frame(width: CGFloat(screenTokens().avatar), height: 1)
                }
            }
            .frame(width: CGFloat(screenTokens().avatar))
            VStack(alignment: .leading, spacing: 2) {
                header
                replyQuote
                content
                linkPreview
                reactions
                threadChip
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            // The shield's column, after the content (Android's row ends with it): a tap says why.
            if let flag = message.shield { MessageShield(shield: flag) { actions.shield(message) } }
        }
        .padding(.top, message.showHeader ? 10 : 0)
        .padding(.vertical, 2)
        .accessibilityElement(children: .contain)
        .testID("message-row") // (Android's row tag: the whole row, its parts stay their own elements)
        .modifier(ArrivalEffect(progress: shown))
        .onAppear { if entered == nil { if reduceMotion { entered = 1 } else { withAnimation(.easeOut(duration: 0.22)) { entered = 1 } } } }
        .onAppear { if drawnReactions == nil { drawnReactions = message.reactions } }
        .onChange(of: message.reactions.map { "\($0.key) \($0.count) \($0.mine)" }) { _, _ in
            let now = message.reactions
            let drawn = others(drawnReactions ?? now)
            if newest || drawn.count == others(now).count { drawnReactions = now }
        }
        .background(message.mentionsMe ? model.theme.accent.opacity(0.14) : Color.clear, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        // Who has read up to here: a mark at the trailing end that takes no room, so a receipt arriving never moves a row.
        .overlay(alignment: .bottomTrailing) {
            if !message.readBy.isEmpty {
                // swiftlint:disable:next accessibility_trait_for_button
                HStack(spacing: -4) {
                    ForEach(Array(message.readBy.prefix(3)), id: \.self) { user in
                        let member = actions.reader(user)
                        Avatar(name: member?.name ?? String(user.dropFirst()), media: member?.avatar, size: 16)
                            .overlay(Circle().strokeBorder(model.theme.surface, lineWidth: 1))
                            // Each face is an element of its own, as on Android (VoiceOver reaches it; a tap lists who has read).
                            .accessibilityElement(children: .ignore)
                            .accessibilityLabel("Read by \(member?.name ?? String(user.dropFirst()))")
                            .accessibilityAddTraits(.isButton)
                            .accessibilityAction { seen = true }
                            .testID("read-face-\(user)")
                    }
                }
                // (2 pt up: the row is padded 2 pt below its last line, and Android's faces end at the message's bottom edge, the reactions' too.)
                .offset(y: -2)
                .contentShape(Capsule())
                .highPriorityGesture(TapGesture().onEnded { Haptics.tap(); seen = true }) // lint-ok: the faces are the control
                .accessibilityElement(children: .contain)
            }
        }
        // Whatever late news changes in a drawn row (a header, a shield, a reaction, a read mark, a thread chip, an edit, a card, the echo's dimming) fades or
        // slides in instead of switching (#1029); the core already keeps it from changing the row under the reader (AGENTS.md section 4).
        .eases(look)
        // A tap does nothing; a double tap starts a reply (as Android's message row does).
        .onTapGesture(count: 2) { if message.eventId != nil { Haptics.tap(); actions.reply(message) } } // lint-ok: the message row is not a button, Reply is its accessibility action
        // A long press opens the same sheet of actions Android has (the core's message menu), a bottom sheet, not a context menu.
        .onLongPressGesture(minimumDuration: 0.45) { Haptics.longPress(); actions.more(message) }
        .environment(\.messageSheet) { actions.more(message) }
    }

    @ViewBuilder
    private var header: some View {
        if message.showHeader {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(message.senderName).font(.subheadline.bold()).foregroundStyle(model.theme.accent)
                    .testID("sender")
                    .testProbe("msg-sender", message.senderName)
                Text(model.morpheus.messageTime(timestampMs: message.timestampMs, nowMs: UInt64(Date().timeIntervalSince1970 * 1000))).font(.caption).foregroundStyle(model.theme.muted)
                    .testID("time")
            }
        }
    }

    @ViewBuilder
    private var replyQuote: some View {
        if let reply = message.replyTo {
            let quoted: String = (reply.senderName ?? "") + " " + (reply.summary ?? "")
            HStack(spacing: 6) {
                Capsule().fill(model.theme.accent).frame(width: 3)
                Text(quoted).font(.footnote).foregroundStyle(model.theme.muted).lineLimit(1)
            }
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityElement(children: .combine)
            .testID("reply-quote")
        }
    }

    @ViewBuilder
    private var content: some View {
        if case let .image(image) = message.body {
            MediaImage(media: image.media, caption: image.caption, width: image.width, height: image.height)
        } else if case let .gallery(gallery) = message.body {
            GalleryGrid(gallery: gallery)
        } else if case let .file(file) = message.body {
            if file.kind == .video {
                VideoTile(name: file.name, media: file.media, poster: file.thumbnail, width: file.width, height: file.height)
            } else {
                FileRow(file: file)
            }
        } else {
            let shown: String = message.edited ? message.plainText + " (edited)" : message.plainText
            let isNotice = if case .notice = message.body { true } else { false }
            let isEmote = if case .emote = message.body { true } else { false }
            let faint = isNotice || message.isEvent
            if !message.lines.isEmpty {
                // (The core's lines already end with the faint " (edited)" mark, as Android's do: a suffix here said it twice.)
                RichText(lines: message.lines, suffix: "", sending: message.sending, faint: faint, italic: isEmote)
                    .testProbe("msg-body", message.plainText)
            } else {
                Text(shown)
                    .foregroundStyle(faint ? model.theme.muted : model.theme.text)
                    .italic(isEmote)
                // The instant local echo is greyed until the server has it (#397).
                .opacity(message.sending ? 0.5 : 1)
                .animation(.easeOut(duration: 0.25), value: message.sending)
                .accessibilityValue(message.sending ? "sending" : "sent")
                .testID("message")
                .testProbe("msg-body", message.plainText)
            }
        }
    }

    /// The reaction pills, as Android draws them (RoomScreen.kt, tuned in #920): 2 pt under the message (the column's own gap), 28 pt tall
    /// with no invisible padding above them, 8 pt apart, 12 pt by 4 pt inside, a 20 pt emoji. A tap adds or takes back the reaction; a long press
    /// lists who reacted, in a sheet.
    private var shownReactions: [ReactionItem] { drawnReactions ?? message.reactions }

    /// What another person's reaction changes in a row: the pills of everyone but this account (its own tap grows the row at once, #938).
    private func others(_ reactions: [ReactionItem]) -> [String] {
        reactions.filter { reaction in !(reaction.mine && message.eventId.map { actions.tappedReaction($0, reaction.key) } == true) }.map(\.key)
    }

    @ViewBuilder
    private var reactions: some View {
        if !shownReactions.isEmpty {
            HStack(spacing: 8) {
                ForEach(shownReactions, id: \.key) { reaction in
                    reactionChip(reaction)
                }
            }
        }
    }

    private func reactionChip(_ reaction: ReactionItem) -> some View {
        let shape = RoundedRectangle(cornerRadius: 12, style: .continuous)
        return HStack(spacing: 4) {
            Text(reaction.key).font(.title3)
            Text(String(reaction.count)).font(.subheadline)
        }
        .padding(.horizontal, 12)
        .frame(height: chipHeight)
        .foregroundStyle(model.theme.text)
        .background(reaction.mine ? model.theme.accent.opacity(0.2) : Color.clear, in: shape)
        .overlay(shape.strokeBorder(reaction.mine ? model.theme.accent : model.theme.raised, lineWidth: 1))
        .animation(.snappy(duration: 0.2), value: reaction.mine)
        .contentShape(shape)
        .onTapGesture { if let id = message.eventId { actions.react(id, reaction.key) } }
        .onLongPressGesture(minimumDuration: 0.45) { Haptics.longPress(); who = reaction }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(reaction.key + " " + String(reaction.count))
        .accessibilityValue(reaction.mine ? "You reacted" : "")
        .accessibilityAddTraits(.isButton)
        .testID("reaction")
        .sheet(isPresented: $seen) { PeopleSheet(screenId: "read-by-sheet", groups: [PeopleGroupItem(key: "seen", label: "", people: message.readBy)], people: actions.reader, open: actions.person) }
        .sheet(item: Binding(get: { who.flatMap { $0.key == reaction.key ? ReactionWho(reaction: $0) : nil } }, set: { if $0 == nil { who = nil } })) { item in
            let reactions = message.reactions
            PeopleSheet(
                screenId: "reactions-sheet",
                groups: reactions.map { PeopleGroupItem(key: $0.key, label: $0.emoji != nil ? String($0.count) : "\($0.key) \($0.count)", people: $0.senders) },
                first: reactions.firstIndex { $0.key == item.reaction.key } ?? 0,
                people: actions.reader,
                open: actions.person
            )
        }
    }

}

extension TimelineRow {
    /// What a row is, kept when rows come before it or after it (the same keys as Android's rowKey): a message's own key, a day by
    /// its time, the start and the unread divider once each.
    var key: String {
        switch self {
        case let .message(message): message.key
        case let .date(_, timestampMs): "date-\(timestampMs)"
        case .start: "start"
        case .new: "new"
        }
    }
}

/// Where the timeline is: how far its content top is below the top of the view (0 at the top, negative as it is scrolled away), the content's
/// height and the view's height.
private struct ContentMetrics: Equatable {
    var top: CGFloat = 0
    /// How far the list is from its start (the newest end).
    var offset: CGFloat = 0
    var height: CGFloat = 0
    var viewport: CGFloat = 0
}

/// On the scroll view: asks for the page before the first message when the person is within 300 pt of the top of the timeline and has
/// scrolled, and again when a page has arrived and the top is still near. When the messages do not even fill the screen there is nothing to
/// scroll: once the room has settled (it is not asked at once, a send during the opening must not queue behind it) the page is asked for
/// by itself. The position comes from the scroll geometry callback (iOS 18, the app's minimum: a preference on the content, which iOS 17 would
/// need, reported nothing on the CI runner).
private struct LoadsWhenNearTheEnd: ViewModifier {
    @Binding var scrolled: Bool
    /// The composer has the keyboard: a page prepended under the scroll view dismisses it (scrollDismissesKeyboard), so nothing is asked then.
    let typing: Bool
    let rowCount: Int
    let load: () -> Void
    @State private var metrics = ContentMetrics()
    @State private var shownAt = Date()
    @State private var firstTop: CGFloat?
    @State private var settled = false

    private var near: Bool { metrics.top > -300 }
    private var fits: Bool { metrics.height > 0 && metrics.viewport > 0 && metrics.height <= metrics.viewport }
    private var wantsMore: Bool { near && !typing && (scrolled || (settled && fits)) }

    private func apply(_ now: ContentMetrics) {
        let wasNear = near
        metrics = now
        // The person has scrolled when the content moved after the room settled (it lays out and anchors to the bottom while it
        // opens): no gesture is added on top of the timeline, which would compete with the system's edge swipe back.
        if Date().timeIntervalSince(shownAt) > 1.5 {
            if let firstTop, abs(now.offset - firstTop) > 40, !scrolled { scrolled = true }
            if firstTop == nil { firstTop = now.offset }
        }
        if near != wasNear { Marks.mark("near the top of the timeline: \(near) (scrolled \(scrolled), fits \(fits))") }
        if near, !wasNear, wantsMore { load() }
    }

    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: ContentMetrics.self) { geometry in
                ContentMetrics(top: -(geometry.contentSize.height - geometry.contentOffset.y - geometry.containerSize.height), offset: geometry.contentOffset.y + geometry.contentInsets.top, height: geometry.contentSize.height, viewport: geometry.containerSize.height)
            } action: { _, now in
                apply(now)
            }
            .task {
                try? await Task.sleep(for: .seconds(2))
                settled = true
                Marks.mark("the room has settled: content \(Int(metrics.height)) pt in a view of \(Int(metrics.viewport)) pt")
                if wantsMore { load() }
            }
            .onChange(of: scrolled) { _, _ in if wantsMore { load() } }
            .onChange(of: typing) { _, _ in if wantsMore { load() } }
            .onChange(of: rowCount) { _, _ in if wantsMore { load() } }
    }
}

/// iOS 26 fades what scrolls under a bar into a blur, which washes the text under it
/// out to near-white on the light theme (the contrast audit measured 1.0 to 4.0 there). A hard edge keeps the text drawn in its own colour.
private struct HardScrollEdges: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 26, *) {
            content.scrollEdgeEffectStyle(.hard, for: .bottom).softTopEdge()
        } else {
            content.softTopEdge()
        }
    }
}

extension View {
    /// A person's picture inside something that has gestures of its own (a message row's double tap and long press): the picture's tap and long press
    /// take priority, so the row never also fires (#992; Android's picture owns its pointer input).
    func pictureActions(tap: @escaping () -> Void, longPress: @escaping () -> Void) -> some View {
        contentShape(Circle())
            .highPriorityGesture(LongPressGesture(minimumDuration: 0.45).onEnded { _ in Haptics.longPress(); longPress() })
            .highPriorityGesture(TapGesture().onEnded { Haptics.tap(); tap() }) // lint-ok: the picture is the control, its own tap
    }
}

final class TypingBridge: TypingListener, @unchecked Sendable {
    let handler: @Sendable (String?) -> Void
    init(_ handler: @escaping @Sendable (String?) -> Void) { self.handler = handler }
    func onTyping(line: String?) { handler(line) }
}

/// The camera, for "Take Photo".
struct CameraPicker: UIViewControllerRepresentable {
    let picked: (Data) -> Void
    @Environment(\.dismiss) private var dismiss

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = context.coordinator
        return picker
    }

    func updateUIViewController(_: UIImagePickerController, context _: Context) {}
    func makeCoordinator() -> Coordinator { Coordinator(self) }

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let parent: CameraPicker
        init(_ parent: CameraPicker) { self.parent = parent }
        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            if let image = info[.originalImage] as? UIImage, let data = image.jpegData(compressionQuality: 0.85) { parent.picked(data) }
            parent.dismiss()
        }
        func imagePickerControllerDidCancel(_: UIImagePickerController) { parent.dismiss() }
    }
}

/// The emoji panel (Android's `panel` in the composer): inline under the message box, in place of the keyboard, the core's sections; a tap puts
/// the emoji in the draft.
struct EmojiPanel: View {
    @Environment(AppModel.self) private var model
    let pick: (String) -> Void
    /// The key beside the search box: a press takes back the emoji (the whole grapheme) before the end of the draft, holding it repeats (Android's BackspaceKey, #890).
    let backspace: () -> Void
    @State private var query = ""

    var body: some View {
        let panel = model.morpheus.emojiPanel(query: query)
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass").foregroundStyle(model.theme.muted).accessibilityHidden(true)
                    TextField("Search emoji", text: $query).textInputAutocapitalization(.never).autocorrectionDisabled().testID("emoji-search")
                }
                .padding(.horizontal, 14).frame(minHeight: 44)
                .glassBackground(in: Capsule())
                BackspaceKey(backspace: backspace)
            }
            .padding(.horizontal, 12).padding(.bottom, 8)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    ForEach(Array(panel.sections.enumerated()), id: \.offset) { _, section in
                        Text(section.heading).font(.footnote.bold()).foregroundStyle(model.theme.muted)
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 44))], spacing: 4) {
                            ForEach(section.cells, id: \.self) { glyph in
                                Button {
                                    model.morpheus.noteEmojiUsed(glyph: glyph)
                                    pick(glyph)
                                } label: { Text(glyph).font(.title).frame(width: 44, height: 44) }
                            }
                        }
                    }
                }
                .padding(.horizontal, 16)
            }
            // A search regroups the panel: sections and cells fade, the rest ease (#1029).
            .eases(query)
        }
        .frame(height: 300)
        .overlay(alignment: .topLeading) {
            Color.clear.frame(width: 1, height: 1).accessibilityElement().accessibilityLabel("Emoji panel").testID("emoji-panel")
        }
    }
}

/// The emoji panel's backspace: one press takes one emoji back, a press held for 0.4 s repeats every 50 ms (Android's BackspaceKey).
struct BackspaceKey: View {
    @Environment(AppModel.self) private var model
    let backspace: () -> Void

    var body: some View {
        Button {} label: {
            Image(systemName: "delete.left").accessibilityHidden(true)
                .foregroundStyle(model.theme.muted)
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(RepeatingKeyStyle(press: backspace))
        .accessibilityLabel("Backspace")
        .accessibilityAction(.default) { backspace() }
        .testID("emoji-backspace")
    }
}

/// A key that acts on the press and, held, again every 50 ms after 0.4 s.
private struct RepeatingKeyStyle: ButtonStyle {
    let press: () -> Void

    func makeBody(configuration: Configuration) -> some View {
        Repeater(pressed: configuration.isPressed, press: press) { configuration.label }
    }

    private struct Repeater<Label: View>: View {
        let pressed: Bool
        let press: () -> Void
        @ViewBuilder let label: Label
        @State private var repeating: Task<Void, Never>?

        var body: some View {
            label
                .onChange(of: pressed) { _, now in
                    repeating?.cancel()
                    guard now else { return }
                    press()
                    repeating = Task { @MainActor in
                        try? await Task.sleep(for: .milliseconds(400))
                        while !Task.isCancelled {
                            press()
                            try? await Task.sleep(for: .milliseconds(50))
                        }
                    }
                }
                .onDisappear { repeating?.cancel() }
        }
    }
}

extension MessageItem: Identifiable {
    public var id: String { key }
}

extension MessageView {
    /// The chip under a message with replies: it opens the thread as a page of its own.
    @ViewBuilder
    var threadChip: some View {
        if let thread = message.thread {
            Button { actions.thread(message) } label: {
                HStack(spacing: 6) {
                    Image(systemName: "bubble.left.and.bubble.right").font(.footnote)
                        .accessibilityHidden(true)
                    Text(thread.count).font(.footnote.bold())
                    if let latest = thread.latest { Text(latest).font(.footnote).foregroundStyle(model.theme.muted).lineLimit(1) }
                    Image(systemName: "chevron.right").font(.caption2).foregroundStyle(model.theme.muted)
                        .accessibilityHidden(true)
                }
                .padding(.horizontal, 10).frame(minHeight: 44)
                .foregroundStyle(model.theme.accent)
            }
            .testID("thread-chip")
        }
    }

    /// A link's card at a fixed height (a skeleton, then the card), so it never changes the row under what is being read.
    @ViewBuilder
    var linkPreview: some View {
        if let url = message.previewUrl, case .text = message.body {
            LinkCard(url: url, load: actions.preview)
        }
    }
}

struct LinkCard: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openURL) private var openURL
    let url: String
    let load: (String) async -> PreviewCard?
    @State private var card: PreviewCard?
    @State private var done = false

    static let height: CGFloat = 72

    var body: some View {
        HStack(spacing: 10) {
            Group {
                if let image = card?.image { MediaThumb(media: image) } else {
                    Image(systemName: "link").foregroundStyle(model.theme.muted)
                        .accessibilityHidden(true)
                }
            }
            .frame(width: Self.height - 16, height: Self.height - 16)
            .background(model.theme.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
            .eases(card?.image != nil)
            VStack(alignment: .leading, spacing: 2) {
                Text(card?.site ?? URL(string: url)?.host ?? url).font(.caption).foregroundStyle(model.theme.muted).lineLimit(1).testID("preview-site")
                Text(card?.title ?? (done ? url : " ")).font(.subheadline.bold()).foregroundStyle(model.theme.text).lineLimit(1).testID("preview-title")
                Text(card?.description ?? " ").font(.caption).foregroundStyle(model.theme.muted).lineLimit(1).testID("preview-description")
            }
            Spacer(minLength: 0)
        }
        .padding(8)
        .frame(maxWidth: 360, minHeight: Self.height, maxHeight: Self.height, alignment: .leading)
        .background(model.theme.raised, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .redacted(reason: done ? [] : .placeholder)
        .eases(done)
        // The texts are their own elements (the e2e suite reads the title); the whole card is one tappable element over them.
        .accessibilityElement(children: .contain)
        .overlay {
            Button { if let link = URL(string: url) { openURL(link) } } label: { Color.clear.contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .accessibilityLabel("Link \(card?.title ?? url)")
                .testID("preview-card")
        }
        .task(id: url) {
            card = await load(url)
            done = true
        }
    }
}

/// A small picture from the core, cropped to fill.
struct MediaThumb: View {
    let media: MediaHandle
    @State private var image: UIImage?

    var body: some View {
        Group {
            if let image { Image(uiImage: image).resizable().scaledToFill().accessibilityHidden(true) } else { Color.clear }
        }
        .eases(image != nil)
        .task(id: media.key()) {
            if let data = await media.thumbnail(width: 240, height: 240) { image = UIImage(data: data) }
        }
    }
}

extension RoomView {
    /// Call, Search, Pins and Info under the composer (Android's `ChatActions`, #502, #870, #888), from the core's definition (`screen_chat_chips`, the
    /// Info chip carries the room's lock, #966): four chips of equal width filling the row exactly as wide as the composer pill, 8 pt apart, 48 pt
    /// tall, each icon and label centred together, on glass. Only when an equal share cannot hold the widest label do they take their words' width and
    /// the row scrolls sideways, so no label is ever cut.
    var chips: some View {
        let definition = screenChatChips(encrypted: roomIsEncrypted)
        return ScrollView(.horizontal) {
            EqualChips(available: chipsWidth) {
                ForEach(definition.sections[0].items, id: \.id) { item in chip(item) }
            }
        }
        .eases(roomIsEncrypted)
        .scrollIndicators(.hidden)
        .scrollBounceBehavior(.basedOnSize)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { chipsWidth = $0 }
        .swipeExempt()
        .testID("chat-actions")
    }

    private func chip(_ item: ScreenItem) -> some View {
        Button {
            Haptics.tap()
            composing = false
            switch item.id {
            case "call-button": startCall(CallTarget(id: roomId, name: title))
            case "search-button": sheet = .search
            case "pinned-button": sheet = .pins
            default: sheet = .info
            }
        } label: {
            HStack(spacing: 8) {
                Image(systemName: Self.symbol(item.icon)).font(.body).accessibilityHidden(true)
                Text(item.label).font(.subheadline.weight(.medium)).lineLimit(1).minimumScaleFactor(0.8).fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, 6)
            .frame(maxWidth: .infinity, minHeight: 48)
            .contentShape(Capsule())
        }
        .filledGlass(in: Capsule(), interactive: true)
        .testID(item.id)
    }

    /// The core's semantic icon as an SF Symbol.
    static func symbol(_ icon: ScreenIcon?) -> String {
        switch icon {
        case .phone: "phone"
        case .search: "magnifyingglass"
        case .pin: "pin"
        case .lock: "lock"
        case .lockOpen: "lock.open"
        case .info: "info.circle"
        default: "circle"
        }
    }

    /// Whether the room is end-to-end encrypted (its row says so).
    var roomIsEncrypted: Bool {
        (model.sidebar?.scopes ?? []).flatMap { $0.sections.flatMap(\.rooms) }.first { $0.id == roomId }?.isEncrypted ?? false
    }
}

/// Android's chip row layout (`ChatActions`): the chips are equal in width and fill the row, `gap` apart, the leftover points going to the first
/// chips so the row ends exactly at its edge; only when an equal share cannot hold the widest chip are they as wide as their own content, and the
/// row is wider than its space (the caller scrolls it).
struct EqualChips: Layout {
    var available: CGFloat
    var gap: CGFloat = 8
    var height: CGFloat = 48

    private func widths(_ subviews: Subviews) -> [CGFloat] {
        let count = CGFloat(subviews.count)
        guard count > 0 else { return [] }
        let natural = subviews.map { $0.sizeThatFits(.unspecified).width }
        let share = ((available - gap * (count - 1)) / count).rounded(.down)
        if (natural.max() ?? 0) * 0.8 <= share {  // (a label may scale down to 80%, `minimumScaleFactor` on the chip, before the chips give up their equal width)
            let extra = Int(available - gap * (count - 1) - share * count)
            return natural.indices.map { share + ($0 < extra ? 1 : 0) }
        }
        return natural
    }

    func sizeThatFits(proposal _: ProposedViewSize, subviews: Subviews, cache _: inout ()) -> CGSize {
        let w = widths(subviews)
        return CGSize(width: w.reduce(0, +) + gap * CGFloat(max(0, w.count - 1)), height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal _: ProposedViewSize, subviews: Subviews, cache _: inout ()) {
        var x = bounds.minX
        for (view, width) in zip(subviews, widths(subviews)) {
            view.place(at: CGPoint(x: x, y: bounds.minY), proposal: ProposedViewSize(width: width, height: height))
            x += width + gap
        }
    }
}

struct ReactionWho: Identifiable {
    let reaction: ReactionItem
    var id: String { reaction.key }
}

/// One tab of the people sheet: its label (an emoji and its count) and the people under it (user IDs).
struct PeopleGroupItem {
    let key: String
    let label: String
    let people: [String]
}

/// The people list both "Seen by" and a reaction's long press open (Android's `PeopleSheet`, #601, #602), a bottom sheet from the core's definition
/// (#963: `reactions-sheet` or `read-by-sheet`): the title, a tab per group (with more than one), and a row per person (picture and name).
struct PeopleSheet: View {
    @Environment(AppModel.self) private var model
    let screenId: String
    let groups: [PeopleGroupItem]
    let people: (String) -> MemberItem?
    /// Opens a person's profile card (a tap on a row), once this sheet is gone.
    let open: (ProfileTarget) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var selected: Int

    init(screenId: String, groups: [PeopleGroupItem], first: Int = 0, people: @escaping (String) -> MemberItem?, open: @escaping (ProfileTarget) -> Void = { _ in }) {
        self.screenId = screenId
        self.groups = groups
        self.people = people
        self.open = open
        _selected = State(initialValue: min(max(first, 0), max(groups.count - 1, 0)))
    }

    var body: some View {
        let def = coreScreen(screenId)
        let title = def.part("people-title").items[0]
        let tab = def.part("people-tabs").items[0]
        let rows = def.part("people-list").items
        VStack(alignment: .leading, spacing: 0) {
            Text(title.label).font(.headline).foregroundStyle(model.theme.text).padding(.horizontal, 16).padding(.vertical, 12)
                .testID(title.id)
            if groups.count > 1 {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(Array(groups.enumerated()), id: \.offset) { index, group in
                            Button { Haptics.selection(); selected = index } label: { Text(group.label).font(.subheadline) }
                                .buttonStyle(.bordered).buttonBorderShape(.capsule).tint(index == selected ? model.theme.accentSolid : model.theme.muted)
                            .testID("\(tab.id)-\(group.key)")
                            .accessibilityAddTraits(index == selected ? .isSelected : [])
                        }
                    }
                    .padding(.horizontal, 12).padding(.bottom, 8)
                }
            }
            List {
                ForEach(groups.indices.contains(selected) ? groups[selected].people : [], id: \.self) { user in
                    let member = people(user)
                    let shown = member?.name ?? String(user.dropFirst().split(separator: ":").first ?? "")
                    Button {
                        Haptics.tap()
                        dismiss()
                        Task { try? await Task.sleep(for: .milliseconds(450)); open(ProfileTarget(userId: user, name: shown, avatar: member?.avatar)) }
                    } label: {
                        HStack(spacing: 16) {
                            Avatar(name: shown, media: member?.avatar, size: 40)
                            Text(shown).foregroundStyle(model.theme.text)
                        }
                        .contentShape(Rectangle())
                    }
                    .accessibilityElement(children: .combine)
                    .testID("\(rows[rows.count - 1].id)-\(user)")
                }
                .listRowBackground(model.theme.raised)
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .testID(rows[0].id)
        }
        // The tab chosen, the tabs and the people listed follow the reactions while the sheet is open: tints blend, rows fade (#1029).
        .eases(selected)
        .eases(groups.map(\.key))
        .background(model.theme.surface)
        .presentationDetents([.medium])
        .presentationDragIndicator(.visible)
        .accessibilityElement(children: .contain)
        .testID(def.id)
    }
}

/// What the timeline measures about its scroll view.
struct TimelineMetrics: Equatable {
    var distance: CGFloat = 0
    var content: CGFloat = 0
    var viewport: CGFloat = 0
}

/// The composer's measures, from the shared tokens (Android's #761 arithmetic).
struct ComposerGeometry {
    let target: CGFloat
    let inset: CGFloat
    let side: CGFloat
    let textGap: CGFloat
}

/// A message arriving at the newest end rises 8 pt and fades in, both driven by one animated number (#1029); drawn only, so no row moves. In a debug
/// build each frame's progress is noted for the e2e suite's sampler (the row's frame does not change while a layer transform animates).
struct ArrivalEffect: ViewModifier, Animatable {
    var progress: CGFloat

    var animatableData: CGFloat {
        get { progress }
        set { progress = newValue }
    }

    func body(content: Content) -> some View {
        #if DEBUG
        if progress < 1 { MorpheusTestBridge.note("arrival \(progress)") }
        #endif
        return content.opacity(progress).offset(y: 8 * (1 - progress))
    }
}
