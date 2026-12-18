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

    /// The rail's entries (servers, and folders of servers) in the account's order, then what is not a server (favourites, networks).
    private var entries: [Entry] {
        let scopes = model.railScopes
        var used = Set<String>()
        var out: [Entry] = []
        for row in rows {
            let found = row.spaces.compactMap { id in scopes.first { $0.key == "space:\(id)" } }
            found.forEach { used.insert($0.key) }
            if let folder = row.folderId {
                if !found.isEmpty { out.append(.folder(id: folder, name: row.name, scopes: found)) }
            } else if let scope = found.first {
                out.append(.server(scope))
            }
        }
        for scope in scopes where !used.contains(scope.key) { out.append(.server(scope)) }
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
        .accessibilityIdentifier("rail")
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
        .accessibilityIdentifier("folder-\(name)")
    }
}

private struct RailIcon: View {
    @Environment(AppModel.self) private var model
    let scope: ScopeItem
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Group {
                switch scope.kind {
                case .favorites:
                    Image(systemName: "star.fill").font(.title3)
                        .accessibilityHidden(true)
                        .frame(width: Rail.icon, height: Rail.icon)
                        .foregroundStyle(model.theme.onAccentSolid)
                        .background(model.theme.accentSolid, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                default:
                    Avatar(name: scope.title, media: scope.avatar, size: Rail.icon, corner: 14)
                }
            }
            .overlay {
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(model.theme.accent, lineWidth: selected ? 3 : 0)
                    .padding(-4)
            }
            .overlay(alignment: .topTrailing) { mark.offset(x: 8, y: -6) }
            .frame(width: Rail.width, height: Rail.icon + 8)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(scope.title)
        .accessibilityValue(markLabel)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityIdentifier("server-\(scope.title)")
    }

    @ViewBuilder private var mark: some View {
        if scope.highlights > 0 {
            Text(scope.highlights > 99 ? "99+" : "\(scope.highlights)")
                .font(.caption2.bold())
                .padding(.horizontal, 5).frame(minWidth: 18, minHeight: 18)
                .foregroundStyle(model.theme.onDanger)
                .background(model.theme.danger, in: Capsule())
                .overlay(Capsule().strokeBorder(model.theme.background, lineWidth: 2))
        } else if scope.hasUnread {
            Circle().fill(model.theme.accent).frame(width: 12, height: 12)
                .overlay(Circle().strokeBorder(model.theme.background, lineWidth: 2))
        }
    }

    private var markLabel: String {
        if scope.highlights > 0 { return "\(scope.highlights) mentions" }
        return scope.hasUnread ? "Unread" : ""
    }
}
