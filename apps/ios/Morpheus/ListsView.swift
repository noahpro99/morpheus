import SwiftUI

/// Where the stack can go.
enum Route: Hashable {
    case room(id: String, name: String)
    case thread(roomId: String, root: String, name: String)
}

/// The two lists, side by side like Android's: Servers first, the DMs a swipe away to the right. Both stay composed and move with
/// the finger; on release they spring to the page the drag was heading for. There is no tab bar and no title bar. Lists rest at the
/// bottom, where the thumb is, with the search bar and the account button under them, and it never moves.
struct ListsView: View {
    @Environment(AppModel.self) private var model
    /// 0 is the DMs, 1 is Servers, and between is a slide (Android's `place`).
    @State private var place: CGFloat = 1
    @State private var dragStart: CGFloat?
    @State private var query = ""
    @State private var path: [Route] = []
    @State private var selectedServer: String?
    @State private var showSettings = false
    @State private var calling: CallTarget?
    @State private var menuTarget: CallTarget?
    @State private var onboarding = false
    @State private var serverMenu: CallTarget?
    @State private var newKind: NewKind?

    var body: some View {
        NavigationStack(path: $path) {
            VStack(spacing: 0) {
                pages
                bar
            }
            .background(model.theme.surface)
            .toolbar(.hidden, for: .navigationBar)
            .navigationDestination(for: Route.self) { route in
                switch route {
                case let .room(id, name): RoomView(roomId: id, title: name)
                case let .thread(roomId, root, name): RoomView(roomId: roomId, title: "Thread", thread: root)
                }
            }
        }
        .background(model.theme.surface)
        .sheet(isPresented: $showSettings) { SettingsSheet() }
        .fullScreenCover(item: $calling) { CallView(roomId: $0.id, title: $0.name) }
        .sheet(item: $menuTarget) { target in
            MenuSheet(title: target.name) { try await model.morpheus.roomMenuRows(roomId: target.id) }
        }
        .environment(\.showRoomMenu) { menuTarget = $0 }
        .environment(\.openRoute) { path.append($0) }
        .sheet(isPresented: $onboarding) { OnboardingView() }
        .sheet(item: $serverMenu) { target in
            MenuSheet(title: target.name) { try await model.morpheus.serverMenuRows(spaceId: target.id) }
        }
        .sheet(item: $newKind) { kind in
            NewSheet(kind: kind) { id, name in path.append(.room(id: id, name: name)) }
        }
        .onAppear { onboarding = model.onboardingDue }
        .environment(\.startCall) { calling = $0 }
    }

    private var pages: some View {
        GeometryReader { proxy in
            let width = proxy.size.width
            ZStack {
                dmList.frame(width: width).offset(x: (0 - place) * width)
                serversPage.frame(width: width).offset(x: (1 - place) * width)
                if !query.isEmpty { SwitcherResults(query: query, choose: choose).frame(width: width).background(model.theme.surface) }
            }
            .frame(width: width, height: proxy.size.height)
            .clipped()
            .contentShape(Rectangle())
            .accessibilityIdentifier("lists")
            .simultaneousGesture(drag(width: width), isEnabled: path.isEmpty)
        }
    }

    /// The finger moves the panes; on release they go on to the page the drag was heading for, by its speed.
    private func drag(width: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 12)
            .onChanged { value in
                if dragStart == nil {
                    // Only a mostly sideways drag is ours; a vertical one scrolls the list.
                    guard abs(value.translation.width) > abs(value.translation.height) else { return }
                    dragStart = place
                }
                guard let start = dragStart else { return }
                place = min(max(start - value.translation.width / width, 0), 1)
            }
            .onEnded { value in
                guard let start = dragStart else { return }
                dragStart = nil
                let heading = start - value.predictedEndTranslation.width / width
                let goal: CGFloat = heading > 0.5 ? 1 : 0
                if goal != start { Haptics.tap() }
                withAnimation(.interpolatingSpring(stiffness: 220, damping: 26)) { place = goal }
            }
    }

    /// The bar under the lists (Android's shared list bar): search, and the account button at its end, on glass.
    private var bar: some View {
        HStack(spacing: 8) {
            // The server's menu, only on the servers page: its place is kept, so the field never moves.
            Button { if let server = currentServer, server.kind == .server { serverMenu = CallTarget(id: String(server.key.dropFirst("space:".count)), name: server.title) } } label: {
                Image(systemName: "server.rack").font(.body).frame(width: 44, height: 44).contentShape(Rectangle())
                    .accessibilityHidden(true)
            }
            .opacity(place)
            .allowsHitTesting(place > 0.9)
            .accessibilityHidden(place < 0.5)
            .accessibilityLabel("Server menu")
            .accessibilityIdentifier("server-menu")
            Image(systemName: "magnifyingglass").foregroundStyle(model.theme.muted)
                .padding(.leading, 14)
                .accessibilityHidden(true)
            TextField(searchHint, text: $query)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.search)
                .accessibilityIdentifier("search")
            Menu {
                Button { newKind = .dm } label: { Label("New message", systemImage: "square.and.pencil") }
                Button { newKind = .room } label: { Label("New room", systemImage: "number") }
                Button { newKind = .server } label: { Label("New server", systemImage: "server.rack") }
                Button { newKind = .join } label: { Label("Join a room", systemImage: "arrow.right.circle") }
            } label: {
                Image(systemName: "plus.circle.fill").font(.title2).frame(minWidth: 44, minHeight: 44).accessibilityHidden(true)
            }
            .accessibilityLabel("New")
            .accessibilityIdentifier("new-menu")
            Button { showSettings = true } label: {
                Image(systemName: "person.crop.circle.fill").font(.title2)
                    .frame(minWidth: 44, minHeight: 44)
                    .accessibilityHidden(true)
            }
            .accessibilityLabel("Account")
            .accessibilityIdentifier("account-menu")
        }
        .padding(.trailing, 4)
        .glass(in: Capsule(), interactive: true)
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
    }

    private var searchHint: String {
        if place < 0.5 { return "Search DMs" }
        return currentServer.map { "Search \($0.title)" } ?? "Search"
    }

    private var currentServer: ScopeItem? {
        model.railScopes.first { $0.key == selectedServer } ?? model.railScopes.first
    }

    private func matches(_ name: String) -> Bool {
        query.isEmpty || name.localizedCaseInsensitiveContains(query)
    }

    private var dmList: some View {
        BottomList {
            // The first room is the lowest.
            InviteRows(direct: true)
            ForEach(model.directMessages.filter { matches($0.name) }.reversed(), id: \.id) { room in
                RoomRow(room: room)
            }
        } empty: {
            "No direct messages yet"
        }
        .accessibilityHidden(place > 0.5)
    }

    /// The channels of the selected server, with the rail of servers at the trailing edge.
    private var serversPage: some View {
        HStack(spacing: 0) {
            ChannelsPane(scope: currentServer, matches: matches)
            Rail(selected: currentServer?.key, select: { selectedServer = $0 }, menu: { serverMenu = CallTarget(id: String($0.key.dropFirst("space:".count)), name: $0.title) })
        }
        .accessibilityHidden(place < 0.5)
    }
}

/// A server's channels, under their category headings, resting at the bottom: the first channel is the lowest, a heading above its own.
struct ChannelsPane: View {
    @Environment(AppModel.self) private var model
    let scope: ScopeItem?
    let matches: (String) -> Bool

    var body: some View {
        BottomList {
            InviteRows(direct: false)
            ForEach(Array((scope?.sections ?? []).enumerated().reversed()), id: \.offset) { _, section in
                if let title = section.title {
                    Text(title).font(.footnote.bold()).foregroundStyle(model.theme.muted)
                        .padding(.top, 12).padding(.bottom, 4)
                        .accessibilityAddTraits(.isHeader)
                }
                ForEach(section.rooms.filter { matches($0.name) }.reversed(), id: \.id) { room in
                    RoomRow(room: room)
                }
            }
        } empty: {
            "No channels"
        }
        .accessibilityIdentifier("channels")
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
                    .padding(.horizontal, 12)
            }
            .containerRelativeFrame(.vertical, alignment: .bottom) { length, _ in length }
        }
        .defaultScrollAnchor(.bottom)
        .scrollBounceBehavior(.basedOnSize)
        .scrollIndicators(.hidden)
        .background(model.theme.surface)
    }
}

/// Starts a call from a voice channel's row.
struct CallTarget: Identifiable {
    let id: String
    let name: String
}

private struct StartCallKey: EnvironmentKey {
    static let defaultValue: (CallTarget) -> Void = { _ in }
}

private struct OpenRouteKey: EnvironmentKey {
    static let defaultValue: (Route) -> Void = { _ in }
}

private struct RoomMenuKey: EnvironmentKey {
    static let defaultValue: (CallTarget) -> Void = { _ in }
}

extension EnvironmentValues {
    var openRoute: (Route) -> Void {
        get { self[OpenRouteKey.self] }
        set { self[OpenRouteKey.self] = newValue }
    }
    var showRoomMenu: (CallTarget) -> Void {
        get { self[RoomMenuKey.self] }
        set { self[RoomMenuKey.self] = newValue }
    }
    var startCall: (CallTarget) -> Void {
        get { self[StartCallKey.self] }
        set { self[StartCallKey.self] = newValue }
    }
}

struct RoomRow: View {
    @Environment(\.startCall) private var startCall
    @Environment(\.showRoomMenu) private var showRoomMenu
    let room: RoomItem

    var body: some View {
        Group {
            if room.isVoice {
                // A voice channel joins its call; its chat is in the menu.
                Button { Haptics.tap(); startCall(CallTarget(id: room.id, name: room.name)) } label: { RoomRowContent(room: room) }
                    .contextMenu {
                        NavigationLink(value: Route.room(id: room.id, name: room.name)) { Label("Open chat", systemImage: "bubble.left") }
                    }
            } else {
                NavigationLink(value: Route.room(id: room.id, name: room.name)) { RoomRowContent(room: room) }
            }
        }
        .buttonStyle(.plain)
        .simultaneousGesture(LongPressGesture(minimumDuration: 0.45).onEnded { _ in
            Haptics.tap()
            showRoomMenu(CallTarget(id: room.id, name: room.name))
        })
        .accessibilityIdentifier("room-\(room.name)")
    }
}

/// A 56 pt row: a 40 pt picture or the channel's glyph, pin and mute marks, the name (bold when unread), then the mention pill and the
/// unread badge at the end.
struct RoomRowContent: View {
    @Environment(AppModel.self) private var model
    let room: RoomItem

    private var unread: Bool { (room.unread > 0 || room.highlights > 0) && !room.muted }

    var body: some View {
        HStack(spacing: 12) {
            if room.isDm {
                Avatar(name: room.name, media: room.avatar, size: 40)
            } else {
                Image(systemName: room.isVoice ? "speaker.wave.2.fill" : "number")
                    .font(.title3)
                    .foregroundStyle(unread ? model.theme.text : model.theme.muted)
                    .frame(width: 40)
                    .accessibilityHidden(true)
            }
            if room.pinned {
                Image(systemName: "pin.fill").font(.caption).foregroundStyle(model.theme.muted)
                    .accessibilityLabel("Pinned")
            }
            if room.muted {
                Image(systemName: "bell.slash.fill").font(.caption).foregroundStyle(model.theme.muted)
                    .accessibilityLabel("Muted")
            }
            Text(room.name)
                .font(.body)
                .fontWeight(unread ? .bold : .regular)
                .foregroundStyle(unread ? model.theme.text : model.theme.muted)
                .lineLimit(1)
            Spacer(minLength: 8)
            if room.isEncrypted {
                Image(systemName: "lock.fill").font(.caption).foregroundStyle(model.theme.muted)
                    .accessibilityLabel("Encrypted")
            }
            if room.highlights > 0 {
                Text("@\(count(room.highlights))")
                    .font(.caption.bold())
                    .padding(.horizontal, 8).frame(minHeight: 20)
                    .foregroundStyle(model.theme.onDanger)
                    .background(model.theme.danger, in: Capsule())
                    .accessibilityLabel("\(room.highlights) mentions")
            }
            if room.unread > 0 {
                Text(count(room.unread))
                    .font(.caption.bold())
                    .padding(.horizontal, 8).frame(minWidth: 20, minHeight: 20)
                    .foregroundStyle(room.muted ? model.theme.text : model.theme.onAccentSolid)
                    .background(room.muted ? model.theme.raised : model.theme.accentSolid, in: Capsule())
                    .accessibilityLabel("\(room.unread) unread")
            }
        }
        .padding(.horizontal, 4)
        .frame(height: 56)
        .contentShape(Rectangle())
    }

    private func count(_ n: UInt64) -> String { n > 99 ? "99+" : "\(n)" }
}

/// Invitations, as rows at the bottom of the list they belong to (the lowest, nearest the thumb): who or what, and Accept and Decline.
struct InviteRows: View {
    @Environment(AppModel.self) private var model
    let direct: Bool

    var body: some View {
        ForEach(model.invites.filter { $0.isDm == direct }, id: \.id) { invite in
            HStack(spacing: 12) {
                Avatar(name: invite.name, media: invite.avatar, size: 40)
                VStack(alignment: .leading, spacing: 2) {
                    Text(invite.name).font(.body.bold()).foregroundStyle(model.theme.text).lineLimit(1)
                    Text(invite.line).font(.footnote).foregroundStyle(model.theme.muted).lineLimit(1)
                }
                Spacer(minLength: 4)
                Button { Haptics.tap(); Task { await model.decline(invite: invite) } } label: {
                    Image(systemName: "xmark").font(.body.bold()).frame(width: 44, height: 44).contentShape(Circle())
                }
                .glass(in: Circle(), interactive: true)
                .accessibilityLabel("Decline")
                Button { Haptics.tap(); Task { await model.accept(invite: invite) } } label: {
                    Image(systemName: "checkmark").font(.body.bold()).frame(width: 44, height: 44)
                        .foregroundStyle(model.theme.onAccentSolid)
                        .background(model.theme.accentSolid, in: Circle())
                }
                .accessibilityLabel("Accept")
            }
            .padding(.horizontal, 4)
            .frame(minHeight: 64)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("invite-\(invite.name)")
        }
    }
}

extension ListsView {
    /// A switcher result: a place opens, a command or setting does what it names.
    func choose(_ hit: SwitcherHit) {
        query = ""
        switch hit.kind {
        case .server: if let scope = model.railScopes.first(where: { $0.key == "space:\(hit.id)" }) { selectedServer = scope.key; withAnimation { place = 1 } }
        case .channel, .dm: path.append(.room(id: hit.id, name: hit.label))
        case .setting: showSettings = true
        case .action:
            switch hit.id {
            case "StartDm": newKind = .dm
            case "Join": newKind = .join
            case "CreateServer": newKind = .server
            default: showSettings = true
            }
        }
    }
}
