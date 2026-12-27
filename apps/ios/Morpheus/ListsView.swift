import SwiftUI

/// The two lists, side by side like Android's: Servers first, the DMs a swipe away to the right. Both stay composed and follow the finger from
/// anywhere on them; the core's rule (distance or speed) decides which one they go on to. There is no tab bar and no title bar. Lists rest at
/// the bottom, where the thumb is, with the search bar under them, and the bar never moves.
struct ListsView: View {
    @Environment(AppModel.self) private var model
    /// 0 is the DMs, 1 is Servers, and between is a slide (Android's `place`).
    /// 0 is the DMs, 1 is Servers, and between is a slide (Android's `place`).
    @State private var place: CGFloat = 1
    @State private var totals = SwipeTotals()
    @State private var dragStart: CGFloat?
    @State private var menuTarget: CallTarget?
    @State private var serverMenu: CallTarget?
    @State private var profileOf: ProfileTarget?
    @State private var accounts = false
    @State private var palette = false
    @State private var touches = 0
    @State private var peeking = false
    @State private var peek: PeekChat?
    @State private var peekOffset: CGFloat = 0
    @AppStorage("dm-swipes") private var dmSwipes = 0

    var body: some View {
        ZStack {
            VStack(spacing: 0) {
                pages
                bar
                VerifyBanner()
            }
            .background(model.theme.surface)
            if let peek {
                RoomView(roomId: peek.id, title: peek.name)
                    .background(model.theme.surface)
                    .allowsHitTesting(false)
                    .visualEffect { view, _ in view.offset(x: peekOffset) }
                    .zIndex(0.5)
            }
            if palette {
                Palette(close: { withAnimation(Motion.slide) { palette = false } }, choose: choose)
                    .swipePage(back: { withAnimation(Motion.slide) { palette = false } })
                    .zIndex(1)
            }
        }
        .background(model.theme.surface)
        .sheet(item: $menuTarget) { target in
            MenuSheet(title: target.name) { try await model.morpheus.roomMenuRows(roomId: target.id) }
        }
        .environment(\.showRoomMenu) { menuTarget = $0 }
        .environment(\.showProfile) { profileOf = $0 }
        .sheet(item: $profileOf) { person in
            ProfileCardSheet(target: person, roomId: nil, openRoom: { id, name in model.nav.push(.room(id: id, name: name)) })
        }
        .sheet(item: $serverMenu) { target in
            MenuSheet(title: target.name, refresh: String(model.scope("space:" + target.id)?.sections.reduce(0) { $0 + $1.rooms.count } ?? 0)) {
                #if DEBUG
                if MorpheusTestBridge.serverMenuDelayMs > 0 { try? await Task.sleep(nanoseconds: MorpheusTestBridge.serverMenuDelayMs * 1_000_000) } // (the e2e suite holds the rows back)
                if MorpheusTestBridge.serverMenuFails > 0 { MorpheusTestBridge.serverMenuFails -= 1; throw MenuLoadError.held }
                #endif
                return try await model.morpheus.serverMenuRows(spaceId: target.id)
            }
        }
        .sheet(isPresented: $accounts) { AccountSwitcherSheet() }
        .onChange(of: model.nav.stack.isEmpty && !palette) { _, enabled in
            // The pager went off in the middle of a drag (a page opened): the drag is over; the panes and a peek settle, never stay half way.
            guard !enabled, dragStart != nil else { return }
            dragStart = nil
            model.nav.swipeEnded()
            peek = nil
            withAnimation(Motion.settle) { place = place < 0.5 ? 0 : 1 }
        }
        .task(id: peekKey) { await idlePeek() }
        // The chats a swipe would reopen are opened off screen already, so a peek only moves a built chat (Android's `warm`).
        .task(id: model.lastChats + (currentServer?.key ?? "")) {
            for (list, fingerLeft) in [(SwipeList.servers, true), (SwipeList.dms, false)] {
                if case let .open(room) = listSwipe(kept: model.lastChats, list: list, fingerLeft: fingerLeft, server: list == .servers ? currentServer?.key : nil) {
                    model.warm(room: room)
                }
            }
        }
        .onAppear { if model.onboardingDue { model.nav.push(.onboarding) } }
    }

    private var pages: some View {
        GeometryReader { proxy in
            let width = proxy.size.width
            ZStack {
                dmList.frame(width: width).offset(x: (0 - place) * width)
                serversPage.frame(width: width).offset(x: (1 - place) * width)
            }
            .frame(width: width, height: proxy.size.height)
            .clipped()
            .contentShape(Rectangle())
            .testID("lists")
            .simultaneousGesture(drag(width: width), isEnabled: model.nav.stack.isEmpty && !palette)
            .simultaneousGesture(DragGesture(minimumDistance: 0).onChanged { _ in touches += 1 })
        }
    }

    /// The finger moves the panes from anywhere on them; on release the core's rule (the distance, or how fast the finger left) says whether
    /// they go on to the other list or spring back.
    private func drag(width: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 10, coordinateSpace: .global)
            .onChanged { value in
                if dragStart == nil {
                    guard !model.nav.isExempt(value.startLocation) else { return }
                    // Only a mostly sideways drag is ours; a vertical one scrolls the list.
                    guard abs(value.translation.width) > abs(value.translation.height) else { return }
                    dragStart = place
                    totals.start()
                    model.nav.swipeBegan()
                    // At the end of a list the swipe may mean the last chat opened there (Android's `list_swipe`): it peeks and follows the finger.
                    peek = lastChat(fingerLeft: value.translation.width < 0)
                    if let peek { peekOffset = peek.fromTrailing ? width : -width }
                }
                guard let start = dragStart else { return }
                let moved = totals.move(to: value.translation.width)
                if let peek {
                    // The chat comes in from the side the finger moves away from, and goes back the way it came if the finger does.
                    let toward = peek.fromTrailing ? -moved : moved
                    withAnimation(Motion.follow) { peekOffset = peek.fromTrailing ? max(0, width - max(0, toward)) : min(0, -width + max(0, toward)) }
                } else {
                    withAnimation(Motion.follow) { place = min(max(start - moved / width, 0), 1) }
                }
            }
            .onEnded { value in
                guard let start = dragStart else { return }
                dragStart = nil
                model.nav.swipeEnded()
                let goes = totals.commits(velocity: value.velocity.width, width: width)
                let velocity = abs(value.velocity.width)
                if let chat = peek {
                    finish(peeking: chat, goes: goes, width: width, velocity: velocity)
                    return
                }
                // A finger moving right takes the panes towards the DMs (place 0), left towards Servers (place 1).
                let towards: CGFloat = totals.total > 0 ? 0 : 1
                let goal = goes ? towards : start
                if goal == 0, start == 1 { dmSwipes += 1 }
                if goal != start { Haptics.commit() }
                withAnimation(Motion.settle) { place = goal }
            }
    }

    /// The chat last opened on this list, if a swipe the finger's way means it.
    private func lastChat(fingerLeft: Bool) -> PeekChat? {
        let list: SwipeList = place == 1 ? .servers : .dms
        guard (place == 1 && fingerLeft) || (place == 0 && !fingerLeft) else { return nil }
        guard case let .open(room) = listSwipe(kept: model.lastChats, list: list, fingerLeft: fingerLeft, server: place == 1 ? currentServer?.key : nil) else { return nil }
        let found = (model.sidebar?.scopes ?? []).flatMap { $0.sections.flatMap(\.rooms) }.first { $0.id == room }
        return PeekChat(id: room, name: found?.name ?? "", fromTrailing: fingerLeft)
    }

    private func finish(peeking chat: PeekChat, goes: Bool, width: CGFloat, velocity: CGFloat) {
        if goes {
            Haptics.commit()
            // The chat joins the stack at once, from where it is on screen: a swipe back right after goes to the lists.
            model.nav.pushInPlace(.room(id: chat.id, name: chat.name), from: peekOffset)
            peek = nil
        } else {
            let away: CGFloat = chat.fromTrailing ? width : -width
            withAnimation(Motion.settle) { peekOffset = away } completion: { peek = nil }
        }
    }

    /// Android's list bar (`ListSearchBar`): a pill that is not a text field. Tapping it opens the command palette over every room, DM, server
    /// and command, not a filter of this list. Its hint names where you are. At its end the bell (the inbox) and, on Servers, the server's
    /// own picture (its menu), on the DMs your picture (Settings; a long press switches account).
    private var bar: some View {
        HStack(spacing: 0) {
            Button { Haptics.tap(); withAnimation(Motion.slide) { palette = true } } label: {
                HStack(spacing: 12) {
                    Image(systemName: "magnifyingglass").foregroundStyle(model.theme.muted).accessibilityHidden(true)
                    Text(searchHint).foregroundStyle(model.theme.muted)
                        .id(searchHint)
                        .transition(.opacity)
                    Spacer(minLength: 0)
                }
                .padding(.leading, 16)
                .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(PressDim())
            .animation(.easeInOut(duration: 0.2), value: searchHint)
            .accessibilityLabel(searchHint)
            .testID("list-search")
            Bell()
            ZStack {
                serverButton.opacity(place).allowsHitTesting(place > 0.5)
                meButton.opacity(1 - place).allowsHitTesting(place <= 0.5)
            }
            .frame(width: 48, height: 48)
            .eases(currentServer?.key)
            .padding(.trailing, 4)
        }
        // Not interactive glass: its press bulge moved the bell and the buttons at the bar's end in one frame at each tap (#1029); a press dims the search label instead.
        .glass(in: Capsule())
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
    }

    @ViewBuilder
    private var serverButton: some View {
        if let server = currentServer {
            Button {
                Haptics.tap()
                if server.kind == .server { serverMenu = CallTarget(id: String(server.key.dropFirst("space:".count)), name: server.title) }
            } label: {
                Avatar(name: server.title, media: server.avatar, size: 40, corner: 20)
                    .frame(width: 48, height: 48).contentShape(Rectangle())
            }
            .accessibilityLabel(server.title)
            .testID("server-button")
        }
    }

    private var meButton: some View {
        MeButton(tap: { Haptics.tap(); model.nav.push(.settings) }, hold: { Haptics.longPress(); accounts = true })
    }

    private var searchHint: String {
        if place < 0.5 { return "Search DMs" }
        return currentServer.map { "Search \($0.title)" } ?? "Search"
    }

    /// The DM a swipe right on the DMs would open: the last one opened, or with no history the bottom one (the core's `list_swipe`, Android's highlight).
    private var dmHighlight: String? {
        if case let .open(room) = listSwipe(kept: model.lastChats, list: .dms, fingerLeft: false, server: nil) { return room }
        return nil
    }

    private var currentServer: ScopeItem? {
        model.railScopes.first { $0.key == model.scopeKey } ?? model.railScopes.first { $0.kind == .server } ?? model.railScopes.first
    }

    private var dmList: some View {
        BottomList {
            // The first room is the lowest.
            InviteRows(direct: true)
            ForEach(model.directMessages.reversed(), id: \.id) { room in
                RoomRow(room: room, highlighted: room.id == dmHighlight)
                    .transition(.opacity)
            }
        } empty: {
            "No direct messages yet"
        }
        .animation(Motion.rows, value: model.directMessages.map(\.id))
        .accessibilityHidden(place > 0.5)
    }

    /// The channels of the selected server, with the rail of servers at the trailing edge.
    private var serversPage: some View {
        HStack(spacing: 0) {
            ChannelsPane(scope: currentServer, highlighted: currentServer.flatMap { lastChatInServer(kept: model.lastChats, server: $0.key) })
            Rail(selected: currentServer?.key, select: { model.selectScope($0) }, menu: { serverMenu = CallTarget(id: String($0.key.dropFirst("space:".count)), name: $0.title) })
        }
        .accessibilityHidden(place < 0.5)
    }

    /// A palette result: a place opens, a command or setting does what it names.
    private func choose(_ hit: SwitcherHit) {
        palette = false
        if hit.kind == .action { command(hit.id); return }
        switch hit.kind {
        case .server:
            if let scope = model.railScopes.first(where: { $0.key == "space:\(hit.id)" }) { model.selectScope(scope.key); withAnimation(Motion.settle) { place = 1 } }
        case .channel, .dm: model.nav.push(.room(id: hit.id, name: hit.label))
        case .setting:
            model.nav.push(.settings)
            if !hit.page.isEmpty { model.nav.push(.settingsPage(hit.page)) }
        case .action: break
        }
    }

    private func command(_ id: String) {
        switch id {
        case "StartDm": model.nav.push(.new(.dm))
        case "Join": model.nav.push(.new(.join))
        case "CreateServer": model.nav.push(.new(.server))
        case "Inbox": model.nav.push(.inbox)
        default: model.nav.push(.settings)
        }
    }
}

/// The inbox button: a bell with the number of mentions and invitations waiting.
struct Bell: View {
    @Environment(AppModel.self) private var model

    private var news: UInt64 {
        (model.sidebar?.scopes.reduce(0) { $0 + $1.highlights } ?? 0) + UInt64(model.invites.count)
    }

    var body: some View {
        Button { Haptics.tap(); model.nav.push(.inbox) } label: {
            Image(systemName: "bell").font(.title3).foregroundStyle(model.theme.muted)
                .accessibilityHidden(true)
                .frame(width: 48, height: 48).contentShape(Rectangle())
                .overlay(alignment: .topTrailing) {
                    if news > 0 {
                        Text(news > 99 ? "99+" : "\(news)").font(.caption2.bold())
                            .padding(.horizontal, 5).frame(minWidth: 16, minHeight: 16)
                            .foregroundStyle(model.theme.onDanger).background(model.theme.danger, in: Capsule())
                            .offset(x: -2, y: 4)
                    }
                }
                .eases(news)
                .accessibilityHidden(true)
        }
        .accessibilityLabel(coreScreen("lists-bar").part("list-bar").row("bell").label)
        .accessibilityValue(news > 0 ? "\(news)" : "")
        .testID("bell")
    }
}

/// Your picture in the bar: a tap opens Settings, a long press the account switcher.
struct MeButton: View {
    @Environment(AppModel.self) private var model
    let tap: () -> Void
    let hold: () -> Void
    @State private var profile: OwnProfile?

    var body: some View {
        Avatar(name: profile?.name ?? "?", media: profile?.avatar, size: 40)
            .frame(width: 48, height: 48)
            .contentShape(Rectangle())
            .onTapGesture(perform: tap)
            .onLongPressGesture(minimumDuration: 0.45, perform: hold)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Account")
            .accessibilityAddTraits(.isButton)
            .testID("me-button")
            .task { profile = try? await model.morpheus.ownProfile() }
    }
}

/// A server's channels, under their category headings, resting at the bottom: the first channel is the lowest, a heading above its own.
struct ChannelsPane: View {
    @Environment(AppModel.self) private var model
    let scope: ScopeItem?
    /// The last channel opened in this server: it keeps its own, so each server shows its own.
    var highlighted: String?

    var body: some View {
        BottomList {
            InviteRows(direct: false)
            ForEach(Array((scope?.sections ?? []).enumerated().reversed()), id: \.offset) { _, section in
                if let title = section.title {
                    Text(title).font(.footnote.bold()).foregroundStyle(model.theme.muted)
                        .padding(.top, 12).padding(.bottom, 4)
                        .accessibilityAddTraits(.isHeader)
                }
                ForEach(section.rooms.reversed(), id: \.id) { room in
                    RoomRow(room: room, highlighted: room.id == highlighted)
                        .transition(.opacity)
                }
            }
        } empty: {
            "No channels"
        }
        .animation(Motion.rows, value: (scope?.sections ?? []).flatMap { [($0.title ?? "")] + $0.rooms.map(\.id) })
        .testID("channels")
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

    /// The list rests at its bottom, where the thumb is: Android's reversed layout, the scroll view flipped upside down and its content flipped back,
    /// so the natural start is the bottom (see `BottomFirstList`), with half a page of real room above the first item.
    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                Color.clear.containerRelativeFrame(.vertical) { length, _ in length / 2 }.accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 0) { content }
                    .padding(.horizontal, 12)
                    .padding(.bottom, 4)
            }
            .frame(maxWidth: .infinity)
            .scaleEffect(x: 1, y: -1)
        }
        .scaleEffect(x: 1, y: -1)
        .scrollIndicators(.hidden)
        .scrollBounceBehavior(.always)
        .background(model.theme.surface)
        .softTopEdge(flipped: true)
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

private struct ProfileKey: EnvironmentKey {
    static let defaultValue: (ProfileTarget) -> Void = { _ in }
}

private struct RoomMenuKey: EnvironmentKey {
    static let defaultValue: (CallTarget) -> Void = { _ in }
}

extension EnvironmentValues {
    var openRoute: (Route) -> Void {
        get { self[OpenRouteKey.self] }
        set { self[OpenRouteKey.self] = newValue }
    }
    var showProfile: (ProfileTarget) -> Void {
        get { self[ProfileKey.self] }
        set { self[ProfileKey.self] = newValue }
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
    @Environment(AppModel.self) private var model
    @Environment(\.startCall) private var startCall
    @Environment(\.showRoomMenu) private var showRoomMenu
    @Environment(\.showProfile) private var showProfile
    @Environment(\.openRoute) private var openRoute
    let room: RoomItem
    @State private var warmed = false

    /// The room this list marks (Android's #509, #688: one per list, independently): the last channel opened in the server on Servers, the DM a swipe
    /// right would reopen on the DMs, both from the core's `last_chats` record.
    var highlighted = false
    private var selected: Bool { highlighted }

    var body: some View {
        Button {
            // A tap that comes with the release of a swipe is not a tap.
            guard !model.nav.swiping else { return }
            Haptics.tap()
            // A voice channel joins its call (its chat is the button at its end); anything else opens the chat.
            if room.isVoice { startCall(CallTarget(id: room.id, name: room.name)) } else { openRoute(.room(id: room.id, name: room.name)) }
        } label: { RoomRowContent(room: room) }
            .buttonStyle(PressedRow { down in
                // Pressed: the room is opened off screen before the finger lifts, so a tap only slides it in (Android's `warm`, #901).
                if down, !warmed, !room.isVoice { warmed = true; model.warm(room: room.id) }
                if !down { warmed = false }
            })
            // The row's own id and selected mark sit on the row's button before the overlays: set after them they were pushed onto the picture's and the chat's buttons too (two room-bob).
            .accessibilityAddTraits(selected ? .isSelected : [])
            .testID("room-\(room.name)")
            .background {
                if selected {
                    // The room you are in: a rounded capsule of Liquid Glass tinted lightly with the accent, the text readable on top. Exactly as wide as the row (the list bar pill under it on the DMs, #982; between the screen edge and the rail on Servers).
                    Color.clear.glass(in: RoundedRectangle(cornerRadius: 24, style: .continuous), tint: model.theme.accent.opacity(0.2))
                        .transition(.opacity)
                        .padding(.vertical, 2)
                }
            }
            .animation(.easeOut(duration: 0.18), value: selected)
            // The picture of a DM is an element of its own (Android's `dm-avatar-<name>`; VoiceOver reaches it). It opens the person's profile card (#992).
            .overlay(alignment: .leading) {
                if room.isDm {
                    Button {
                        guard !model.nav.swiping else { return }
                        Haptics.tap()
                        if let user = room.dmUser { showProfile(ProfileTarget(userId: user, name: room.name, avatar: room.avatar)) } else { openRoute(.room(id: room.id, name: room.name)) }
                    } label: {
                        Color.clear.frame(width: 40, height: 40).contentShape(Circle()).accessibilityHidden(true)
                    }
                    .accessibilityLabel(room.name)
                    .testID("dm-avatar-\(room.name)")
                    .padding(.leading, 4)
                }
            }
            .overlay(alignment: .trailing) {
                if room.isVoice {
                    Button {
                        guard !model.nav.swiping else { return }
                        Haptics.tap()
                        openRoute(.room(id: room.id, name: room.name))
                    } label: {
                        Image(systemName: "bubble.left").frame(width: 44, height: 44).contentShape(Rectangle())
                            .accessibilityHidden(true)
                    }
                    .accessibilityLabel("Open chat")
                    .padding(.trailing, 4)
                }
            }
            .eases(room.isDm)
            .eases(room.isVoice)
            .simultaneousGesture(LongPressGesture(minimumDuration: 0.45).onEnded { _ in
                guard !model.nav.swiping else { return }
                Haptics.longPress()
                showRoomMenu(CallTarget(id: room.id, name: room.name))
            })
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
            // Android's only trailing lock: a room locked with its own password or fingerprint (#942), not encryption.
            if model.morpheus.lockState(roomId: room.id).hasLock {
                Image(systemName: "lock.fill").font(.caption).foregroundStyle(model.theme.muted)
                    .accessibilityLabel("Locked")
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
        // What the row shows (the marks, the badges, the colours of an unread row) eases when it changes (#1029).
        .eases([room.isDm, room.pinned, room.muted, unread, room.highlights > 0, room.unread > 0, model.morpheus.lockState(roomId: room.id).hasLock])
        .eases(room.unread)
        .eases(room.highlights)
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
            .testID("invite-\(invite.name)")
        }
        .eases(model.invites.map(\.id))
    }
}

extension ListsView {
    /// Changes whenever the peek must start its wait over: a touch, or leaving Servers or the lists.
    private var peekKey: String { "\(touches)-\(place == 1 || peeking)-\(model.nav.stack.isEmpty)-\(palette)" }

    /// Sitting still on the channel list peeks the DMs, like Android's (#898): after about 6 s with no touch the panes come part of the way towards
    /// the DMs and spring back, so the swipe is known without being told. It stops after a few swipes to the DMs. What takes the peek away (a touch,
    /// a page over the lists) leaves the panes at rest, never part-way.
    @MainActor
    func idlePeek() async {
        guard place == 1, model.nav.stack.isEmpty, !palette, dmSwipes < 3, !UIAccessibility.isReduceMotionEnabled,
              ProcessInfo.processInfo.environment["MORPHEUS_SKIP_ONBOARDING"] == nil else { return } // (not in the UI tests: a moving list is not tappable)
        do {
            try await Task.sleep(for: .seconds(6))
            peeking = true
            withAnimation(.easeOut(duration: 0.42)) { place = 0.78 }
            try await Task.sleep(for: .milliseconds(580))
        } catch {
            // cancelled: fall through to rest
        }
        if peeking {
            peeking = false
            if dragStart == nil { withAnimation(Motion.settle) { place = 1 } }
        }
    }
}

/// The chat a swipe at the end of a list peeks: which, and which side it comes from.
struct PeekChat: Equatable {
    let id: String
    let name: String
    let fromTrailing: Bool
}

/// Android's SecurityBanner (SignedIn.kt): under the list bar while this device is not verified or cannot read the key backup yet; a tap opens
/// Security & Privacy. (Android's other banner, "Background notifications are off", is for a phone with no push app: not on iOS, which has APNs.)
struct VerifyBanner: View {
    @Environment(AppModel.self) private var model
    private var shown: Bool { model.verifyBanner }

    var body: some View {
        VStack(spacing: 0) {  // (a container, so the task runs while nothing is shown)
            if shown {
                Button {
                    Haptics.tap()
                    model.nav.push(.settingsPage("Security"))
                } label: {
                    HStack(spacing: 16) {
                        Image(systemName: "shield").foregroundStyle(model.theme.accent).accessibilityHidden(true)
                        Text("Verify this device to read your encrypted messages").font(.subheadline).foregroundStyle(model.theme.text).multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
                        Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(model.theme.muted).accessibilityHidden(true)
                    }
                    .padding(.horizontal, 16).padding(.vertical, 8).frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                    .background(model.theme.raised)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .testID("verify-banner")
                .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.25), value: shown)
        .task {
            // Until the status is known nothing shows (Android's banner needs the security state too); it is asked again while the lists are open,
            // besides the core's own word that it changed.
            while !Task.isCancelled {
                await model.refreshSecurity()
                try? await Task.sleep(for: .seconds(3))
            }
        }
    }
}

/// A plain button that says when it is pressed. (A `DragGesture(minimumDistance: 0)` on a row, which did the same, took every vertical drag from the
/// scroll view under it: the Rooms list did not scroll at all, #1014.)
struct PressedRow: ButtonStyle {
    let pressed: (Bool) -> Void

    func makeBody(configuration: Configuration) -> some View {
        configuration.label.onChange(of: configuration.isPressed) { _, down in pressed(down) }
    }
}
