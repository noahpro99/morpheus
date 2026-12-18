import SwiftUI

/// The first-run setup as Android's `OnboardingScreen` (#934, #990): the core's steps (theme, layout, profile, notifications) over the lists, each
/// drawing the rows Settings has (the theme tiles; bubbles, zoom and the rail; the picture, name and status; the notification switches) in a
/// bottom-first page under the step's name, then the flow's name with one dot per step and "Set up later", then Back and Next (Done on the last)
/// in the thumb's reach. Back goes a step back and closes on the first; Set up later and Done mark the setup seen and land where it was opened from
/// (the lists, or Settings when reopened from Help's "Set up your app again").
struct OnboardingView: View {
    @Environment(AppModel.self) private var model
    @State private var index = 0
    private let steps = morpheusSteps()

    var body: some View {
        let step = steps[index]
        let heading = model.morpheus.onboardingTitle(step: step)
        VStack(spacing: 0) {
            Group {
                switch step {
                // (the theme group's own header is the step's name: no extra heading)
                case .theme: AppearancePage(part: .theme)
                case .layout: AppearancePage(part: .layout, heading: heading)
                case .profile:
                    NativeBottomList {
                        OnboardingHeading(text: heading)
                        ProfileEditor(onboarding: true)
                    }
                case .notifications: NotificationsPage(onboarding: true, heading: heading)
                }
            }
            .id(step)
            .transition(.opacity)
            progress
            buttons
        }
        .background(model.theme.surface)
    }

    /// The flow's name, how far along it is (the dot of the step on screen is larger and filled) and Set up later.
    private var progress: some View {
        HStack {
            VStack(alignment: .leading, spacing: 4) {
                Text("Set up Morpheus").font(.subheadline.weight(.medium)).foregroundStyle(model.theme.muted)
                    .accessibilityIdentifier("onboarding-title")
                HStack(spacing: 8) {
                    ForEach(0..<steps.count, id: \.self) { dot in
                        let here = dot == index
                        Circle().fill(here ? model.theme.accent : model.theme.muted.opacity(0.4))
                            .frame(width: here ? 12 : 8, height: here ? 12 : 8)
                            .accessibilityIdentifier("onboarding-dot-\(dot)")
                            .accessibilityAddTraits(here ? .isSelected : [])
                    }
                }
            }
            Spacer()
            Button("Set up later") { finish() }.frame(minHeight: 44)
                .accessibilityIdentifier("onboarding-skip")
        }
        .padding(.horizontal, 20).padding(.top, 8)
    }

    private var buttons: some View {
        HStack(spacing: 12) {
            if index > 0 {
                Button {
                    Haptics.tap()
                    back()
                } label: {
                    Text("Back").bold().frame(maxWidth: .infinity, minHeight: 44)
                        .foregroundStyle(model.theme.text)
                        .overlay(Capsule().stroke(model.theme.muted.opacity(0.5), lineWidth: 1))
                }
                .accessibilityIdentifier("onboarding-back")
            }
            Button {
                Haptics.tap()
                if index + 1 < steps.count { withAnimation { index += 1 } } else { finish() }
            } label: {
                Text(index + 1 < steps.count ? "Next" : "Done").bold().frame(maxWidth: .infinity, minHeight: 44)
                    .foregroundStyle(model.theme.onAccentSolid)
                    .background(model.theme.accentSolid, in: Capsule())
            }
            .accessibilityIdentifier("onboarding-next")
        }
        .padding(.horizontal, 20).padding(.vertical, 12)
    }

    private func back() {
        if index > 0 { withAnimation { index -= 1 } } else { model.nav.pop() }
    }

    private func key(_ step: OnboardingStep) -> String {
        switch step {
        case .theme: "theme"
        case .layout: "layout"
        case .profile: "profile"
        case .notifications: "notifications"
        }
    }

    private func finish() {
        try? model.morpheus.markOnboardingSeen()
        model.nav.pop()
    }
}

/// A step's name as the first row of its bottom-first page (Android's `SettingsTitle` at the top of the content), upright in the flipped list.
struct OnboardingHeading: View {
    @Environment(AppModel.self) private var model
    let text: String

    var body: some View {
        Text(text).font(.title2.bold()).foregroundStyle(model.theme.text)
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityAddTraits(.isHeader).accessibilityIdentifier("onboarding-step-name")
            .flipped.listRowBackground(Color.clear).listRowSeparator(.hidden)
    }
}

private func morpheusSteps() -> [OnboardingStep] { [.theme, .layout, .profile, .notifications] }
