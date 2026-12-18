import PhotosUI
import SwiftUI

/// Voice & Video: the microphone and speaker volume for calls, and the noise suppression.
struct VoicePage: View {
    @Environment(AppModel.self) private var model
    @State private var input: Float = 1
    @State private var output: Float = 1
    @State private var noise: [NoiseChoice] = []

    var body: some View {
        List {
            Section("Volume") {
                slider("Microphone", "mic", $input) { model.morpheus.setCallInputVolume(volume: $0) }
                slider("Speaker", "speaker.wave.2", $output) { model.morpheus.setCallOutputVolume(volume: $0) }
            }
            .listRowBackground(model.theme.raised)
            Section("Noise suppression") {
                ForEach(noise, id: \.key) { choice in
                    Button {
                        Haptics.selection()
                        model.morpheus.setNoiseChoice(key: choice.key)
                        noise = model.morpheus.noiseChoices()
                    } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(choice.label).foregroundStyle(model.theme.text)
                                Text(choice.about).font(.footnote).foregroundStyle(model.theme.muted)
                            }
                            Spacer()
                            if choice.selected { Image(systemName: "checkmark").foregroundStyle(model.theme.accent).accessibilityLabel("Selected") }
                        }
                    }
                }
            }
            .listRowBackground(model.theme.raised)
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .defaultScrollAnchor(.bottom)
        .onAppear {
            let volumes = model.morpheus.callVolumes()
            input = volumes.input
            output = volumes.output
            noise = model.morpheus.noiseChoices()
        }
    }

    private func slider(_ title: String, _ symbol: String, _ value: Binding<Float>, set: @escaping (Float) -> Void) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Label(title, systemImage: symbol)
            Slider(value: value, in: 0...2) { editing in if !editing { set(value.wrappedValue) } }
                .accessibilityLabel(title)
        }
        .padding(.vertical, 4)
    }
}

/// Security: whether this device is verified and whether the key backup is set up, the recovery key.
struct SecurityPage: View {
    @Environment(AppModel.self) private var model
    @State private var status: SecurityStatus?
    @State private var entering = false
    @State private var key = ""
    @State private var newKey: String?
    @State private var verifying = false
    @State private var failure: String?

    var body: some View {
        List {
            if let status {
                Section {
                    row("This device", status.deviceVerified ? "Verified" : "Not verified", status.deviceVerified ? "checkmark.shield" : "exclamationmark.shield")
                    row("Key backup", recoveryText(status.recovery), "key")
                    if let id = status.deviceId { row("Device ID", id, "iphone") }
                    if !status.deviceVerified {
                        Text(securityCopy().unverifiedExplanation).font(.footnote).foregroundStyle(model.theme.muted)
                    }
                    if !status.deviceVerified, status.otherDevices > 0 {
                        Button { verifying = true } label: { Label("Verify with another device", systemImage: "checkmark.shield") }
                            .accessibilityIdentifier("verify-device")
                    }
                }
                .listRowBackground(model.theme.raised)
                Section {
                    switch status.recovery {
                    case .needsKey:
                        Button { entering = true } label: { Label("Enter recovery key", systemImage: "key.horizontal") }
                    case .disabled:
                        Button { Task { newKey = try? await model.morpheus.enableRecovery() } } label: { Label("Set up recovery", systemImage: "key.fill") }
                    default: EmptyView()
                    }
                    if let failure { Text(failure).font(.footnote).foregroundStyle(model.theme.danger) }
                }
                .listRowBackground(model.theme.raised)
            } else {
                ProgressView().frame(maxWidth: .infinity).listRowBackground(Color.clear)
            }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .defaultScrollAnchor(.bottom)
        .task { status = try? await model.morpheus.securityStatus() }
        .sheet(isPresented: $verifying, onDismiss: { Task { status = try? await model.morpheus.securityStatus() } }, content: { VerifySheet() })
        .alert("Recovery key", isPresented: $entering) {
            TextField("Key or passphrase", text: $key).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button("Cancel", role: .cancel) {}
            Button("Unlock") {
                Task {
                    do { try await model.morpheus.recover(recoveryKey: key); failure = nil } catch { failure = "\(error)" }
                    key = ""
                    status = try? await model.morpheus.securityStatus()
                }
            }
        }
        .alert("Your recovery key", isPresented: Binding(get: { newKey != nil }, set: { if !$0 { newKey = nil } })) {
            Button("Copy") { UIPasteboard.general.string = newKey }
            Button("Done", role: .cancel) {}
        } message: { Text("Keep it somewhere safe. It is shown once.\n\n\(newKey ?? "")") }
    }

    private func recoveryText(_ kind: RecoveryKind) -> String {
        switch kind {
        case .enabled: "On"
        case .needsKey: "Needs your key"
        case .disabled: "Off"
        default: "Unknown"
        }
    }

    private func row(_ title: String, _ value: String, _ symbol: String) -> some View {
        LabeledContent { Text(value).foregroundStyle(model.theme.muted).textSelection(.enabled) } label: { Label(title, systemImage: symbol) }
    }
}

/// Help & Feedback: the version, updates, diagnostics, a bug report, the help space.
struct HelpPage: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openURL) private var openURL
    @State private var offer: UpdateOffer?
    @State private var checked = false
    @State private var copied = false

    var body: some View {
        let info = helpInfo()
        List {
            Section {
                LabeledContent("Version", value: info.versionLine)
                if let offer {
                    if let url = URL(string: offer.link) ?? URL(string: info.releasePage) {
                        Link(destination: url) {
                            Label(offer.headline.isEmpty ? "Update available" : offer.headline, systemImage: "arrow.down.circle")
                        }
                    }
                } else {
                    Button { Task { offer = try? await model.morpheus.checkForUpdate(); checked = true } } label: {
                        Label(checked ? "You are up to date" : "Check for updates", systemImage: "arrow.triangle.2.circlepath")
                    }
                }
                if let url = URL(string: info.releasePage) { Link(destination: url) { Label("Release notes", systemImage: "doc.text") } }
            }
            .listRowBackground(model.theme.raised)
            Section {
                Button {
                    Task {
                        UIPasteboard.general.string = await model.morpheus.diagnosticsText(os: "iOS \(UIDevice.current.systemVersion)", device: UIDevice.current.model)
                        copied = true
                    }
                } label: { Label(copied ? "Copied" : "Copy diagnostics", systemImage: "doc.on.doc") }
                Button {
                    Task {
                        let link = await model.morpheus.bugReportUrl(os: "iOS \(UIDevice.current.systemVersion)", device: UIDevice.current.model)
                        if let url = URL(string: link) { openURL(url) }
                    }
                } label: { Label("Report a bug", systemImage: "ladybug") }
                if let url = URL(string: info.spaceLink) { Link(destination: url) { Label("Get help", systemImage: "lifepreserver") } }
            }
            .listRowBackground(model.theme.raised)
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .defaultScrollAnchor(.bottom)
    }
}

/// My profile: the picture, the name and the status, saved through the core.
struct ProfileEditor: View {
    @Environment(AppModel.self) private var model
    @State private var profile: OwnProfile?
    @State private var name = ""
    @State private var status = ""
    @State private var photos: [PhotosPickerItem] = []
    @State private var saved = false
    @State private var failure: String?

    var body: some View {
        Section {
            HStack(spacing: 16) {
                Avatar(name: name.isEmpty ? (profile?.userId ?? "?") : name, media: profile?.avatar, size: 64)
                PhotosPicker(selection: $photos, maxSelectionCount: 1, matching: .images) { Text("Change picture") }
                    .accessibilityIdentifier("profile-picture")
                Spacer()
                if profile?.avatar != nil {
                    Button("Remove", role: .destructive) {
                        Task { try? await model.morpheus.removeOwnPicture(); profile = try? await model.morpheus.ownProfile() }
                    }
                }
            }
            .frame(minHeight: 64)
            TextField("Display name", text: $name).accessibilityIdentifier("profile-name")
            TextField("Status", text: $status).accessibilityIdentifier("profile-status")
            Button { Task { await save() } } label: { Label(saved ? "Saved" : "Save", systemImage: saved ? "checkmark" : "square.and.arrow.down") }
                .accessibilityIdentifier("profile-save")
            if let failure { Text(failure).font(.footnote).foregroundStyle(model.theme.danger) }
        }
        .listRowBackground(model.theme.raised)
        .task {
            profile = try? await model.morpheus.ownProfile()
            name = profile?.name ?? ""
            status = (try? await model.morpheus.ownStatus()) ?? ""
        }
        .onChange(of: photos) { _, items in
            guard let item = items.first else { return }
            Task {
                if let data = try? await item.loadTransferable(type: Data.self) {
                    try? await model.morpheus.setOwnPicture(fileName: "picture.jpg", bytes: data)
                    profile = try? await model.morpheus.ownProfile()
                }
                photos = []
            }
        }
    }

    private func save() async {
        do {
            if name != profile?.name { try await model.morpheus.setOwnName(name: name) }
            try await model.morpheus.setStatus(text: status)
            saved = true
            failure = nil
        } catch { failure = "\(error)" }
    }
}

/// Verify this device with another one of the account: the core's panel at each step (the emoji to compare, then the result).
struct VerifySheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var panel: VerificationPanel?
    @State private var flow: VerificationFlow?
    @State private var watch: TaskHandle?
    @State private var failure: String?

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 20) {
                    Spacer(minLength: 0)
                    if let panel {
                        Text(panel.text).font(.headline).multilineTextAlignment(.center)
                            .foregroundStyle(panel.tone == .error ? model.theme.danger : model.theme.text)
                            .accessibilityIdentifier("verify-text")
                        if !panel.emojis.isEmpty {
                            LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 4), spacing: 16) {
                                ForEach(Array(panel.emojis.enumerated()), id: \.offset) { _, emoji in
                                    VStack(spacing: 4) {
                                        Text(emoji.symbol).font(.largeTitle)
                                        Text(emoji.name).font(.caption).foregroundStyle(model.theme.muted)
                                    }
                                    .accessibilityElement(children: .combine)
                                }
                            }
                        }
                        if let code = panel.qr { QRCodeView(code: code).frame(width: 200, height: 200).accessibilityLabel("Code to scan") }
                        ForEach(Array(panel.buttons.enumerated()), id: \.offset) { _, button in
                            Button {
                                Haptics.tap()
                                if button.action == .dismiss { dismiss() }
                                Task { try? await flow?.act(action: button.action) }
                            } label: {
                                Text(button.label).bold().frame(maxWidth: .infinity, minHeight: 44)
                                    .foregroundStyle(button.kind == .primary ? model.theme.onAccentSolid : button.kind == .danger ? model.theme.danger : model.theme.text)
                                    .background(button.kind == .primary ? model.theme.accentSolid : model.theme.raised, in: Capsule())
                            }
                        }
                    } else if let failure {
                        Text(failure).foregroundStyle(model.theme.danger)
                    } else {
                        ProgressView("Waiting for your other device")
                    }
                }
                .padding(24)
                .containerRelativeFrame(.vertical, alignment: .bottom) { length, _ in length }
            }
            .defaultScrollAnchor(.bottom)
            .background(model.theme.surface)
            .navigationTitle("Verify this device")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
        }
        .presentationDetents([.medium, .large])
        .task {
            do {
                let started = try await model.morpheus.requestVerification()
                flow = started
                watch = started.watch(listener: VerifyBridge { panel in Task { @MainActor in self.panel = panel } })
            } catch { failure = "\(error)" }
        }
        .accessibilityIdentifier("verify-sheet")
    }
}

final class VerifyBridge: VerificationListener, @unchecked Sendable {
    let handler: @Sendable (VerificationPanel) -> Void
    init(_ handler: @escaping @Sendable (VerificationPanel) -> Void) { self.handler = handler }
    func onPanel(panel: VerificationPanel) { handler(panel) }
}

/// A QR code from the core's modules (row by row, dark is true).
struct QRCodeView: View {
    let code: PanelCode

    var body: some View {
        Canvas { context, size in
            let n = Int(code.size)
            guard n > 0 else { return }
            let cell = min(size.width, size.height) / CGFloat(n)
            context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(.white))
            for (i, dark) in code.modules.enumerated() where dark {
                context.fill(Path(CGRect(x: CGFloat(i % n) * cell, y: CGFloat(i / n) * cell, width: cell, height: cell)), with: .color(.black))
            }
        }
    }
}
