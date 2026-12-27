import SwiftUI

/// Security & Privacy, as Android's `SecurityPage` (SecuritySettings.kt), top to bottom: Locked chats (Lock after), the devices signed into Matrix
/// (this device first, Show all devices), Encryption (this device's state and key backup) and the ways to fix it, in the order the core keeps
/// (`securityActions`): Verify with another device, Enter your recovery key, a new recovery key, Identity reset, Set up recovery.
struct SecurityPage: View {
    @Environment(AppModel.self) private var model
    @State private var status: SecurityStatus?
    @State private var devices: [DeviceItem]?
    @State private var expanded = false
    @State private var choices: [LockTimeoutChoice] = []
    @State private var newKey: String?
    @State private var entering = false
    @State private var changing = false
    @State private var resetting = false
    @State private var password = ""
    @State private var custom = false
    @State private var number = ""
    @State private var failure: String?
    @State private var busy = false

    var body: some View {
        NativeBottomList {
            // The page is the core's definition (#963): its sections from the top, their titles and rows. (Scan Desktop QR Code is not on iPhone yet.)
            ForEach(coreScreen("settings:Security").topDown, id: \.id) { section in
            switch section.id {
            case "locked":
            NativeSection(section.title) {
                Menu {
                    ForEach(choices, id: \.key) { choice in
                        Button {
                            if choice.key == "custom" { custom = true } else {
                                try? model.morpheus.setLockTimeout(key: choice.key)
                                choices = model.morpheus.lockTimeoutChoices()
                            }
                        } label: { Label(choice.label, systemImage: choice.selected ? "checkmark" : "") }
                    }
                } label: {
                    HStack(spacing: 12) {
                        Image(systemName: CoreIcons.symbol(section.row("lock-timeout-selector").icon)).frame(width: 24).accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(section.row("lock-timeout-selector").label).foregroundStyle(model.theme.text)
                            Text(choices.first { $0.selected }?.label ?? "Immediately").font(.footnote).foregroundStyle(model.theme.muted)
                        }
                        Spacer()
                        Image(systemName: "chevron.up.chevron.down").font(.footnote).foregroundStyle(model.theme.muted).accessibilityHidden(true)
                    }
                }
                .testID(section.row("lock-timeout-selector").id)
                Text("A chat locked with Face ID or your passcode opens again with them only. Unlocked, it locks itself when you have not been looking at it for:")
                    .font(.footnote).foregroundStyle(model.theme.muted)
            }
            case "devices":
            NativeSection(section.title) {
                if let devices {
                    ForEach(shownDevices(devices), id: \.id) { device in
                        HStack(spacing: 12) {
                            Image(systemName: Self.icon(device.name)).frame(width: 24).foregroundStyle(model.theme.accent).accessibilityHidden(true)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(device.name.isEmpty ? device.id : device.name)
                                Text(device.id + " \u{00B7} " + (device.verified ? "verified" : "unverified")).font(.footnote).foregroundStyle(model.theme.muted)
                            }
                            Spacer()
                            if device.isCurrent { Text("this device").font(.caption).foregroundStyle(model.theme.muted).testID("device-this") }
                        }
                        .testID("device-row-\(device.id)")
                    }
                    if devices.count > collapsed(devices).count {
                        Button { expanded.toggle() } label: {
                            Label(expanded ? "Show fewer" : "Show all devices", systemImage: expanded ? "chevron.up" : "chevron.down")
                        }
                        .testID(expanded ? "devices-collapse" : "devices-expand")
                    }
                } else {
                    ProgressView().frame(maxWidth: .infinity)
                }
            }
            case "encryption":
            NativeSection(section.title) {
                if let status {
                    HStack(spacing: 12) {
                        Image(systemName: "shield").frame(width: 24).foregroundStyle(model.theme.accent).accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(status.deviceVerified ? "This device is verified" : "This device is not verified")
                                .testID("settings-security-state")
                            Text(backup(status.recovery)).font(.footnote).foregroundStyle(model.theme.muted)
                                .testID("settings-security-backup")
                        }
                    }
                } else {
                    Text("Loading\u{2026}").foregroundStyle(model.theme.muted)
                }
            }
            case "security-actions":
            if let status { actions(status) }
            default: EmptyView()
            }
            }
            if let failure { Text(failure).font(.footnote).foregroundStyle(model.theme.danger).flipped.listRowBackground(Color.clear).listRowSeparator(.hidden) }
        }
        // The devices, the status, the actions and a failure arrive as they load or change: they fade in and out, never switch (#1029).
        .eases(devices?.map(\.id))
        .eases(expanded)
        .eases(status?.deviceVerified)
        .eases(status != nil)
        .eases(newKey != nil)
        .eases(failure)
        .eases(status.map { securityActions(deviceVerified: $0.deviceVerified, recovery: $0.recovery).map(\.label) })
        .task {
            choices = model.morpheus.lockTimeoutChoices()
            await reload()
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(4))
                status = await model.refreshSecurity()
            }
        }
        // A dialog that keeps itself open on a wrong key, with the reason in it (#1000; a SwiftUI .alert closes on every button).
        .sheet(isPresented: $entering) { RecoveryKeySheet { Task { await reload() } } }
        .alert("New recovery key", isPresented: $changing) {
            Button("Create new key") { make { try await model.morpheus.changeRecoveryKey() } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Your old key stops working: devices you sign in to later need the new key to read your encrypted history. Make a new key?")
        }
        .alert("Identity reset", isPresented: $resetting) {
            SecureField("Password", text: $password)
            Button(securityCopy().identityResetButton, role: .destructive) {
                let word = password
                password = ""
                make { try await model.morpheus.resetIdentity(password: word, opener: BrowserLauncher()) }
            }
            Button("Cancel", role: .cancel) { password = "" }
        } message: { Text(securityCopy().identityResetWarning) }
        .alert("Custom", isPresented: $custom) {
            TextField("Time", text: $number).keyboardType(.numberPad)
            ForEach(["seconds", "minutes", "hours"], id: \.self) { unit in
                Button(unit.capitalized) {
                    do { try model.morpheus.setLockTimeoutCustom(number: number, unit: unit); failure = nil } catch { failure = "\(error)" }
                    choices = model.morpheus.lockTimeoutChoices()
                    number = ""
                }
            }
            Button("Cancel", role: .cancel) { number = "" }
        }
    }

    @ViewBuilder
    private func actions(_ status: SecurityStatus) -> some View {
        if let shown = newKey {
            NativeSection("Your recovery key") {
                Label { Text(shown).font(.body.monospaced()).textSelection(.enabled) } icon: { Image(systemName: "key").accessibilityHidden(true) }
                    .testID("new-recovery-key")
                Text("Save it somewhere safe, like a password manager. With it, any new device can read your encrypted history; without it, history is lost if you lose all your signed-in devices.")
                    .font(.footnote).foregroundStyle(model.theme.muted)
                Button("I have saved it") { newKey = nil }.testID("key-saved")
            }
        } else {
            let list = securityActions(deviceVerified: status.deviceVerified, recovery: status.recovery)
            if list.contains(where: { $0.kind == .verify }) {
                Text(securityCopy().unverifiedExplanation).font(.footnote).foregroundStyle(model.theme.muted).padding(.horizontal, 16).flipped.listRowBackground(Color.clear).listRowSeparator(.hidden)
                    .testID("settings-security-explanation")
            }
            ForEach(Array(list.enumerated()), id: \.offset) { _, item in
                NativeSection {
                    Button { run(item.kind) } label: {
                        HStack(spacing: 12) {
                            Image(systemName: Self.symbol(item.kind)).frame(width: 24).accessibilityHidden(true)
                                .foregroundStyle(item.kind == .identityReset ? model.theme.danger : model.theme.accent)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.label).foregroundStyle(item.kind == .identityReset ? model.theme.danger : model.theme.text)
                                Text(item.note).font(.footnote).foregroundStyle(model.theme.muted).multilineTextAlignment(.leading)
                            }
                            Spacer(minLength: 0)
                        }
                    }
                    .disabled(busy)
                    .testID(Self.identifier(item.kind))
                }
            }
        }
    }

    private func run(_ kind: SecurityActionKind) {
        switch kind {
        case .verify: model.nav.push(.verify)
        case .enterKey: entering = true
        case .newKey: changing = true
        case .identityReset: resetting = true
        case .setUp: make { try await model.morpheus.enableRecovery() }
        }
    }

    private func make(_ call: @escaping () async throws -> String) {
        guard !busy else { return }
        busy = true
        Task {
            do { newKey = try await call(); failure = nil } catch { failure = "\(error)" }
            busy = false
            await reload()
        }
    }

    private func reload() async {
        status = await model.refreshSecurity()
        devices = (try? await model.morpheus.ownDeviceList()) ?? []
    }

    private func collapsed(_ all: [DeviceItem]) -> [DeviceItem] {
        all.filter(\.isCurrent) + all.filter { !$0.isCurrent }.prefix(2)
    }

    private func shownDevices(_ all: [DeviceItem]) -> [DeviceItem] {
        expanded ? all.filter(\.isCurrent) + all.filter { !$0.isCurrent } : collapsed(all)
    }

    private func backup(_ kind: RecoveryKind) -> String {
        switch kind {
        case .enabled: "Key backup connected"
        case .needsKey: "Key backup found; enter your recovery key to read older messages"
        case .disabled: "No key backup on this account"
        default: "Checking key backup\u{2026}"
        }
    }

    private static func icon(_ name: String) -> String {
        let n = name.lowercased()
        if ["android", "ios", "iphone", "ipad", "phone", "mobile"].contains(where: { n.contains($0) }) { return "iphone" }
        if ["linux", "windows", "mac", "desktop", "web", "firefox", "chrome", "safari", "edge", "element"].contains(where: { n.contains($0) }) { return "desktopcomputer" }
        return "macbook.and.iphone"
    }

    private static func symbol(_ kind: SecurityActionKind) -> String {
        switch kind {
        case .verify: "checkmark.shield"
        case .enterKey, .newKey: "key"
        case .identityReset: "arrow.triangle.2.circlepath"
        case .setUp: "lock"
        }
    }

    private static func identifier(_ kind: SecurityActionKind) -> String {
        switch kind {
        case .verify: "verify-device"
        case .enterKey: "recovery-key-row"
        case .newKey: "new-recovery-key-action"
        case .identityReset: "identity-reset"
        case .setUp: "set-up-recovery"
        }
    }
}

/// Enter your recovery key: the key is typed here; a wrong one leaves the dialog open with the reason under the field, the right one closes it
/// (Android's `ConfirmDialog` with `unlockHere`, #881).
private struct RecoveryKeySheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let unlocked: () -> Void
    @State private var key = ""
    @State private var problem: String?
    @State private var busy = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Recovery key", text: $key).textInputAutocapitalization(.never).autocorrectionDisabled()
                        .testID("recovery-key")
                } footer: {
                    if let problem { Text(problem).foregroundStyle(model.theme.danger).testID("settings-error") }
                }
            }
            .eases(problem)
            .navigationTitle("Recovery key")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.testID("dialog-cancel") }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Unlock") { unlock() }.disabled(busy || key.trimmingCharacters(in: .whitespaces).isEmpty).testID("recover")
                }
            }
        }
        .presentationDetents([.medium])
    }

    private func unlock() {
        busy = true
        Task {
            do {
                try await model.morpheus.recover(recoveryKey: key.trimmingCharacters(in: .whitespaces))
                unlocked()
                dismiss()
            } catch {
                if case let FfiError.Failed(reason) = error, !reason.contains("://") { problem = reason } else { problem = "That recovery key did not work. Check it and try again." }
            }
            busy = false
        }
    }
}
