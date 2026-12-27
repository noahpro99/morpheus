import SwiftUI

/// The rail of servers (Android's), 80 pt wide: a 48 pt rounded-square icon per server, the selected one with an accent ring, the
/// unread and mention mark on the trailing corner. The first server is the lowest, near the thumb.
struct Rail: View {
    @Environment(AppModel.self) private var model
    let selected: String?
    let select: (String) -> Void
    let menu: (ScopeItem) -> Void
    @State private var rows: [RailRowItem] = []
    @State private var open: Set<String> = []

    static let width: CGFloat = 80
    static let icon: CGFloat = 48

    /// The rail's entries as Android's `railEntries` (RailFolders.kt) makes them: the core's scopes in order (the first is the lowest, so the
    /// Rooms, favourites and networks sit where the core puts them), a folder standing at its first server, a server no row names plain.
    private var entries: [Entry] {
        let scopes = model.railScopes
        var folderOf: [String: RailRowItem] = [:]
        for row in rows where row.folderId != nil { for space in row.spaces { folderOf["space:\(space)"] = row } }
        var out: [Entry] = []
        var done = Set<String>()
        for scope in scopes {
            guard scope.kind == .server, let folder = folderOf[scope.key], let id = folder.folderId else { out.append(.server(scope)); continue }
            if !done.insert(id).inserted { continue }
            out.append(.folder(id: id, name: folder.name, scopes: scopes.filter { folderOf[$0.key]?.folderId == id }))
        }
        return out
    }

    enum Entry: Identifiable {
        case server(ScopeItem)
        case folder(id: String, name: String, scopes: [ScopeItem])
        var id: String {
            switch self {
            case let .server(scope): scope.key
            case let .folder(id, _, _): "folder:\(id)"
            }
        }
    }

    var body: some View {
        ScrollView {
            VStack(spacing: 12) {
                // The first server is the lowest.
                ForEach(Array(entries.reversed())) { entry in
                    switch entry {
                    case let .server(scope):
                        icon(scope)
                    case let .folder(id, name, scopes):
                        // An open folder's servers sit above it, so the folder button stays where it was.
                        if open.contains(id) { ForEach(Array(scopes.reversed()), id: \.key) { icon($0) } }
                        FolderIcon(name: name, scopes: scopes, open: open.contains(id)) {
                            Haptics.selection()
                            withAnimation(.snappy) { if open.contains(id) { open.remove(id) } else { open.insert(id) } }
                        }
                    }
                }
            }
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity)
            .containerRelativeFrame(.vertical, alignment: .bottom) { length, _ in length }
        }
        .defaultScrollAnchor(.bottom)
        .scrollBounceBehavior(.basedOnSize)
        .scrollIndicators(.hidden)
        .frame(width: Rail.width)
        // The rail's corners where it meets the channel list, top and bottom, 16 pt (Android's `railShape`, #862, #884).
        .background(model.theme.background, in: UnevenRoundedRectangle(topLeadingRadius: 16, bottomLeadingRadius: 16, style: .continuous))
        .testID("rail")
        .task(id: model.railScopes.map(\.key)) { rows = (try? await model.morpheus.railRows()) ?? [] }
    }

    private func icon(_ scope: ScopeItem) -> some View {
        RailIcon(scope: scope, selected: scope.key == selected) {
            Haptics.selection()
            select(scope.key)
        }
        .simultaneousGesture(LongPressGesture(minimumDuration: 0.45).onEnded { _ in
            guard scope.kind == .server else { return }
            Haptics.longPress()
            menu(scope)
        })
    }
}

/// A folder of servers: a rounded square with its first servers' initials in a grid; tapping opens it.
private struct FolderIcon: View {
    @Environment(AppModel.self) private var model
    let name: String
    let scopes: [ScopeItem]
    let open: Bool
    let action: () -> Void

    /// A screen when any server has a share, else a speaker when any has a call (Android's `folderCallBadge`).
    private var folderBadge: RailCallBadge {
        scopes.contains { $0.callBadge == .screen } ? .screen : scopes.contains { $0.callBadge == .voice } ? .voice : .none
    }

    var body: some View {
        Button(action: action) {
            LazyVGrid(columns: [GridItem(.fixed(18), spacing: 3), GridItem(.fixed(18), spacing: 3)], spacing: 3) {
                ForEach(Array(scopes.prefix(4)), id: \.key) { scope in
                    Avatar(name: scope.title, media: scope.avatar, size: 18, corner: 5)
                }
            }
            .frame(width: Rail.icon, height: Rail.icon)
            .background(model.theme.raised, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(alignment: .topTrailing) {
                if !open, scopes.contains(where: \.hasUnread) {
                    Circle().fill(model.theme.accent).frame(width: 12, height: 12)
                        .overlay(Circle().strokeBorder(model.theme.background, lineWidth: 2)).offset(x: 6, y: -6)
                }
            }
            .frame(width: Rail.width, height: Rail.icon + 8)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(name.isEmpty ? "Folder" : name)
        .accessibilityValue(open ? "open" : "closed")
        .testID("folder-\(name)")
        .overlay { CallBadgeDot(badge: folderBadge, inCall: scopes.contains(where: \.inCall), name: "folder-\(name)").frame(width: Rail.icon, height: Rail.icon, alignment: .topTrailing).allowsHitTesting(false) }
    }
}

/// A server (or favourites, or a network) on the rail, as Android draws it (SignedIn.kt): a 48 pt rounded square, the selected one filled with the
/// accent on glass with its glyph in the filled variant and tinted for contrast, and a 4 pt mark at the rail's outer edge: 40 pt tall for the
/// selected, 8 pt for news, none otherwise, in the error colour for mentions. The mark grows on a spring.
private struct RailIcon: View {
    @Environment(AppModel.self) private var model
    let scope: ScopeItem
    let selected: Bool
    let action: () -> Void

    private var markHeight: CGFloat { let t = screenTokens(); return CGFloat(selected ? t.railMarkSelected : scope.hasUnread ? t.railMarkNews : 0) }
    private var markColour: Color { !selected && scope.highlights > 0 ? model.theme.danger : Color(rgb: 0xFFFFFF) }

    var body: some View {
        Button {
            guard !model.nav.swiping else { return }
            action()
        } label: {
            tile
                .frame(width: Rail.width, height: Rail.icon + 8)
                .overlay(alignment: .trailing) {
                    UnevenRoundedRectangle(topLeadingRadius: 4, bottomLeadingRadius: 4, style: .continuous)
                        .fill(markColour)
                        .frame(width: CGFloat(screenTokens().railMarkWidth), height: markHeight)
                        .animation(.spring(response: 0.35, dampingFraction: 0.75), value: markHeight)
                        .accessibilityHidden(true)
                }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(scope.title)
        .accessibilityValue(markLabel)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .testID("server-\(scope.title)")
        .overlay { CallBadgeDot(badge: scope.callBadge, inCall: scope.inCall, name: scope.title).frame(width: Rail.icon, height: Rail.icon, alignment: .topTrailing).allowsHitTesting(false) }
    }

    @ViewBuilder private var tile: some View {
        let shape = RoundedRectangle(cornerRadius: 16, style: .continuous)
        ZStack {
            if selected {
                Color.clear.glass(in: shape, tint: model.theme.accentSolid)
            } else {
                shape.fill(model.theme.raised)
            }
            switch scope.kind {
            case .server:
                Avatar(name: scope.title, media: scope.avatar, size: Rail.icon, corner: 16)
            case .favorites:
                glyph("star", filled: selected)
            case .network:
                glyph("link")
            default:
                glyph("number")
            }
        }
        .frame(width: Rail.icon, height: Rail.icon)
        .clipShape(shape)
        .overlay(alignment: .bottomTrailing) {
            if scope.kind == .dms, scope.unreadCount > 0 {
                Text(scope.unreadCount > 99 ? "99+" : "\(scope.unreadCount)").font(.caption2.bold())
                    .padding(.horizontal, 5).frame(minWidth: 16, minHeight: 16)
                    .foregroundStyle(model.theme.onDanger).background(model.theme.danger, in: Capsule())
            }
        }
    }

    /// Android's glyphs are plain shapes (a tag, a star, a link), the selected one filled or bolder: the same symbol in both states, heavier when selected.
    private func glyph(_ name: String, filled: Bool = false) -> some View {
        Image(systemName: filled ? name + ".fill" : name).font(.title3).fontWeight(selected ? .semibold : .regular)
            .foregroundStyle(selected ? model.theme.onAccentSolid : model.theme.text)
            .accessibilityHidden(true)
    }

    private var markLabel: String {
        if scope.highlights > 0 { return "\(scope.highlights) mentions" }
        return scope.hasUnread ? "Unread" : ""
    }
}

/// The call badge on a server's icon, as the desktop and Android draw it (#1067): a 22 pt ring in the rail's colour over the icon's top right
/// corner (5 pt out), a 16 pt disc in it, a 10 pt glyph: a speaker while someone is in a voice channel there, a screen when someone shares
/// theirs, green when you are in the call yourself and black otherwise. It fades in and out (#1029). Its identifier `rail-call-<server>` has
/// the state as its value: `voice` or `screen`, `-in-call` after it when green. The core decides all of it (`scope_call_for`).
private struct CallBadgeDot: View {
    @Environment(AppModel.self) private var model
    let badge: RailCallBadge
    let inCall: Bool
    let name: String

    var body: some View {
        ZStack {
            if badge != .none {
                let screen = badge == .screen
                let disc = inCall ? Color(rgb: 0x23A559) : Color.black
                ZStack {
                    Circle().fill(model.theme.background).frame(width: 22, height: 22)
                    Circle().fill(disc).frame(width: 16, height: 16)
                    Image(systemName: screen ? "rectangle.on.rectangle" : "speaker.wave.2.fill").font(.system(size: 8, weight: .bold))
                        .foregroundStyle(Color(rgb: onColour(rgb: inCall ? 0x23A559 : 0x000000)))
                }
                .offset(x: 5, y: -5)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(inCall ? "In this call" : "In a call")
                .accessibilityValue((screen ? "screen" : "voice") + (inCall ? "-in-call" : ""))
                .testID("rail-call-\(name)")
                .transition(.opacity)
            }
        }
        .animation(Motion.rows, value: badge != .none)
    }
}
