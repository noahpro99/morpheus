import SwiftUI

/// Where the stack can go.
enum Route: Hashable {
    case room(id: String, name: String)
}

private enum ListPage {
    case dms, servers
}

/// The two lists, side by side like Android's: a swipe moves between them, there is no tab bar and no title bar. Lists rest at
/// the bottom, where the thumb is, and the search bar with the account button sits under them. The servers page has the rail of
/// servers on its trailing edge and the channels of the selected one beside it.
struct ListsView: View {
    @Environment(AppModel.self) private var model
    @State private var page = ListPage.dms
    @State private var query = ""
    @State private var path: [Route] = []
    @State private var selectedServer: String?

    var body: some View {
        NavigationStack(path: $path) {
            VStack(spacing: 0) {
                // One page at a time, a horizontal swipe moves between them (a paging TabView hung the app on the CI simulator
                // while the sidebar updated under it).
                Group {
                    if page == .dms {
                        dmList.transition(.move(edge: .leading))
                    } else {
                        serversPage.transition(.move(edge: .trailing))
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .clipped()
                .contentShape(Rectangle())
                .accessibilityIdentifier("lists")
                .modifier(ListsSwipeGesture(active: path.isEmpty) { across in
                    withAnimation(.snappy) { page = across < 0 ? .servers : .dms }
                })
                bar
            }
            .background(model.theme.surface)
            .toolbar(.hidden, for: .navigationBar)
            .navigationDestination(for: Route.self) { route in
                switch route {
                case let .room(id, name): RoomView(roomId: id, title: name)
                }
            }
        }
        .background(model.theme.surface)
        .onChange(of: page) { _, _ in Haptics.tap() }
    }

    /// The bar under the lists (Android's shared list bar): search, and the account button at its end.
    private var bar: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(model.theme.muted)
                .accessibilityHidden(true)
            TextField(searchHint, text: $query)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .accessibilityIdentifier("search")
            Menu {
                Button(role: .destructive) { Task { await model.signOut() } } label: {
                    Label("Sign out", systemImage: "rectangle.portrait.and.arrow.right")
                }
            } label: {
                Image(systemName: "person.crop.circle").font(.title2)
                    .frame(minWidth: 44, minHeight: 44)
                    .accessibilityHidden(true)
            }
            .accessibilityLabel("Account")
            .accessibilityIdentifier("account-menu")
        }
        .padding(.leading, 14)
        .padding(.trailing, 4)
        .background(model.theme.raised, in: Capsule())
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(model.theme.surface)
    }

    private var searchHint: String {
        if page == .dms { return "Search DMs" }
        return currentServer.map { "Search \($0.title)" } ?? "Search"
    }

    private var currentServer: ScopeItem? {
        model.servers.first { $0.key == selectedServer } ?? model.servers.first
    }

    private func matches(_ name: String) -> Bool {
        query.isEmpty || name.localizedCaseInsensitiveContains(query)
    }

    private var dmList: some View {
        BottomList {
            ForEach(model.directMessages.filter { matches($0.name) }, id: \.id) { room in
                RoomRow(room: room)
            }
        } empty: {
            "No direct messages yet"
        }
    }

    /// The channels of the selected server, with the rail of servers at the trailing edge.
    private var serversPage: some View {
        HStack(spacing: 0) {
            ChannelsPane(scope: currentServer, matches: matches)
            ServerRail(selected: currentServer?.key) { selectedServer = $0 }
        }
    }
}

/// A server's channels, under their category headings, resting at the bottom.
struct ChannelsPane: View {
    @Environment(AppModel.self) private var model
    let scope: ScopeItem?
    let matches: (String) -> Bool

    var body: some View {
        BottomList {
            ForEach(Array((scope?.sections ?? []).enumerated()), id: \.offset) { _, section in
                if let title = section.title {
                    Text(title).font(.footnote.bold()).foregroundStyle(model.theme.muted).padding(.top, 12)
                }
                ForEach(section.rooms.filter { matches($0.name) }, id: \.id) { room in
                    RoomRow(room: room)
                }
            }
        } empty: {
            "No channels"
        }
        .accessibilityIdentifier("channels")
    }
}

/// The rail: one button per server, the selected one in the accent colour, an unread dot on the ones with news. It rests at the
/// bottom like the lists.
struct ServerRail: View {
    @Environment(AppModel.self) private var model
    let selected: String?
    let select: (String) -> Void

    var body: some View {
        ScrollView {
            VStack(spacing: 8) {
                Spacer(minLength: 0)
                ForEach(model.servers, id: \.key) { server in
                    Button { select(server.key) } label: {
                        Text(String(server.title.prefix(1)).uppercased())
                            .font(.headline)
                            .frame(width: 48, height: 48)
                            .foregroundStyle(server.key == selected ? model.theme.onAccent : model.theme.text)
                            .background(server.key == selected ? model.theme.accent : model.theme.raised,
                                        in: RoundedRectangle(cornerRadius: server.key == selected ? 16 : 24))
                            .overlay(alignment: .topTrailing) {
                                if server.hasUnread {
                                    Circle().fill(model.theme.accent).frame(width: 10, height: 10)
                                        .accessibilityLabel("Unread")
                                }
                            }
                    }
                    .accessibilityLabel(server.title)
                    .accessibilityIdentifier("server-\(server.title)")
                }
            }
            .padding(.horizontal, 8)
            .containerRelativeFrame(.vertical, alignment: .bottom) { length, _ in length }
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(width: 64)
        .background(model.theme.background)
        .accessibilityIdentifier("rail")
    }
}

/// A list anchored at the bottom.
struct BottomList<Content: View>: View {
    @Environment(AppModel.self) private var model
    @ViewBuilder let content: Content
    let empty: () -> String

    init(@ViewBuilder _ content: () -> Content, empty: @escaping () -> String) {
        self.content = content()
        self.empty = empty
    }

    var body: some View {
        // Rows rest at the bottom, where the thumb is: the content is at least as tall as the screen and starts with a spacer.
        ScrollView {
            VStack(spacing: 0) {
                Spacer(minLength: 0)
                LazyVStack(alignment: .leading, spacing: 0) { content }
                    .padding(.horizontal)
            }
            .containerRelativeFrame(.vertical, alignment: .bottom) { length, _ in length }
        }
        .scrollBounceBehavior(.basedOnSize)
        .background(model.theme.surface)
    }
}

struct RoomRow: View {
    let room: RoomItem

    var body: some View {
        NavigationLink(value: Route.room(id: room.id, name: room.name)) { RoomRowContent(room: room) }
            .accessibilityIdentifier("room-\(room.name)")
    }
}

struct RoomRowContent: View {
    @Environment(AppModel.self) private var model
    let room: RoomItem

    var body: some View {
            HStack {
                if room.isDm {
                    Avatar(name: room.name, media: room.avatar)
                } else {
                    Image(systemName: room.isVoice ? "speaker.wave.2.fill" : "number")
                        .foregroundStyle(model.theme.muted)
                        .accessibilityHidden(true)
                }
                Text(room.name)
                    .fontWeight(room.unread > 0 ? .semibold : .regular)
                    .foregroundStyle(room.muted ? model.theme.muted : model.theme.text)
                Spacer()
                if room.unread > 0 {
                    Text("\(room.unread)")
                        .font(.caption.bold())
                        .padding(.horizontal, 8).padding(.vertical, 2)
                        .foregroundStyle(model.theme.onDanger)
                        .background(model.theme.danger, in: Capsule())
                        .accessibilityLabel("\(room.unread) unread")
                }
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
    }
}

private struct ListsSwipeGesture: ViewModifier {
    let active: Bool
    let action: (CGFloat) -> Void

    func body(content: Content) -> some View {
        if active {
            content
                .simultaneousGesture(DragGesture(minimumDistance: 40).onEnded { drag in
                    let across = drag.translation.width
                    guard abs(across) > abs(drag.translation.height) * 2 else { return }
                    action(across)
                })
        } else {
            content
        }
    }
}
