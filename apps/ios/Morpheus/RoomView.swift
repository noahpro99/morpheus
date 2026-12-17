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
    private(set) var timeline: RoomTimeline?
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
    @State private var room = RoomModel()
    @State private var draft = ""
    @State private var mode = ComposerMode.message
    @State private var sentCount = 0
    @State private var nearBottom = true
    @State private var followLast = false
    /// Set once the person has scrolled: older messages are loaded by scrolling up to them, never as the room opens (a page asked for
    /// while it opens holds up the send of the first message behind it).
    @State private var scrolled = false
    @State private var sheet: RoomSheet?
    @FocusState private var composing: Bool
    let roomId: String
    let title: String

    var body: some View {
        VStack(spacing: 0) {
            ScrollViewReader { proxy in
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
            }
            .modifier(LoadsWhenNearTheTop(scrolled: $scrolled, typing: composing, rowCount: room.rows.count) { Task { await room.loadOlder() } })
            .coordinateSpace(name: "timeline")
            .modifier(HardScrollEdges())
            .defaultScrollAnchor(.bottom)
            .safeAreaInset(edge: .bottom, spacing: 0) { composer }
            .scrollDismissesKeyboard(.interactively)
            .accessibilityIdentifier("timeline")
            .onScrollGeometryChange(for: Bool.self) { geometry in
                geometry.contentSize.height - geometry.contentOffset.y - geometry.containerSize.height < 200
            } action: { _, now in
                nearBottom = now
            }
            // A new message shows when the person is near the bottom, and always after they sent one: pages added above (and the scroll
            // position they leave) must not hide their own message (the echo and the reply quote were out of sight).
            .onChange(of: room.rows.last?.key) { _, key in
                guard let key, nearBottom || followLast else { return }
                followLast = false
                Marks.mark("scrolled to the newest message (near the bottom: \(nearBottom))")
                proxy.scrollTo(key, anchor: .bottom)
            }
            }
        }
        .background(model.theme.surface)
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Menu {
                    Button { sheet = .info } label: { Label("Info", systemImage: "info.circle") }
                    Button { sheet = .search } label: { Label("Search", systemImage: "magnifyingglass") }
                    Button { sheet = .pins } label: { Label("Pinned", systemImage: "pin") }
                } label: { Image(systemName: "ellipsis.circle").accessibilityHidden(true) }
                    .accessibilityLabel("Room menu")
                    .accessibilityIdentifier("room-menu")
            }
        }
        .sheet(item: $sheet) { RoomSheetView(sheet: $0, roomId: roomId, title: title, timeline: room.timeline) }
        .task { await room.open(model.morpheus, roomId: roomId) }
        .sensoryFeedback(.success, trigger: sentCount)
    }

    @ViewBuilder
    private func rowView(_ row: TimelineRow) -> some View {
        switch row {
        case let .message(message):
            MessageView(message: message, actions: actions)
        case let .date(label, _):
            HStack(spacing: 10) {
                Rectangle().fill(model.theme.muted.opacity(0.3)).frame(height: 1)
                Text(label).font(.caption.weight(.semibold)).foregroundStyle(model.theme.muted).fixedSize()
                    .accessibilityIdentifier("date")
                Rectangle().fill(model.theme.muted.opacity(0.3)).frame(height: 1)
            }
            .padding(.vertical, 10)
        case .start:
            Text("This is the beginning of the room.").font(.footnote).foregroundStyle(model.theme.muted)
                .frame(maxWidth: .infinity).padding(.vertical, 8)
                .accessibilityIdentifier("room-start")
        case .new:
            Text("New").font(.caption.bold()).foregroundStyle(model.theme.danger)
                .accessibilityIdentifier("new-messages")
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

    /// The floating composer: glass over the timeline, the reply or edit chip above the field, and the field with the send button inside
    /// one rounded shape (the send button is a circle inset in it, so the radii are concentric: 18 + 4 = 22).
    private var composer: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let banner = modeBanner {
                HStack(spacing: 6) {
                    Image(systemName: modeSymbol).font(.footnote).foregroundStyle(model.theme.accent).accessibilityHidden(true)
                    Text(banner).font(.footnote).foregroundStyle(model.theme.text).lineLimit(1)
                        .accessibilityIdentifier("composer-mode")
                    Button { cancelMode() } label: {
                        Image(systemName: "xmark.circle.fill").foregroundStyle(model.theme.muted).accessibilityHidden(true)
                            .frame(minWidth: 44, minHeight: 44)
                            .contentShape(Rectangle())
                    }
                    .padding(.vertical, -12)
                    .accessibilityLabel("Cancel")
                    .accessibilityIdentifier("composer-cancel")
                }
                .padding(.leading, 12).padding(.trailing, 2)
                .glass(in: Capsule())
            }
            HStack(alignment: .bottom, spacing: 4) {
                TextField("Message", text: $draft, axis: .vertical)
                    .lineLimit(1...5)
                    .focused($composing)
                    .onChange(of: draft) { _, now in Marks.mark("the draft has \(now.count) characters") }
                    .padding(.leading, 14).padding(.vertical, 10)
                    .accessibilityIdentifier("composer")
                Button(action: send) {
                    Image(systemName: "arrow.up").font(.body.bold())
                        .frame(width: 36, height: 36)
                        .foregroundStyle(model.theme.onAccentSolid)
                        .background(model.theme.accentSolid.opacity(canSend ? 1 : 0.35), in: Circle())
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .padding(.vertical, -4)
                .disabled(!canSend)
                .accessibilityLabel("Send")
                .accessibilityIdentifier("send")
            }
            .padding(4)
            .glass(in: RoundedRectangle(cornerRadius: 22, style: .continuous), interactive: true)
        }
        .padding(.horizontal, 12)
        .padding(.bottom, 6)
        .frame(maxWidth: .infinity, alignment: .leading)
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

    /// The quick reactions of the long-press menu.
    private let quick = ["\u{1F44D}", "\u{2764}\u{FE0F}", "\u{1F602}", "\u{1F389}"]

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            // The picture stands beside a group's first message; the rows after it keep the column.
            Group {
                if message.showHeader {
                    Avatar(name: message.senderName, media: message.senderAvatar, size: 36)
                } else {
                    Color.clear
                }
            }
            .frame(width: 36, height: 36)
            VStack(alignment: .leading, spacing: 2) {
                header
                replyQuote
                content
                reactions
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.top, message.showHeader ? 10 : 0)
        .padding(.vertical, 2)
        .padding(.horizontal, 6)
        .background(message.mentionsMe ? model.theme.accent.opacity(0.14) : Color.clear, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        // Who has read up to here: a mark at the trailing end that takes no room, so a receipt arriving never moves a row.
        .overlay(alignment: .bottomTrailing) {
            if !message.readBy.isEmpty {
                HStack(spacing: -4) {
                    ForEach(Array(message.readBy.prefix(3)), id: \.self) { user in
                        Text(String((user.dropFirst().first ?? "?")).uppercased())
                            .font(.system(size: 8, weight: .bold))
                            .frame(width: 14, height: 14)
                            .foregroundStyle(model.theme.onAccentSolid)
                            .background(model.theme.accentSolid, in: Circle())
                            .overlay(Circle().strokeBorder(model.theme.surface, lineWidth: 1))
                    }
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("Read by \(message.readBy.count)")
                .accessibilityIdentifier("read-by")
            }
        }
        .contextMenu { menu }
    }

    @ViewBuilder
    private var header: some View {
        if message.showHeader {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(message.senderName).font(.subheadline.bold()).foregroundStyle(model.theme.accent)
                    .accessibilityIdentifier("sender")
                Text(message.time).font(.caption).foregroundStyle(model.theme.muted)
                    .accessibilityIdentifier("time")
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
            .accessibilityIdentifier("reply-quote")
        }
    }

    @ViewBuilder
    private var content: some View {
        if case let .image(image) = message.body {
            MediaImage(media: image.media, caption: image.caption, width: image.width, height: image.height)
        } else {
            let shown: String = message.edited ? message.plainText + " (edited)" : message.plainText
            let isNotice = if case .notice = message.body { true } else { false }
            let isEmote = if case .emote = message.body { true } else { false }
            let faint = isNotice || message.isEvent
            if !message.lines.isEmpty {
                RichText(lines: message.lines, suffix: message.edited ? " (edited)" : "", sending: message.sending, faint: faint, italic: isEmote)
            } else {
                Text(shown)
                    .foregroundStyle(faint ? model.theme.muted : model.theme.text)
                    .italic(isEmote)
                // The instant local echo is greyed until the server has it (#397).
                .opacity(message.sending ? 0.5 : 1)
                .accessibilityValue(message.sending ? "sending" : "sent")
                .accessibilityIdentifier("message")
            }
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
                Button(key) {
                    Marks.mark("the menu's \(key) was tapped")
                    actions.react(id, key)
                }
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

/// On the scroll view: asks for the page before the first message when the person is within 300 pt of the top of the timeline and has
/// scrolled, and again when a page has arrived and the top is still near. When the messages do not even fill the screen there is nothing to
/// scroll: once the room has settled (it is not asked at once, a send during the opening must not queue behind it) the page is asked for
/// by itself. The position comes from the scroll geometry callback (iOS 18, the app's minimum: a preference on the content, which iOS 17 would
/// need, reported nothing on the CI runner).
private struct LoadsWhenNearTheTop: ViewModifier {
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
            if let firstTop, abs(now.top - firstTop) > 40, !scrolled { scrolled = true }
            if firstTop == nil { firstTop = now.top }
        }
        if near != wasNear { Marks.mark("near the top of the timeline: \(near) (scrolled \(scrolled), fits \(fits))") }
        if near, !wasNear, wantsMore { load() }
    }

    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: ContentMetrics.self) { geometry in
                ContentMetrics(top: -(geometry.contentOffset.y + geometry.contentInsets.top), height: geometry.contentSize.height, viewport: geometry.containerSize.height)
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

/// iOS 26 fades what scrolls under a bar (the navigation bar above, the composer below) into a blur, which washes the text under it
/// out to near-white on the light theme (the contrast audit measured 1.0 to 4.0 there). A hard edge keeps the text drawn in its own colour.
private struct HardScrollEdges: ViewModifier {
    func body(content: Content) -> some View {
        // (The xtool build (Linux) has the iOS 18.5 SDK: no iOS 26 API there, XTOOL is set by Package.swift.)
        #if !XTOOL
        if #available(iOS 26, *) {
            content.scrollEdgeEffectStyle(.hard, for: .all)
        } else {
            content
        }
        #else
        content
        #endif
    }
}
