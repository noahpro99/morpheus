import SwiftUI

/// The You page (Android's Settings): a full page that slides in and is swiped away, no title bar, bottom-first: Sign out on top, the core's
/// phone page order, the profile row last.
struct SettingsRoot: View {
    @Environment(AppModel.self) private var model
    @State private var searching = false
    @State private var accounts = false
    @State private var asking: SignOutAsk?

    var body: some View {
        ZStack {
            VStack(spacing: 0) {
                list
                searchBar
            }
            if searching {
                Palette(close: { searching = false }, choose: { hit in
                    searching = false
                    if !hit.page.isEmpty { model.nav.push(.settingsPage(hit.page)) }
                }, settings: true)
                .swipePage(back: { searching = false }, overlay: true)
                .zIndex(1)
            }
        }
        .animation(Motion.slide, value: searching)
        .background(model.theme.surface)
        .sheet(isPresented: $accounts) { AccountSwitcherSheet() }
        .alert(asking?.title ?? "", isPresented: Binding(get: { asking != nil }, set: { if !$0 { asking = nil } }), presenting: asking) { ask in
            Button(ask.confirm, role: .destructive) { Task { await model.signOut() } }
            Button("Cancel", role: .cancel) {}
        } message: { ask in
            Text([ask.body, ask.warning, ask.next].compactMap { $0 }.joined(separator: "\n\n"))
        }
        .accessibilityIdentifier("settings")
    }

    private var list: some View {
        List {
            // Top to bottom, as Android's: Sign out in a group of its own, far from the hand; the pages (the first the lowest); then your
            // profile and Switch account just above the search bar.
            Section {
                Button(role: .destructive) { Task { await askSignOut() } } label: {
                    Label("Sign out", systemImage: "rectangle.portrait.and.arrow.right")
                }
                .accessibilityIdentifier("sign-out")
            }
            .listRowBackground(model.theme.raised)
            Section {
                // Bottom-first: the core lists the pages from the lowest row up, so the list is drawn reversed.
                ForEach(Array(settingsGroups().filter { $0.key != "Account" }.reversed()), id: \.key) { group in
                    pageRow(group.key) { Label(group.label, systemImage: SettingsRoot.symbol(group.key)) }
                        .accessibilityIdentifier("settings-\(group.key)")
                }
            }
            .listRowBackground(model.theme.raised)
            Section {
                pageRow("Account") { profile }
                    .accessibilityIdentifier("settings-profile")
                Button { Haptics.tap(); accounts = true } label: { Label("Switch account", systemImage: "person.2") }
                    .accessibilityIdentifier("account-switch")
            }
            .listRowBackground(model.theme.raised)
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .defaultScrollAnchor(.bottom)
        .pullDownRoom()
    }

    /// The settings search: a pill at the foot that opens the palette limited to settings, as Android's bar does.
    private var searchBar: some View {
        Button { Haptics.tap(); searching = true } label: {
            HStack(spacing: 12) {
                Image(systemName: "magnifyingglass").foregroundStyle(model.theme.muted).accessibilityHidden(true)
                Text("Search settings").foregroundStyle(model.theme.muted)
                Spacer(minLength: 0)
            }
            .padding(.leading, 16).frame(maxWidth: .infinity, minHeight: 56, alignment: .leading).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .glass(in: Capsule(), interactive: true)
        .padding(.horizontal, 12).padding(.vertical, 8)
        .accessibilityIdentifier("settings-search")
    }

    private func askSignOut() async {
        let status = try? await model.morpheus.securityStatus()
        let others = max(0, ((try? await model.morpheus.savedAccounts())?.count ?? 1) - 1)
        asking = signOutAsk(recovery: status?.recovery ?? .unknown, otherDevices: status?.otherDevices ?? 0, otherAccounts: UInt32(others))
    }

    private func pageRow<Label: View>(_ key: String, @ViewBuilder label: () -> Label) -> some View {
        Button { Haptics.tap(); model.nav.push(.settingsPage(key)) } label: {
            HStack {
                label().foregroundStyle(model.theme.text)
                Spacer()
                Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(model.theme.muted).accessibilityHidden(true)
            }
            .contentShape(Rectangle())
        }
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

struct SettingsPageView: View {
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
                ContentUnavailableView(label(key), systemImage: SettingsRoot.symbol(key), description: Text("Not on iPhone yet."))
            }
        }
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
        .pullDownRoom()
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
        .pullDownRoom()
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
        .pullDownRoom()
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
