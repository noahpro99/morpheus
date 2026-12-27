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
        .signOutAlert($asking)
        // A container of its own: an id set on the page itself went onto the search bar and the rows that had set theirs (the bar was "settings").
        .accessibilityElement(children: .contain)
        .testID("settings")
    }

    /// Settings home from the core's definition (#963, `screen_settings_home`): a native inset-grouped list, flipped like Android's reversed layout so the
    /// first section and the first row are the lowest and the page rests at the bottom (rows and headers are flipped back, so everything reads as
    /// the system's). The core says the order, the ids, the labels, the icons and the actions; this draws them.
    private var list: some View {
        let home = screenSettingsHome(updateAvailable: false)
        return List {
            ForEach(home.sections, id: \.id) { section in
                Section {
                    // (The core lists every group from the lowest row up, and a row of the flipped list is the lowest first.)
                    ForEach(section.items, id: \.id) { item in
                        row(item).flipped
                    }
                }
            }
            // Half a page of room above the top row, real content (the first thing at the top of the flipped list).
            Color.clear.containerRelativeFrame(.vertical) { length, _ in length / 2 }
                .listRowBackground(Color.clear).listRowSeparator(.hidden).accessibilityHidden(true)
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .scrollIndicators(.hidden)
        .scrollBounceBehavior(.always)
        .softTopEdge(flipped: true)
        .flipped
    }

    @ViewBuilder
    private func row(_ item: ScreenItem) -> some View {
        Button {
            Haptics.tap()
            run(item)
        } label: {
            HStack(spacing: 12) {
                if item.id == "profile-row" { profile } else {
                    iconTile(item.icon, destructive: item.kind == .destructive)
                    Text(item.label).foregroundStyle(item.kind == .destructive ? model.theme.danger : model.theme.text)
                }
                Spacer(minLength: 0)
                if item.kind == .navigation {
                    Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(model.theme.muted).accessibilityHidden(true)
                }
            }
            .contentShape(Rectangle())
        }
        .listRowBackground(model.theme.raised)
        .testID(item.id)
    }

    /// An icon in the system Settings' rounded-square tile.
    private func iconTile(_ icon: ScreenIcon?, destructive: Bool) -> some View {
        Image(systemName: SettingsRoot.symbol(of: icon)).font(.subheadline.weight(.semibold))
            .foregroundStyle(destructive ? model.theme.onDanger : model.theme.onAccentSolid)
            .frame(width: 29, height: 29)
            .background(destructive ? model.theme.danger : model.theme.accentSolid, in: RoundedRectangle(cornerRadius: 7, style: .continuous))
            .accessibilityHidden(true)
    }

    /// What choosing a row does, as the core says.
    private func run(_ item: ScreenItem) {
        switch item.action {
        case let .page(screen):
            if let key = screen.split(separator: ":").last { model.nav.push(.settingsPage(String(key))) }
        case .sheet: accounts = true
        case let .confirmCommand(name): if name == "sign-out" { Task { await askSignOut() } }
        case let .command(name): if name == "open-update" { openUpdate() }
        case .none: break
        }
    }

    private func openUpdate() {}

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
        .testID("settings-search")
    }

    private func askSignOut() async { asking = await model.signOutQuestion() }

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

    private var profile: some View { ProfileRowContent() }

    /// The core's semantic icon as an SF Symbol.
    static func symbol(of icon: ScreenIcon?) -> String {
        CoreIcons.symbol(icon)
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
            case "Bridges": BridgesPage()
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

/// Notifications, as Android's page (SettingsScreen.kt `NotificationSettings`), top to bottom: the defaults for group rooms and for direct messages
/// (they come from the homeserver, so grey rows hold their place), link previews, what a notification shows, and this device's own switches.
struct NotificationsPage: View {
    @Environment(AppModel.self) private var model
    var onboarding = false
    var heading: String?
    @Environment(\.openURL) private var openURL
    @State private var enabled = true
    @State private var sounds = true
    @State private var content = "full"
    @State private var defaults: NotifyDefaults?
    @State private var status = Notifier.shared.status
    @State private var previews = PreviewSettings(enabled: true, inEncrypted: false, dismissed: [])

    private var asking: Bool { status == .notDetermined }

    var body: some View {
        // The page is the core's definition (#963): its sections from the top, their titles, rows, ids, labels and icons; the first-run step shows
        // only what a notification shows and this device's switches.
        // This phone's two facts (flags): the system has not been asked yet, and delivery is limited with no push.
        let def = coreScreen("settings:Notifications", flags: onboarding ? (asking ? ["notify-ask"] : []) : ["notify-limited"] + (asking ? ["notify-ask"] : []))
        NativeBottomList {
            if let heading { OnboardingHeading(text: heading) }
            ForEach(def.topDown.filter { !onboarding || $0.id == "notify-content" || $0.id == "notifications" }, id: \.id) { section in
                switch section.id {
                case "notify-rooms", "notify-dms":
                    let dm = section.id == "notify-dms"
                    NativeSection(section.title) {
                        if let defaults {
                            ForEach([("all", "All messages"), ("mentions", "Only mentions")], id: \.0) { mode, words in
                                ChoiceRow(label: words, chosen: (dm ? defaults.dms : defaults.rooms) == mode, identifier: "notify-\(dm ? "dms" : "rooms")-\(mode)") {
                                    Task {
                                        try? await model.morpheus.setNotifyDefault(dm: dm, mode: mode)
                                        self.defaults = try? await model.morpheus.notifyDefaults()
                                    }
                                }
                            }
                        } else {
                            ForEach(0..<2, id: \.self) { _ in
                                RoundedRectangle(cornerRadius: 6).fill(model.theme.muted.opacity(0.2)).frame(height: 20)
                            }
                        }
                    }
                case "previews":
                    NativeSection(section.title) {
                        CoreToggle(item: section.row("previews-enabled"), isOn: Binding(get: { previews.enabled }, set: { on in
                            try? model.morpheus.setPreviewSettings(enabled: on, inEncrypted: previews.inEncrypted)
                            previews = model.morpheus.previewSettings()
                        }))
                        CoreToggle(item: section.row("previews-encrypted"), isOn: Binding(get: { previews.inEncrypted }, set: { on in
                            try? model.morpheus.setPreviewSettings(enabled: previews.enabled, inEncrypted: on)
                            previews = model.morpheus.previewSettings()
                        }))
                    }
                case "notify-content":
                    NativeSection(section.title) {
                        ForEach(model.morpheus.notifyContentChoices(), id: \.key) { choice in
                            ChoiceRow(label: choice.label, chosen: content == choice.key, identifier: "notify-content-\(choice.key)") {
                                try? model.morpheus.setNotifyContent(key: choice.key)
                                content = choice.key
                            }
                        }
                    }
                case "notifications":
                    NativeSection(onboarding ? nil : section.title) {
                        CoreToggle(item: section.row("notify-device"), isOn: $enabled)
                            .onChange(of: enabled) { _, on in try? model.morpheus.setNotifyEnabled(on: on) }
                        CoreToggle(item: section.row("notify-sounds"), isOn: $sounds)
                            .onChange(of: sounds) { _, on in try? model.morpheus.setNotifySounds(on: on) }
                        CoreRow(item: section.row("notify-system")) {
                            if let url = URL(string: UIApplication.openNotificationSettingsURLString) { openURL(url) }
                        }
                        if asking {
                            CoreRow(item: section.row("notify-allow")) {
                                Task {
                                    await Notifier.shared.requestPermission()
                                    status = Notifier.shared.status
                                }
                            }
                        }
                        if !onboarding {
                            // Honest about the limit: without push, iOS gives a closed app no way to hear of a message.
                            let limited = section.row("notify-limited")
                            // The same columns as every row: the icon in a 24 pt column, the words after a 12 pt gap.
                            HStack(alignment: .top, spacing: 12) {
                                Image(systemName: CoreIcons.symbol(limited.icon)).frame(width: 24)
                                    .foregroundStyle(model.theme.accent).accessibilityHidden(true)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(limited.label).foregroundStyle(model.theme.text)
                                    if let words = limited.supporting { Text(words).font(.footnote).foregroundStyle(model.theme.muted) }
                                }
                                Spacer(minLength: 0)
                            }
                            .accessibilityElement(children: .combine)
                            .testID(limited.id)
                            CoreRow(item: section.row("notify-donate")) {
                                if let url = URL(string: "https://github.com/sponsors/noahpro99") { openURL(url) }
                            }
                        }
                    }
                default: EmptyView()
                }
            }
        }
        // The choices fill in as the defaults load, Allow notifications goes once answered, a chosen mark moves (#1029).
        .eases(defaults?.rooms)
        .eases(defaults?.dms)
        .eases(asking)
        .eases(content)
        .onAppear {
            let device = model.morpheus.notifyDevice()
            enabled = device.enabled
            sounds = device.sounds
            content = device.content
            previews = model.morpheus.previewSettings()
        }
        .task {
            await Notifier.shared.refreshStatus()
            status = Notifier.shared.status
        }
        .task { defaults = try? await model.morpheus.notifyDefaults() }
    }
}
private struct AccountPage: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openURL) private var openURL
    @State private var manage: String?

    var body: some View {
        let account = model.morpheus.account()
        // The page is the core's definition (#963): the account group (who and which device, Manage account) under the profile rows.
        let def = coreScreen("settings:Account", flags: manage == nil ? [] : ["manage-url"])
        NativeBottomList {
            ForEach(def.topDown, id: \.id) { section in
                if section.id == "profile" {
                    ProfileEditor()
                } else {
                    NativeSection(section.title) {
                        ForEach(section.topDown, id: \.id) { item in
                            switch item.id {
                            case "settings-account-row":
                                VStack(alignment: .leading, spacing: 2) {
                                    Label(account?.userId ?? "", systemImage: CoreIcons.symbol(item.icon)).testID("settings-account")
                                    if let device = account?.deviceId, !device.isEmpty {
                                        Text("This device: \(device)").font(.footnote).foregroundStyle(model.theme.muted).testID("settings-device")
                                    }
                                }
                                .testID(item.id)
                            case "manage-account":
                                CoreRow(item: item) { if let manage, let url = URL(string: manage) { openURL(url) } }
                            default: EmptyView()
                            }
                        }
                    }
                }
            }
        }
        .eases(manage)
        .task { manage = (try? await model.morpheus.ownManageUrl()) ?? nil }
    }
}

/// The profile row of Settings home as Android's HomeProfile: the picture, the name over the account, and the presence with the status message.
private struct ProfileRowContent: View {
    @Environment(AppModel.self) private var model
    @State private var own: OwnProfile?
    @State private var status = ""

    var body: some View {
        let id = model.morpheus.account()?.userId ?? ""
        let name = own?.name ?? id.split(separator: ":").first.map { String($0.dropFirst()) } ?? "You"
        HStack(spacing: 12) {
            Avatar(name: name, media: own?.avatar, size: 44)
            VStack(alignment: .leading, spacing: 2) {
                Text(name).font(.headline).foregroundStyle(model.theme.text)
                Text(id).font(.footnote).foregroundStyle(model.theme.muted)
                HStack(spacing: 8) {
                    Circle().fill(Color(rgb: 0x23A559FF)).frame(width: 12, height: 12).accessibilityHidden(true)
                    Text("Online").testID("profile-online")
                    if !status.isEmpty {
                        Text("·")
                        Text(status).lineLimit(1).testID("profile-status-message")
                    }
                }
                .font(.footnote).foregroundStyle(model.theme.muted)
            }
        }
        .frame(minHeight: 56)
        .eases(status)
        .eases(own?.name)
        .task {
            own = try? await model.morpheus.ownProfile()
            status = (try? await model.morpheus.ownStatus()) ?? ""
        }
    }
}

extension AppModel {
    /// The question Sign out asks first, in the core's words: what would be lost (keys not backed up, other devices, other accounts).
    func signOutQuestion() async -> SignOutAsk {
        let status = try? await morpheus.securityStatus()
        let others = max(0, ((try? await morpheus.savedAccounts())?.count ?? 1) - 1)
        return signOutAsk(recovery: status?.recovery ?? .unknown, otherDevices: status?.otherDevices ?? 0, otherAccounts: UInt32(others))
    }
}

extension View {
    /// The Sign out confirmation, shared by Settings home and the account switcher (both ask the same question).
    func signOutAlert(_ asking: Binding<SignOutAsk?>) -> some View { modifier(SignOutAlert(asking: asking)) }
}

private struct SignOutAlert: ViewModifier {
    @Environment(AppModel.self) private var model
    @Binding var asking: SignOutAsk?

    func body(content: Content) -> some View {
        content.alert(asking?.title ?? "", isPresented: Binding(get: { asking != nil }, set: { if !$0 { asking = nil } }), presenting: asking) { ask in
            Button(ask.confirm, role: .destructive) { Task { await model.signOut() } }
            Button("Cancel", role: .cancel) {}
        } message: { ask in
            Text([ask.body, ask.warning, ask.next].compactMap { $0 }.joined(separator: "\n\n"))
        }
    }
}
