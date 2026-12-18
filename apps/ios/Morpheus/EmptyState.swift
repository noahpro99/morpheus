import SwiftUI

/// Android's `EmptyState` (#907): a 96 pt circle with a 48 pt glyph, a title and one line, resting at the bottom of the page, centred.
struct EmptyState: View {
    @Environment(AppModel.self) private var model
    let symbol: String
    let title: String
    let message: String

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            Image(systemName: symbol).font(.largeTitle).foregroundStyle(model.theme.accent)
                .frame(width: 96, height: 96)
                .background(model.theme.raised, in: Circle())
                .accessibilityHidden(true)
            Text(title).font(.title2.bold()).foregroundStyle(model.theme.text)
                .multilineTextAlignment(.center).frame(maxWidth: 280)
                .padding(.top, 24)
            Text(message).font(.subheadline).foregroundStyle(model.theme.muted)
                .multilineTextAlignment(.center).frame(maxWidth: 280)
                .padding(.top, 8)
        }
        .padding(32)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("empty-state")
    }
}
