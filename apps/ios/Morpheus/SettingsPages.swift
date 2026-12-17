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
                    Link(destination: URL(string: offer.link) ?? URL(string: info.releasePage)!) {
                        Label(offer.headline.isEmpty ? "Update available" : offer.headline, systemImage: "arrow.down.circle")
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
