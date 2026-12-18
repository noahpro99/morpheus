import SwiftUI

/// Help & Feedback, as Android's `HelpPage` (HelpSettings.kt), top to bottom: Diagnostics (the text and Copy all), Get help, then Help & Feedback:
/// the version, an update when there is one, What's new, Set up your app again and Report a bug.
struct HelpPage: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openURL) private var openURL
    @State private var offer: UpdateOffer?
    @State private var diagnostics = ""
    @State private var copied = false
    @State private var notes: WhatsNew?

    private var osName: String { "iOS \(UIDevice.current.systemVersion)" }

    var body: some View {
        let info = helpInfo()
        NativeBottomList {
            NativeSection("Diagnostics") {
                Text(diagnostics).font(.caption.monospaced()).foregroundStyle(model.theme.muted).textSelection(.enabled)
                    .accessibilityIdentifier("help-diagnostics")
                Button {
                    UIPasteboard.general.string = diagnostics
                    copied = true
                } label: { Label(copied ? "Copied" : "Copy all", systemImage: "doc.on.doc") }
                    .accessibilityIdentifier("help-diag-copy")
            }
            NativeSection {
                if let url = URL(string: info.spaceLink) {
                    Button { openURL(url) } label: {
                        HStack {
                            Label("Get help", systemImage: "bubble.left.and.bubble.right").foregroundStyle(model.theme.text)
                            Spacer()
                            Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(model.theme.muted).accessibilityHidden(true)
                        }
                    }
                    .accessibilityIdentifier("help-get-help")
                }
            }
            NativeSection("Help & Feedback") {
                Label(info.versionLine, systemImage: "info.circle").accessibilityIdentifier("help-version")
                if let offer, let url = URL(string: offer.link) ?? URL(string: info.releasePage) {
                    Button { openURL(url) } label: {
                        detail(offer.headline, offer.detail, "arrow.triangle.2.circlepath")
                    }
                    .accessibilityIdentifier("update-notice")
                }
                Button {
                    Task {
                        if let found = try? await model.morpheus.patchNotes(running: nil) { notes = found }
                        else if let url = URL(string: info.releasePage) { openURL(url) }
                    }
                } label: { detail("What's new", "See what changed in this version", "star") }
                    .accessibilityIdentifier("help-whats-new")
                Button { model.nav.push(.onboarding) } label: {
                    detail("Set up your app again", "Theme, layout, profile and notifications, as when you first signed in", "paintpalette")
                }
                .accessibilityIdentifier("help-onboarding")
                Button {
                    Task {
                        let link = await model.morpheus.bugReportUrl(os: osName, device: UIDevice.current.model)
                        if let url = URL(string: link) { openURL(url) }
                    }
                } label: { detail("Report a bug", "Opens a report with the diagnostics below filled in", "ladybug") }
                    .accessibilityIdentifier("help-report-bug")
            }
        }
        .task {
            diagnostics = await model.morpheus.diagnosticsText(os: osName, device: UIDevice.current.model)
            offer = try? await model.morpheus.checkForUpdate()
        }
        .sheet(item: $notes) { WhatsNewSheet(notes: $0) }
    }

    private func detail(_ title: String, _ supporting: String, _ symbol: String) -> some View {
        HStack(spacing: 12) {
            Image(systemName: symbol).frame(width: 24).foregroundStyle(model.theme.accent).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).foregroundStyle(model.theme.text)
                Text(supporting).font(.footnote).foregroundStyle(model.theme.muted)
            }
            Spacer(minLength: 0)
        }
    }
}

extension WhatsNew: Identifiable {
    public var id: String { title }
}

/// What is new in this version (Android's `WhatsNewSheet`): the title, a close button and the release's points.
struct WhatsNewSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let notes: WhatsNew

    var body: some View {
        let points = notes.bullets.isEmpty
            ? notes.text.split(separator: "\n").map { $0.trimmingCharacters(in: CharacterSet(charactersIn: "-* ")) }.filter { !$0.isEmpty }
            : notes.bullets
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(notes.title).font(.title2.bold()).accessibilityIdentifier("whats-new-title")
                Spacer()
                Button { dismiss() } label: { Image(systemName: "xmark").frame(minWidth: 44, minHeight: 44) }
                    .accessibilityLabel("Close").accessibilityIdentifier("whats-new-dismiss")
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    ForEach(Array(points.enumerated()), id: \.offset) { _, point in
                        HStack(alignment: .top, spacing: 8) {
                            Text("\u{2022}").foregroundStyle(model.theme.accent)
                            Text(point)
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .padding(.horizontal, 16).padding(.top, 16)
        .presentationDetents([.medium, .large])
        .accessibilityIdentifier("whats-new-sheet")
    }
}
