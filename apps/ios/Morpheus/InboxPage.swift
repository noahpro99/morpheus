import SwiftUI

final class MentionBridge: MentionListener, @unchecked Sendable {
    let handler: @Sendable ([MentionItem]) -> Void
    init(_ handler: @escaping @Sendable ([MentionItem]) -> Void) { self.handler = handler }
    func onMentions(items: [MentionItem]) { handler(items) }
}

/// The inbox (Android's `InboxScreen`): the invitations waiting for an answer, the messages that mentioned you, the rooms with news. The page
/// rests at the bottom with no title bar; a mention opens its room.
struct InboxPage: View {
    @Environment(AppModel.self) private var model
    @State private var mentions: [MentionItem] = []
    @State private var watch: TaskHandle?

    private var rooms: [RoomItem] {
        (model.sidebar?.scopes ?? []).flatMap { $0.sections.flatMap(\.rooms) }.filter { ($0.unread > 0 || $0.highlights > 0) && !$0.muted }
    }

    var body: some View {
        let nothing = rooms.isEmpty && model.invites.isEmpty && mentions.isEmpty
        BottomList {
            if nothing {
                Text("You are all caught up").foregroundStyle(model.theme.muted).padding(16)
                    .accessibilityIdentifier("inbox-empty")
            }
            ForEach(Array(rooms.reversed()), id: \.id) { RoomRow(room: $0) }
            ForEach(Array(mentions.reversed()), id: \.eventId) { mention in
                Button { model.nav.push(.room(id: mention.roomId, name: mention.roomName)) } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("\(mention.sender) in \(mention.roomName)").font(.subheadline.bold()).foregroundStyle(model.theme.text)
                        Text(mention.body).font(.footnote).foregroundStyle(model.theme.muted).lineLimit(2)
                    }
                    .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            InviteRows(direct: true)
            InviteRows(direct: false)
        } empty: { "" }
        .accessibilityIdentifier("inbox")
        .task {
            let bridge = MentionBridge { items in Task { @MainActor in mentions = items } }
            watch = try? model.morpheus.watchMentions(listener: bridge)
        }
    }
}
