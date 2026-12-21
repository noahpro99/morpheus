import SwiftUI

/// Skeleton rows above the oldest message while an older page is awaited (#1015), as Android's `older-skeleton` (#501): the block keeps its
/// height while nothing is awaited, drawn invisible (#944), so its coming and going moves no message the person is reading.
struct OlderSkeleton: View {
    /// Three rows of 56 and 8 above and below.
    static let height: CGFloat = 3 * 56 + 16
    @Environment(AppModel.self) private var model
    let loading: Bool

    var body: some View {
        VStack(spacing: 0) {
            ForEach(0 ..< 3, id: \.self) { index in
                HStack(spacing: 10) {
                    Circle().fill(model.theme.surface).frame(width: 36, height: 36)
                    VStack(alignment: .leading, spacing: 6) {
                        RoundedRectangle(cornerRadius: 4, style: .continuous).fill(model.theme.surface).frame(width: 90, height: 12)
                        RoundedRectangle(cornerRadius: 4, style: .continuous).fill(model.theme.surface).frame(width: index == 1 ? 140 : 220, height: 12)
                    }
                    Spacer(minLength: 0)
                }
                .frame(height: 56)
            }
        }
        .padding(.vertical, 8)
        .opacity(loading ? 1 : 0)
        .accessibilityHidden(!loading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Loading earlier messages")
        .accessibilityIdentifier(loading ? "older-skeleton" : "older-room")
        .testProbe(loading ? "older-skeleton" : "older-room", "")
    }
}
