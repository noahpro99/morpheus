import PhotosUI
import SwiftUI

/// Edit profile, as Android's `ProfileSettings` (#808, #997): the core's "profile" group, a row each for Choose a picture, Remove picture (when there is
/// one), Display name (the current name beneath) and Set status, the last two asking in an alert. The first-run profile step shows the same group.
struct ProfileEditor: View {
    @Environment(AppModel.self) private var model
    var onboarding = false
    @State private var profile: OwnProfile?
    @State private var status = ""
    @State private var photos: [PhotosPickerItem] = []
    @State private var editing: Field?
    @State private var text = ""
    @State private var failure: String?

    private enum Field: String, Identifiable {
        case name, status
        var id: String { rawValue }
    }

    var body: some View {
        let section = coreScreen("settings:Account", flags: profile?.avatar != nil ? ["has-picture"] : []).part("profile")
        NativeSection(onboarding ? nil : section.title) {
            ForEach(section.topDown, id: \.id) { item in
                switch item.id {
                case "own-picture":
                    PhotosPicker(selection: $photos, maxSelectionCount: 1, matching: .images) {
                        Label(item.label, systemImage: CoreIcons.symbol(item.icon))
                    }
                    .testID(item.id)
                case "own-picture-remove":
                    CoreRow(item: item) {
                        Task { try? await model.morpheus.removeOwnPicture(); await load() }
                    }
                case "own-name-row":
                    CoreRow(item: item, supporting: profile?.name.isEmpty == false ? profile?.name : profile?.userId) {
                        text = profile?.name ?? ""
                        editing = .name
                    }
                case "own-status-row":
                    CoreRow(item: item) {
                        text = status
                        editing = .status
                    }
                default: EmptyView()
                }
            }
            if let failure { Text(failure).font(.footnote).foregroundStyle(model.theme.danger) }
        }
        // Remove picture and a failure fade in and out as the picture is set or the save fails (#1029).
        .eases(profile?.avatar != nil)
        .eases(failure)
        .eases(profile?.name)
        .task { await load() }
        .onChange(of: photos) { _, items in
            guard let item = items.first else { return }
            Task {
                if let data = try? await item.loadTransferable(type: Data.self) {
                    try? await model.morpheus.setOwnPicture(fileName: "picture.jpg", bytes: data)
                    await load()
                }
                photos = []
            }
        }
        .alert(editing == .name ? "Display name" : "Set status", isPresented: Binding(get: { editing != nil }, set: { if !$0 { editing = nil } })) {
            TextField(editing == .name ? "Display name" : "Status", text: $text).testID(editing == .name ? "own-name" : "profile-status")
            Button("Save") { Task { await save() } }.testID(editing == .name ? "own-name-save" : "profile-save")
            Button("Cancel", role: .cancel) {}
        }
    }

    private func load() async {
        profile = try? await model.morpheus.ownProfile()
        status = (try? await model.morpheus.ownStatus()) ?? ""
    }

    private func save() async {
        do {
            if editing == .name { if text != profile?.name { try await model.morpheus.setOwnName(name: text) } } else { try await model.morpheus.setStatus(text: text) }
            failure = nil
            await load()
        } catch { failure = "\(error)" }
    }
}

/// Verify this device with another one of the account: the core's panel at each step (the emoji to compare, then the result).
struct VerifyPage: View {
    @Environment(AppModel.self) private var model
    @State private var panel: VerificationPanel?
    @State private var flow: VerificationFlow?
    @State private var watch: TaskHandle?
    @State private var failure: String?

    var body: some View {
        Group {
            ScrollView {
                VStack(spacing: 20) {
                    Spacer(minLength: 0)
                    if let panel {
                        Text(panel.text).font(.headline).multilineTextAlignment(.center)
                            .foregroundStyle(panel.tone == .error ? model.theme.danger : model.theme.text)
                            .testID("verify-text")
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
                                if button.action == .dismiss { model.nav.pop() }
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
            .background(model.theme.surface)
            // Each step of the flow fades in over the one before it: the words, the emoji, the code, the buttons (#1029).
            .eases(panel?.text)
            .eases(panel?.tone)
            .eases(panel?.emojis.count)
            .eases(panel?.qr != nil)
            .eases(panel?.buttons.map(\.label))
            .eases(failure)
        }
        .task {
            do {
                let started = try await model.morpheus.requestVerification()
                flow = started
                watch = started.watch(listener: VerifyBridge { panel in Task { @MainActor in self.panel = panel } })
            } catch { failure = "\(error)" }
        }
        .testID("verify-sheet")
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
