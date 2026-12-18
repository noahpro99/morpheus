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

    private var osName: String { UIDevice.current.systemVersion }

    var body: some View {
        let info = helpInfo()
        // The page is the core's definition (#963): its sections from the top, their titles, rows, ids, labels, supporting lines and icons.
        let def = coreScreen("settings:Help", flags: offer == nil ? [] : ["update"])
        NativeBottomList {
            ForEach(def.topDown, id: \.id) { section in
                switch section.id {
                case "diagnostics":
                    NativeSection(section.title) {
                        Text(diagnostics).font(.caption.monospaced()).foregroundStyle(model.theme.muted).textSelection(.enabled)
                            .accessibilityIdentifier("help-diagnostics")
                        let copy = section.row("help-diag-copy")
                        CoreRow(item: copy, label: copied ? "Copied" : nil) {
                            UIPasteboard.general.string = diagnostics
                            copied = true
                        }
                    }
                case "help-community":
                    NativeSection {
                        if let url = URL(string: info.spaceLink) {
                            CoreRow(item: section.row("help-get-help")) { openURL(url) }
                        }
                    }
                case "help":
                    NativeSection(section.title) {
                        ForEach(section.topDown, id: \.id) { item in
                            switch item.id {
                            case "help-version-row":
                                Label(info.versionLine, systemImage: CoreIcons.symbol(item.icon)).accessibilityIdentifier("help-version")
                            case "update-notice":
                                if let offer, let url = URL(string: offer.link) ?? URL(string: info.releasePage) {
                                    CoreRow(item: item, label: offer.headline, supporting: offer.detail) { openURL(url) }
                                }
                            case "help-whats-new":
                                CoreRow(item: item) {
                                    Task {
                                        if let found = try? await model.morpheus.patchNotes(running: nil) { notes = found } else if let url = URL(string: info.releasePage) { openURL(url) }
                                    }
                                }
                            case "help-onboarding":
                                CoreRow(item: item) { model.nav.push(.onboarding) }
                            case "help-report-bug":
                                CoreRow(item: item) {
                                    Task {
                                        let link = await model.morpheus.bugReportUrl(os: osName, device: UIDevice.current.model)
                                        if let url = URL(string: link) { openURL(url) }
                                    }
                                }
                            default: EmptyView()
                            }
                        }
                    }
                default: EmptyView()
                }
            }
        }
        .task {
            diagnostics = await model.morpheus.diagnosticsText(os: osName, device: UIDevice.current.model)
            offer = try? await model.morpheus.checkForUpdate()
        }
        .sheet(item: $notes) { WhatsNewSheet(notes: $0) }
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
