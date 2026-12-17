import SwiftUI

/// The rail of servers (Android's), 80 pt wide: a 48 pt rounded-square icon per server, the selected one with an accent ring, the
/// unread and mention mark on the trailing corner. The first server is the lowest, near the thumb.
struct Rail: View {
    @Environment(AppModel.self) private var model
    let selected: String?
    let select: (String) -> Void

    static let width: CGFloat = 80
    static let icon: CGFloat = 48

    var body: some View {
        ScrollView {
            VStack(spacing: 12) {
                ForEach(Array(model.railScopes.reversed()), id: \.key) { scope in
                    RailIcon(scope: scope, selected: scope.key == selected) {
                        Haptics.selection()
                        select(scope.key)
                    }
                }
            }
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity)
            .containerRelativeFrame(.vertical, alignment: .bottom) { length, _ in length }
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollIndicators(.hidden)
        .frame(width: Rail.width)
        .background(model.theme.background)
        .accessibilityIdentifier("rail")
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
