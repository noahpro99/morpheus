import SwiftUI

final class MentionBridge: MentionListener, @unchecked Sendable {
    let handler: @Sendable ([MentionItem]) -> Void
    init(_ handler: @escaping @Sendable ([MentionItem]) -> Void) { self.handler = handler }
    func onMentions(items: [MentionItem]) { handler(items) }
}

/// The inbox (Android's `InboxScreen`): the invitations waiting for an answer, the messages that mentioned you, the rooms with news, each group
/// bottom-first with the invitations lowest, and Mark read at the foot. Nothing waiting is the complete empty state of #907; while the lists are
/// still coming it is rows' worth of grey in the rows' places.
struct InboxPage: View {
    @Environment(AppModel.self) private var model
    @State private var mentions: [MentionItem] = []
    @State private var watch: TaskHandle?

    private var rooms: [RoomItem] {
        var seen = Set<String>()
        return (model.sidebar?.scopes ?? []).flatMap { $0.sections.flatMap(\.rooms) }
            .filter { seen.insert($0.id).inserted && !$0.muted && ($0.unread > 0 || $0.highlights > 0) }
            .sorted { $0.highlights > $1.highlights }
    }

    var body: some View {
        let nothing = rooms.isEmpty && model.invites.isEmpty && mentions.isEmpty
        VStack(spacing: 0) {
            if nothing && model.sidebar?.loaded != true {
                BottomList {
                    ForEach(0..<5, id: \.self) { _ in
                        RoundedRectangle(cornerRadius: 8).fill(model.theme.muted.opacity(0.15)).frame(height: 40).padding(.vertical, 8)
                    }
                } empty: { "" }
            } else if nothing {
                EmptyState(symbol: "tray", title: "All caught up", message: "Mentions and unread rooms show here.")
            } else {
                BottomList {
                    // Top to bottom: the rooms with news, then mentions, then the invitations lowest (Android's list is bottom-first).
                    if !rooms.isEmpty { group("Unread") { ForEach(Array(rooms.reversed()), id: \.id) { room in InboxRoomRow(room: room) } } }
                    if !mentions.isEmpty {
                        group("Mentions") { ForEach(Array(mentions.reversed()), id: \.eventId) { mention in mentionRow(mention) } }
                    }
                    if !model.invites.isEmpty { group("Invitations") { InviteRows(direct: true); InviteRows(direct: false) } }
                } empty: { "" }
                if !rooms.isEmpty {
                    Button { Haptics.tap(); Task { try? await model.morpheus.markRoomsRead(roomIds: rooms.map(\.id)) } } label: {
                        Text("Mark read").font(.subheadline.bold()).padding(.horizontal, 20).frame(minHeight: 44)
                            .overlay(Capsule().strokeBorder(model.theme.muted.opacity(0.5), lineWidth: 1))
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 16).padding(.vertical, 8)
                    .accessibilityIdentifier("mark-read")
                }
            }
        }
        .accessibilityIdentifier("inbox")
        .task {
            let bridge = MentionBridge { items in Task { @MainActor in mentions = items } }
            watch = try? model.morpheus.watchMentions(listener: bridge)
        }
    }

    @ViewBuilder
    private func group<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        Text(title).font(.footnote.bold()).foregroundStyle(model.theme.muted).padding(.top, 12).padding(.bottom, 4)
            .accessibilityAddTraits(.isHeader)
        content()
    }

    private func mentionRow(_ mention: MentionItem) -> some View {
        Button { Haptics.tap(); model.nav.push(.room(id: mention.roomId, name: mention.roomName)) } label: {
            HStack(spacing: 12) {
                Avatar(name: mention.sender, media: nil, size: 40)
                VStack(alignment: .leading, spacing: 2) {
                    if mention.roomName != mention.sender { Text(mention.roomName).font(.caption).foregroundStyle(model.theme.muted) }
                    Text(mention.sender).font(.body.bold()).foregroundStyle(model.theme.text)
                    Text(mention.body).font(.footnote).foregroundStyle(model.theme.muted).lineLimit(3)
                }
                Spacer(minLength: 0)
            }
            .frame(minHeight: 56, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// A room with news: its picture (a channel's glyph), its name and how many mentions or unread messages.
private struct InboxRoomRow: View {
    @Environment(AppModel.self) private var model
    let room: RoomItem

    var body: some View {
        Button { Haptics.tap(); model.nav.push(.room(id: room.id, name: room.name)) } label: {
            HStack(spacing: 12) {
                if room.isDm { Avatar(name: room.name, media: room.avatar, size: 40) } else {
                    Image(systemName: "number").font(.title3).foregroundStyle(model.theme.muted).frame(width: 40).accessibilityHidden(true)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(room.name).font(.body.bold()).foregroundStyle(model.theme.text).lineLimit(1)
                    Text(room.highlights > 0 ? (room.highlights == 1 ? "1 mention" : "\(room.highlights) mentions") : "\(room.unread) unread")
                        .font(.footnote).foregroundStyle(model.theme.muted)
                }
                Spacer(minLength: 0)
            }
            .frame(height: 56)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("inbox-room-\(room.name)")
    }
}
