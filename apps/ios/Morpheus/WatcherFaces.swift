import SwiftUI

/// Who is watching a shared screen (#1069): the read receipts' small overlapping faces (the same size and ring), a few and then "+N", on the share's
/// top-right corner, as Android's `WatcherFaces`. A face fades in when someone starts watching and fades out when they stop. A long press names
/// everyone ("Watched by ..."). Who watches, the faces and the "+N" come from the core's card.
struct WatcherFaces: View {
    @Environment(AppModel.self) private var model
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let card: CallCard
    @State private var named = false

    var body: some View {
        HStack(spacing: -4) {
            ForEach(card.watchers, id: \.userId) { watcher in
                Avatar(name: watcher.name, media: watcher.avatar, size: 16)
                    .overlay(Circle().strokeBorder(model.theme.surface, lineWidth: 1))
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(watcher.name)
                    .testID("watcher-face-\(card.name)-\(watcher.userId)")
                    .transition(.opacity)
            }
            if let more = card.watchersMore {
                Text(more).font(.caption2).foregroundStyle(model.theme.muted).padding(.leading, 6)
                    .testID("watchers-more-\(card.name)")
            }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: card.watchers.map(\.userId))
        .padding(.vertical, 2)
        .contentShape(Capsule())
        // A long press names everyone, the phone's hover.
        .onLongPressGesture(minimumDuration: 0.4) { Haptics.longPress(); named = true }
        .popover(isPresented: $named) {
            Text(card.watchedBy).font(.footnote).padding(12).presentationCompactAdaptation(.popover)
                .testID("watchers-names-\(card.name)")
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(card.watchedBy)
        .testID("watchers-\(card.name)")
    }
}
