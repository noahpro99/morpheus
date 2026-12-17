import SwiftUI

/// The You page, as a sheet over the lists (Android's profile tab): inset-grouped, bottom-first. Sign out is the top row, the pages
/// follow in the core's phone order (the most used lowest), and the profile row is the last, just above the sheet's edge.
struct SettingsSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var path: [String] = []

    var body: some View {
        NavigationStack(path: $path) {
            List {
                Section {
                    Button(role: .destructive) {
                        dismiss()
                        Task { await model.signOut() }
                    } label: {
                        Label("Sign out", systemImage: "rectangle.portrait.and.arrow.right")
                    }
                    .accessibilityIdentifier("sign-out")
                }
                .listRowBackground(model.theme.raised)
                AccountsSection()
                Section {
                    // Bottom-first: the core lists the pages from the lowest row up, so the list is drawn reversed.
                    ForEach(Array(settingsGroups().filter { $0.key != "Account" }.reversed()), id: \.key) { group in
                        NavigationLink(value: group.key) {
                            Label(group.label, systemImage: SettingsSheet.symbol(group.key))
                        }
                        .accessibilityIdentifier("settings-\(group.key)")
                    }
                }
                .listRowBackground(model.theme.raised)
                Section {
                    NavigationLink(value: "Account") { profile }
                        .accessibilityIdentifier("settings-profile")
                }
                .listRowBackground(model.theme.raised)
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .background(model.theme.surface)
            .defaultScrollAnchor(.bottom)
            .navigationTitle("You")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() }.accessibilityIdentifier("settings-done") }
            }
            .navigationDestination(for: String.self) { key in SettingsPageView(key: key) }
        }
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .accessibilityIdentifier("settings")
    }

    private var profile: some View {
        let account = model.morpheus.account()
        let id = account?.userId ?? ""
        return HStack(spacing: 12) {
            Avatar(name: String(id.dropFirst()), media: nil, size: 44)
            VStack(alignment: .leading, spacing: 2) {
                Text(id.split(separator: ":").first.map { String($0.dropFirst()) } ?? "You").font(.headline)
                Text(id).font(.footnote).foregroundStyle(model.theme.muted)
            }
        }
        .frame(minHeight: 56)
    }

    static func symbol(_ key: String) -> String {
        switch key {
        case "Appearance": "paintpalette"
        case "Notifications": "bell"
        case "VoiceVideo": "mic"
        case "Security": "lock.shield"
        case "StreamerMode": "eye.slash"
        case "Bridges": "link"
        case "Help": "questionmark.circle"
        default: "person.crop.circle"
        }
    }
}

private struct SettingsPageView: View {
    @Environment(AppModel.self) private var model
    let key: String

    var body: some View {
        Group {
            switch key {
            case "Appearance": AppearancePage()
            case "Notifications": NotificationsPage()
            case "Account": AccountPage()
            case "VoiceVideo": VoicePage()
            case "Security": SecurityPage()
            case "Help": HelpPage()
            default:
                ContentUnavailableView(label(key), systemImage: SettingsSheet.symbol(key), description: Text("Not on iPhone yet."))
            }
        }
        .navigationTitle(label(key))
        .navigationBarTitleDisplayMode(.inline)
        .background(model.theme.surface)
    }

    private func label(_ key: String) -> String {
        settingsGroups().first { $0.key == key }?.label ?? key
    }
}

struct AppearancePage: View {
    @Environment(AppModel.self) private var model
    @State private var current = ""
    @State private var clock24 = false

    var body: some View {
        List {
            Section("Theme") {
                ForEach(model.morpheus.themes(), id: \.key) { choice in
                    Button {
                        Haptics.selection()
                        model.choose(theme: choice.key)
                        current = choice.key
                    } label: {
                        HStack {
                            HStack(spacing: 0) {
                                Color(rgb: choice.sidebar)
                                Color(rgb: choice.chat)
                            }
                            .frame(width: 32, height: 22)
                            .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                            Text(choice.label).foregroundStyle(model.theme.text)
                            Spacer()
                            if current == choice.key {
                                Image(systemName: "checkmark").foregroundStyle(model.theme.accent).accessibilityLabel("Selected")
                            }
                        }
                    }
                }
            }
            .listRowBackground(model.theme.raised)
            Section("Time") {
                Toggle("24-hour clock", isOn: $clock24)
                    .onChange(of: clock24) { _, on in try? model.morpheus.setClock24Hour(on: on) }
            }
            .listRowBackground(model.theme.raised)
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .defaultScrollAnchor(.bottom)
        .onAppear {
            current = model.morpheus.appearance().theme
            clock24 = model.morpheus.clock24Hour()
        }
    }
}

struct NotificationsPage: View {
    @Environment(AppModel.self) private var model
    @State private var enabled = true
    @State private var sounds = true
    @State private var content = "full"

    var body: some View {
        List {
            Section("This device") {
                Toggle("Notifications", isOn: $enabled)
                    .onChange(of: enabled) { _, on in try? model.morpheus.setNotifyEnabled(on: on) }
                Toggle("Sounds", isOn: $sounds)
                    .onChange(of: sounds) { _, on in try? model.morpheus.setNotifySounds(on: on) }
                Picker("Show", selection: $content) {
                    ForEach(model.morpheus.notifyContentChoices(), id: \.key) { Text($0.label).tag($0.key) }
                }
                .onChange(of: content) { _, key in try? model.morpheus.setNotifyContent(key: key) }
            }
            .listRowBackground(model.theme.raised)
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .defaultScrollAnchor(.bottom)
        .onAppear {
            let device = model.morpheus.notifyDevice()
            enabled = device.enabled
            sounds = device.sounds
            content = device.content
        }
    }
}

private struct AccountPage: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let account = model.morpheus.account()
        List {
            ProfileEditor()
            Section {
                row("User ID", account?.userId ?? "")
                row("Homeserver", account?.homeserver ?? "")
                row("Device ID", account?.deviceId ?? "")
            }
            .listRowBackground(model.theme.raised)
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .defaultScrollAnchor(.bottom)
    }

    private func row(_ title: String, _ value: String) -> some View {
        LabeledContent(title) { Text(value).foregroundStyle(model.theme.muted).textSelection(.enabled) }
    }
}

/// The saved accounts: tap one to switch to it, or add another beside this one.
struct AccountsSection: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var accounts: [AccountItem] = []

    var body: some View {
        Section("Accounts") {
            ForEach(accounts, id: \.key) { account in
                Button {
                    guard !account.active else { return }
                    Haptics.selection()
                    dismiss()
                    Task { await model.switchTo(account: account.key) }
                } label: {
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(account.userId).foregroundStyle(model.theme.text)
                            Text(account.homeserver).font(.footnote).foregroundStyle(model.theme.muted)
                        }
                        Spacer()
                        if account.active { Image(systemName: "checkmark").foregroundStyle(model.theme.accent).accessibilityLabel("Signed in") }
                    }
                }
            }
            Button {
                dismiss()
                model.addingAccount = true
            } label: { Label("Add account", systemImage: "person.badge.plus") }
            .accessibilityIdentifier("add-account")
        }
        .listRowBackground(model.theme.raised)
        .task { accounts = (try? await model.morpheus.savedAccounts()) ?? [] }
    }
}
