import SwiftUI

/// The first-run steps (the core's list: theme, layout, profile, notifications), a sheet over the lists. The button to go on is at the bottom.
struct OnboardingView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var index = 0
    @State private var name = ""
    private let steps = morpheusSteps()

    var body: some View {
        let step = steps[index]
        VStack(spacing: 0) {
            Text(model.morpheus.onboardingTitle(step: step)).font(.title2.bold())
                .frame(maxWidth: .infinity, alignment: .leading).padding([.horizontal, .top], 20).padding(.bottom, 8)
                .accessibilityAddTraits(.isHeader)
            Group {
                switch step {
                case .theme: AppearancePage()
                case .notifications: NotificationsPage()
                case .profile:
                    Form {
                        Section("Display name") {
                            TextField("Your name", text: $name).textInputAutocapitalization(.words)
                        }
                        .listRowBackground(model.theme.raised)
                    }
                case .layout:
                    ContentUnavailableView("Lists", systemImage: "rectangle.stack",
                                           description: Text("Servers first, the direct messages a swipe to the right."))
                }
            }
            .scrollContentBackground(.hidden)
            HStack {
                Button("Skip") { finish() }.frame(minHeight: 44)
                Spacer()
                Button {
                    Haptics.tap()
                    if step == .profile, !name.trimmingCharacters(in: .whitespaces).isEmpty {
                        Task { try? await model.morpheus.setOwnName(name: name) }
                    }
                    if index + 1 < steps.count { withAnimation { index += 1 } } else { finish() }
                } label: {
                    Text(index + 1 < steps.count ? "Next" : "Done").bold().padding(.horizontal, 24).frame(minHeight: 44)
                        .foregroundStyle(model.theme.onAccentSolid)
                        .background(model.theme.accentSolid, in: Capsule())
                }
                .accessibilityIdentifier("onboarding-next")
            }
            .padding(20)
        }
        .background(model.theme.surface)
        .presentationDetents([.large])
        .interactiveDismissDisabled()
        .accessibilityIdentifier("onboarding")
    }

    private func finish() {
        try? model.morpheus.markOnboardingSeen()
        dismiss()
    }
}

private func morpheusSteps() -> [OnboardingStep] { [.theme, .layout, .profile, .notifications] }
