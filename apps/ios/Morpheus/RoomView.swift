import Observation
import SwiftUI
import UIKit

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
    private var timeline: RoomTimeline?
    private var opening: Task<Void, Never>?
    nonisolated private let latest = Latest<[TimelineRow]>()

    func open(_ morpheus: Morpheus, roomId: String) async {
        let task = Task { await self.openNow(morpheus, roomId: roomId) }
        opening = task
        await task.value
    }

    private func openNow(_ morpheus: Morpheus, roomId: String) async {
        let bridge = TimelineBridge { [weak self] rows in
            if Marks.on, let text = Marks.pending {
                let echoed = rows.contains { if case let .message(m) = $0 { m.plainText == text } else { false } }
                Marks.mark("rows arrived: \(rows.count) rows, echo of the sent message \(echoed ? "in them" : "not in them")")
            }
            self?.latest.push(rows) {
                self?.rows = $0
                if Marks.on, Marks.pending != nil { Marks.mark("rows applied to the screen: \($0.count)") }
            }
        }
        do {
            timeline = try await morpheus.openRoom(roomId: roomId, listener: bridge)
            try? await timeline?.markRead()
        } catch {
            failed = "\(error)"
        }
    }

    func loadOlder() async {
        guard let timeline, !loadingOlder, !atStart else {
            Marks.mark("loadOlder asked, not run (\(self.timeline == nil ? "no timeline" : loadingOlder ? "one is running" : "at the start"))")
            return
        }
        loadingOlder = true
        Marks.mark("loadOlder started with \(rows.count) rows")
        if let reached = try? await timeline.loadOlder() { atStart = reached }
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

    func react(_ eventId: String, _ key: String) async {
        try? await timeline?.toggleReaction(eventIdOf: eventId, key: key)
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
    @State private var room = RoomModel()
    @State private var draft = ""
    @State private var mode = ComposerMode.message
    @State private var sentCount = 0
    /// Set once the person has scrolled: older messages are loaded by scrolling up to them, never as the room opens (a page asked for
    /// while it opens holds up the send of the first message behind it).
    @State private var scrolled = false
    @FocusState private var composing: Bool
    let roomId: String
    let title: String

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 4) {
                    if !room.atStart {
                        Button { Task { await room.loadOlder() } } label: {
                            Text("Load earlier messages").font(.footnote).foregroundStyle(model.theme.text)
                                .frame(maxWidth: .infinity, minHeight: 44)
                                .contentShape(Rectangle())
                        }
                            .accessibilityIdentifier("load-older")
                            .onAppear { if scrolled { Task { await room.loadOlder() } } }
                    }
                    ForEach(room.rows, id: \.key) { row in
                        rowView(row)
                            // The first row to come on screen asks for the page before it: a row has its own identity, so each
                            // new first row (after a page is prepended) appears, and asks, again.
                            .onAppear {
                                if row.key == room.rows.first?.key { Marks.mark("the first row came on screen (scrolled \(scrolled))") }
                                if scrolled, row.key == room.rows.first?.key { Task { await room.loadOlder() } }
                            }
                    }
                }
                .padding(.horizontal)
                .modifier(ContentProbe())
            }
            .modifier(LoadsWhenNearTheTop(scrolled: $scrolled, rowCount: room.rows.count) { Task { await room.loadOlder() } })
            .coordinateSpace(name: "timeline")
            .defaultScrollAnchor(.bottom)
            .scrollDismissesKeyboard(.interactively)
            .accessibilityIdentifier("timeline")
            composer
        }
        .background(model.theme.surface)
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .task { await room.open(model.morpheus, roomId: roomId) }
        .sensoryFeedback(.success, trigger: sentCount)
    }

    @ViewBuilder
    private func rowView(_ row: TimelineRow) -> some View {
        switch row {
        case let .message(message):
            MessageView(message: message, actions: actions)
        case let .date(label, _):
            Text(label).font(.caption).foregroundStyle(model.theme.muted)
                .frame(maxWidth: .infinity).padding(.vertical, 8)
        case .start:
            Text("This is the beginning of the room.").font(.footnote).foregroundStyle(model.theme.muted)
                .frame(maxWidth: .infinity).padding(.vertical, 8)
                .accessibilityIdentifier("room-start")
        case .new:
            Text("New").font(.caption.bold()).foregroundStyle(model.theme.danger)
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
            react: { id, key in Task { await room.react(id, key) } }
        )
    }

    private var composer: some View {
        VStack(spacing: 0) {
            if let banner = modeBanner {
                HStack {
                    Text(banner).font(.footnote).foregroundStyle(model.theme.muted).lineLimit(1)
                        .accessibilityIdentifier("composer-mode")
                    Spacer()
                    Button { cancelMode() } label: { Image(systemName: "xmark.circle.fill").accessibilityHidden(true) }
                        .frame(minWidth: 44, minHeight: 44)
                        .accessibilityLabel("Cancel")
                        .accessibilityIdentifier("composer-cancel")
                }
                .padding(.horizontal)
            }
            HStack(alignment: .bottom, spacing: 8) {
                TextField("Message", text: $draft, axis: .vertical)
                    .lineLimit(1...5)
                    .focused($composing)
                    .padding(10)
                    .background(model.theme.raised, in: RoundedRectangle(cornerRadius: 18))
                    .accessibilityIdentifier("composer")
                Button(action: send) {
                    Image(systemName: "arrow.up.circle.fill").font(.largeTitle)
                }
                .frame(minWidth: 44, minHeight: 44)
                .disabled(draft.trimmingCharacters(in: .whitespaces).isEmpty)
                .accessibilityLabel("Send")
                .accessibilityIdentifier("send")
            }
            .padding(.horizontal)
            .padding(.vertical, 8)
        }
        .background(model.theme.background)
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
        guard !text.isEmpty else { return }
        draft = ""
        sentCount += 1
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
}

extension MessageItem {
    /// The text a message carries, for edit and copy.
    var plainText: String {
        switch self.body {
        case let .text(text, _):
            return text
        case let .image(image):
            return image.caption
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

    /// The quick reactions of the long-press menu.
    private let quick = ["\u{1F44D}", "\u{2764}\u{FE0F}", "\u{1F602}", "\u{1F389}"]

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            header
            replyQuote
            content
            reactions
        }
        .contextMenu { menu }
    }

    @ViewBuilder
    private var header: some View {
        if message.showHeader {
            HStack(spacing: 8) {
                Avatar(name: message.senderName, media: message.senderAvatar, size: 24)
                Text(message.senderName).font(.subheadline.bold()).foregroundStyle(model.theme.accent)
                Text(message.time).font(.caption).foregroundStyle(model.theme.muted)
            }
            .padding(.top, 8)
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
            .accessibilityIdentifier("reply-quote")
        }
    }

    @ViewBuilder
    private var content: some View {
        if case let .image(image) = message.body {
            MediaImage(media: image.media, caption: image.caption, width: image.width, height: image.height)
        } else {
            let shown: String = message.edited ? message.plainText + " (edited)" : message.plainText
            Text(shown)
                .foregroundStyle(model.theme.text)
                // The instant local echo is greyed until the server has it (#397).
                .opacity(message.sending ? 0.5 : 1)
                .accessibilityValue(message.sending ? "sending" : "sent")
                .accessibilityIdentifier("message")
        }
    }

    @ViewBuilder
    private var reactions: some View {
        if !message.reactions.isEmpty {
            HStack(spacing: 6) {
                ForEach(message.reactions, id: \.key) { reaction in
                    reactionChip(reaction)
                }
            }
        }
    }

    private func reactionChip(_ reaction: ReactionItem) -> some View {
        let fill: Color = reaction.mine ? model.theme.accent.opacity(0.3) : model.theme.raised
        let label: String = reaction.key + " " + String(reaction.count)
        return Button {
            if let id = message.eventId { actions.react(id, reaction.key) }
        } label: {
            Text(label).font(.footnote)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 10).padding(.vertical, 4)
                .background(fill, in: Capsule())
                .foregroundStyle(model.theme.text)
                // The 44 pt touch target is in the label, so the text has room to grow with Dynamic Type inside it.
                .frame(minHeight: 44)
                .contentShape(Rectangle())
        }
        .accessibilityIdentifier("reaction")
    }

    @ViewBuilder
    private var menu: some View {
        if let id = message.eventId {
            Button { actions.reply(message) } label: { Label("Reply", systemImage: "arrowshape.turn.up.left") }
            ForEach(quick, id: \.self) { key in
                Button(key) { actions.react(id, key) }
            }
            Button { UIPasteboard.general.string = message.plainText } label: { Label("Copy", systemImage: "doc.on.doc") }
            if message.canEdit {
                Button { actions.edit(message) } label: { Label("Edit", systemImage: "pencil") }
            }
            if message.canDelete {
                Button(role: .destructive) { actions.delete(id) } label: { Label("Delete", systemImage: "trash") }
            }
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
    var height: CGFloat = 0
    var viewport: CGFloat = 0
}

private struct ContentMetricsKey: PreferenceKey {
    static let defaultValue = ContentMetrics()
    static func reduce(value: inout ContentMetrics, nextValue: () -> ContentMetrics) { value = nextValue() }
}

/// The height of the timeline's scroll view (the preference fallback).
private struct ViewportKey: PreferenceKey {
    static let defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = nextValue() }
}

/// Whether the content's position is read with a preference (before iOS 18, which has no scroll geometry callback; MORPHEUS_FORCE_PREFERENCE_SCROLL
/// makes a test run it on the newer simulator).
private let usesPreferenceScroll: Bool = {
    if ProcessInfo.processInfo.environment["MORPHEUS_FORCE_PREFERENCE_SCROLL"] != nil { return true }
    if #available(iOS 18, *) { return false }
    return true
}()

/// On the timeline's content: its frame in the "timeline" coordinate space, passed up as a preference (the fallback before iOS 18).
private struct ContentProbe: ViewModifier {
    func body(content: Content) -> some View {
        if usesPreferenceScroll {
            content.background(GeometryReader { proxy in
                let frame = proxy.frame(in: .named("timeline"))
                Color.clear.preference(key: ContentMetricsKey.self, value: ContentMetrics(top: frame.minY, height: frame.height, viewport: 0))
            })
        } else {
            content
        }
    }
}

/// On the scroll view: asks for the page before the first message when the person is within 300 pt of the top of the timeline and has
/// scrolled, and again when a page has arrived and the top is still near. When the messages do not even fill the screen there is nothing to
/// scroll: once the room has settled (it is not asked at once, a send during the opening must not queue behind it) the page is asked for
/// by itself. Position: the scroll geometry callback on iOS 18 and later, a preference (see ContentProbe) before.
private struct LoadsWhenNearTheTop: ViewModifier {
    @Binding var scrolled: Bool
    let rowCount: Int
    let load: () -> Void
    @State private var metrics = ContentMetrics()
    @State private var viewportFromPreference: CGFloat = 0
    @State private var shownAt = Date()
    @State private var firstTop: CGFloat?
    @State private var settled = false

    private var near: Bool { metrics.top > -300 }
    private var fits: Bool { metrics.height > 0 && metrics.viewport > 0 && metrics.height <= metrics.viewport }
    private var wantsMore: Bool { near && (scrolled || (settled && fits)) }

    private func apply(_ now: ContentMetrics) {
        let wasNear = near
        metrics = now
        // The person has scrolled when the content moved after the room settled (it lays out and anchors to the bottom while it
        // opens): no gesture is added on top of the timeline, which would compete with the system's edge swipe back.
        if Date().timeIntervalSince(shownAt) > 1.5 {
            if let firstTop, abs(now.top - firstTop) > 40, !scrolled { scrolled = true }
            if firstTop == nil { firstTop = now.top }
        }
        if near != wasNear { Marks.mark("near the top of the timeline: \(near) (scrolled \(scrolled), fits \(fits), \(usesPreferenceScroll ? "preference" : "scroll geometry"))") }
        if near, !wasNear, wantsMore { load() }
    }

    @ViewBuilder
    private func tracked(_ content: Content) -> some View {
        if usesPreferenceScroll {
            content
                .background(GeometryReader { proxy in Color.clear.preference(key: ViewportKey.self, value: proxy.size.height) })
                .onPreferenceChange(ViewportKey.self) { viewportFromPreference = $0 }
                .onPreferenceChange(ContentMetricsKey.self) { now in
                    var next = now
                    next.viewport = viewportFromPreference
                    Marks.mark("preference: top \(Int(next.top)), content \(Int(next.height)), view \(Int(next.viewport))")
                    apply(next)
                }
        } else if #available(iOS 18, *) {
            content.onScrollGeometryChange(for: ContentMetrics.self) { geometry in
                ContentMetrics(top: -(geometry.contentOffset.y + geometry.contentInsets.top), height: geometry.contentSize.height, viewport: geometry.containerSize.height)
            } action: { _, now in
                apply(now)
            }
        } else {
            content
        }
    }

    func body(content: Content) -> some View {
        tracked(content)
            .task {
                try? await Task.sleep(for: .seconds(2))
                settled = true
                Marks.mark("the room has settled: content \(Int(metrics.height)) pt in a view of \(Int(metrics.viewport)) pt")
                if wantsMore { load() }
            }
            .onChange(of: scrolled) { _, _ in if wantsMore { load() } }
            .onChange(of: rowCount) { _, _ in if wantsMore { load() } }
    }
}
