import PhotosUI
import SwiftUI

/// What a chip under the composer opens (Android's `ChatActions`).
enum RoomSheet: String, Identifiable {
    case info, search, pins
    var id: String { rawValue }
}

/// The room's Info, Search and Pins: full pages over the chat as on Android (`RoomInfo`, `SearchPanel`, the pinned page), swiped away with the
/// finger; the chat stays composed under them. No title bar, the content rests at the bottom.
struct RoomSheetView: View {
    @Environment(AppModel.self) private var model
    let sheet: RoomSheet
    let roomId: String
    let title: String
    let timeline: RoomTimeline?

    var body: some View {
        Group {
            switch sheet {
            case .info: InfoList(roomId: roomId, timeline: timeline)
            case .search: SearchList(timeline: timeline)
            case .pins: PinsList(roomId: roomId)
            }
        }
        .scrollContentBackground(.hidden)
        .background(model.theme.surface)
        .testID("sheet-\(sheet.rawValue)")
    }
}

/// Room Info, in Android's order (RoomInfo.kt, #951), drawn top to bottom as the reverse of its bottom-first list: the people at the very top
/// (a long member list extends upward), then Notifications, Privacy, Files, Leave, and the room's header (picture, name, topic, encryption) at the
/// bottom where the page rests. Editing and inviting are pages of their own, opened from the room's menu, as on Android.
struct InfoList: View {
    @Environment(\.openRoute) private var openRoute
    @Environment(AppModel.self) private var model
    let roomId: String
    let timeline: RoomTimeline?
    @State private var details: RoomDetails?
    @State private var members: [MemberRow]?
    @State private var mode = "all"
    @State private var sure = false
    @State private var encrypted = false

    var body: some View {
        // The page is the core's definition (#963): its sections from the top (the people, Notifications, Privacy, Files, Leave, the header), their
        // titles, row ids, labels, icons and the confirm words of Leave.
        let def = coreScreen("room-info", flags: encrypted ? ["encrypted"] : [])
        BottomFirstList {
            ForEach(def.topDown, id: \.id) { section in
                switch section.id {
                case "info-members": peopleSections(section)
                case "info-notify":
                    PageSection(section.title) {
                        ForEach(section.topDown, id: \.id) { row in
                            let key = row.id.replacingOccurrences(of: "room-notify-", with: "")
                            ChoiceRow(label: row.label, chosen: mode == key, identifier: row.id) {
                                mode = key
                                Task { try? await timeline?.setNotifyMode(mode: key) }
                            }
                        }
                    }
                case "info-privacy":
                    PageSection(section.title) {
                        CoreRow(item: section.row("info-privacy-row")) { openRoute(.roomPage(kind: "privacy", roomId: roomId)) }
                    }
                case "info-files":
                    PageSection(section.title) {
                        let files = section.row("info-files-row")
                        Text(files.label).foregroundStyle(model.theme.muted).testID(files.id)
                    }
                case "info-leave":
                    PageSection {
                        let row = section.row("leave-room")
                        Button(role: .destructive) { leave() } label: {
                            Label(sure ? (row.confirm ?? row.label) : row.label, systemImage: CoreIcons.symbol(row.icon))
                        }
                        .testID(row.id)
                    }
                case "info-header":
                    PageSection {
                        ForEach(section.topDown, id: \.id) { row in
                            if row.id == "info-header-row" {
                                HStack(spacing: 12) {
                                    Avatar(name: details?.name ?? "", media: details?.avatar, size: 56)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(details?.name ?? " ").font(.headline).testID("info-name")
                                        if let topic = details?.topic, !topic.isEmpty { Text(topic).font(.footnote).foregroundStyle(model.theme.muted).testID("info-topic") }
                                    }
                                }
                                .frame(minHeight: 56)
                                .testID(row.id)
                            } else if row.id == "info-encryption-row" {
                                Label(row.label, systemImage: CoreIcons.symbol(row.icon))
                                    .font(.footnote).foregroundStyle(model.theme.muted).testID(row.id)
                            }
                        }
                    }
                default: EmptyView()
                }
            }
        }
        // The page fills in as its facts arrive (the people, the lock, the topic, the notification choice): sections and rows fade in, never switch (#1029).
        .eases(members.map { memberSections($0).flatMap { [$0.title] + $0.members.map(\.userId) } })
        .eases(encrypted)
        .eases(details?.topic)
        .eases(mode)
        .listStyle(.insetGrouped)
        .task {
            details = try? await model.morpheus.roomDetails(roomIdOf: roomId)
            mode = (try? await timeline?.notifyMode()) ?? "all"
            members = try? await timeline?.members()
            encrypted = (model.sidebar?.scopes ?? []).flatMap { $0.sections.flatMap(\.rooms) }.first { $0.id == roomId }?.isEncrypted ?? false
        }
    }

    @ViewBuilder
    private func peopleSections(_ section: ScreenSection) -> some View {
        if let members {
            ForEach(Array(memberSections(members).enumerated()), id: \.offset) { _, kind in
                PageSection(kind.title) {
                    ForEach(kind.members, id: \.userId) { member in
                        HStack(spacing: 12) {
                            Avatar(name: member.name, media: member.avatar, size: 36)
                            Text(member.name).foregroundStyle(model.theme.text)
                            Spacer()
                            Text(member.role == "Moderator" ? "Mod" : member.role).font(.footnote).foregroundStyle(model.theme.muted)
                                .testID("member-role-\(member.name)")
                        }
                        .frame(minHeight: 48)
                    }
                }
            }
        } else {
            PageSection(section.title) {
                ForEach(0..<3, id: \.self) { _ in
                    RoundedRectangle(cornerRadius: 6).fill(model.theme.muted.opacity(0.2)).frame(height: 36)
                }
            }
        }
    }

    private struct MemberSection {
        let title: String
        var members: [MemberItem]
    }

    /// The core's member rows grouped by their headings (Admins, Moderators, Members).
    private func memberSections(_ rows: [MemberRow]) -> [MemberSection] {
        var out: [MemberSection] = []
        for row in rows {
            switch row {
            case let .heading(title): out.append(MemberSection(title: title, members: []))
            case let .member(member):
                if out.isEmpty { out.append(MemberSection(title: "Members", members: [])) }
                out[out.count - 1].members.append(member)
            }
        }
        return out
    }

    /// Leave asks twice (Android's "Tap again to leave"), then goes back to the lists.
    private func leave() {
        guard sure else {
            sure = true
            return
        }
        Task {
            try? await model.morpheus.leaveRoom(roomId: roomId)
            model.nav.clear()
        }
    }
}

/// Invite people: the core's suggestions (friends, then people you talk to), or an address typed.
struct InvitePeopleSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let roomId: String
    @State private var typed = ""
    @State private var people: [FriendItem] = []
    @State private var invited: Set<String> = []
    @State private var result: String?

    var body: some View {
        Group {
            VStack(spacing: 0) {
                BottomFirstList {
                    if let result { Text(result).font(.footnote).foregroundStyle(model.theme.muted).listRowBackground(Color.clear) }
                    // Bottom-first: the best suggestion is the lowest.
                    ForEach(Array(people.reversed()), id: \.userId) { person in
                        Button { Task { await invite(person.userId) } } label: {
                            HStack(spacing: 12) {
                                Avatar(name: person.name, media: person.avatar, size: 40)
                                VStack(alignment: .leading) {
                                    Text(person.name).foregroundStyle(model.theme.text)
                                    Text(person.subtitle).font(.footnote).foregroundStyle(model.theme.muted)
                                }
                                Spacer()
                                Image(systemName: invited.contains(person.userId) ? "checkmark" : "plus").accessibilityHidden(true)
                            }
                        }
                    }
                }
                .eases(result)
                .eases(people.map(\.userId))
                .eases(invited)
                .listStyle(.insetGrouped)
                .scrollContentBackground(.hidden)
                HStack(spacing: 8) {
                    Image(systemName: "at").foregroundStyle(model.theme.muted).padding(.leading, 14).accessibilityHidden(true)
                    TextField("Username or @user:server", text: $typed)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                        .submitLabel(.send)
                        .onSubmit { Task { await invite(typed) } }
                        .padding(.vertical, 12)
                        .testID("invite-field")
                }
                .glassBackground(in: Capsule())
                .padding(.horizontal, 16).padding(.vertical, 8)
            }
            .background(model.theme.surface)
        }
        .task(id: typed) {
            try? await Task.sleep(for: .milliseconds(200))
            people = (try? await model.morpheus.peopleSuggestions(query: typed)) ?? []
        }
        .testID("invite-sheet")
    }

    private func invite(_ who: String) async {
        guard !who.isEmpty else { return }
        do {
            result = try await model.morpheus.invitePeople(roomIdOf: roomId, typed: who)
            invited.insert(who)
            Haptics.tap()
        } catch { result = "\(error)" }
    }
}

private struct SearchList: View {
    @Environment(AppModel.self) private var model
    let timeline: RoomTimeline?
    @State private var query = ""
    @State private var hits: [HitItem] = []
    @State private var searched = false

    var body: some View {
        // The field, the hint and the empty state are the core's definition (#963, Android's SearchPanel): the results fill upward from the field.
        let def = coreScreen("search")
        let input = def.part("search-field").row("search-input")
        let hint = def.part("search-hint").row("search-hint")
        let none = def.part("search-results").row("search-none")
        VStack(spacing: 0) {
            if searched && hits.isEmpty && !query.isEmpty {
                EmptyState(symbol: CoreIcons.symbol(none.icon), title: none.label, message: none.supporting ?? "")
                    .testID(none.id)
            } else {
                BottomFirstList {
                    ForEach(Array(hits.enumerated().reversed()), id: \.element.eventId) { _, hit in
                        HStack(spacing: 12) {
                            Avatar(name: hit.sender, media: nil, size: 40)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(hit.sender + "  \u{00B7}  " + hit.when).font(.caption).foregroundStyle(model.theme.muted)
                                Text(hit.body).lineLimit(3)
                            }
                        }
                        .testID("search-hit")
                    }
                }
                .listStyle(.insetGrouped)
            }
            // The search field is at the bottom, by the keyboard.
            if query.isEmpty {
                Text(hint.label).font(.footnote).foregroundStyle(model.theme.muted)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 16).padding(.vertical, 8)
                    .testID(hint.id)
            }
            HStack(spacing: 8) {
                Image(systemName: CoreIcons.symbol(none.icon)).foregroundStyle(model.theme.muted).padding(.leading, 14).accessibilityHidden(true)
                TextField(input.label, text: $query)
                    .submitLabel(.search)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .padding(.vertical, 12)
                    .testID(input.id)
            }
            .glassBackground(in: Capsule())
            .padding(.horizontal, 16).padding(.vertical, 8)
        }
        // The empty state, the hint and the results fade in and out as the search settles (#1029).
        .eases(searched && hits.isEmpty && !query.isEmpty)
        .eases(hits.map(\.eventId))
        .eases(query.isEmpty)
        // Searches as it is typed, a moment after the last key, as Android's does.
        .task(id: query) {
            guard !query.isEmpty else { hits = []; searched = false; return }
            searched = false
            try? await Task.sleep(for: .milliseconds(250))
            guard !Task.isCancelled else { return }
            hits = (try? await timeline?.search(query: query)) ?? []
            searched = true
        }
    }
}

private struct PinsList: View {
    @Environment(AppModel.self) private var model
    let roomId: String
    @State private var pins: [PinnedItem]?

    var body: some View {
        // The group, the empty state and the unpin button are the core's definition (#963, #996): the same empty state as Android's.
        let def = coreScreen("pins")
        let empty = def.part("pinned-empty").row("pinned-empty")
        let unpin = def.part("pinned-group").row("unpin")
        // The loading rows, the empty state and the pins swap by fading; a pin that is taken back goes by fading (#1029).
        Group {
        if let pins, pins.isEmpty {
            EmptyState(symbol: CoreIcons.symbol(empty.icon), title: empty.label, message: empty.supporting ?? "")
                .testID(empty.id)
                .task { await reload() }
        } else {
            BottomFirstList {
                if let pins {
                    PageSection(def.part("pinned-group").title) {
                        ForEach(Array(pins.enumerated().reversed()), id: \.element.eventId) { _, pin in
                            HStack(spacing: 12) {
                                Avatar(name: pin.sender ?? "", media: nil, size: 40)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(pin.body).lineLimit(4).testID("pinned-body")
                                    if let sender = pin.sender { Text(sender).font(.footnote).foregroundStyle(model.theme.muted) }
                                    if let when = pin.when { Text(when).font(.caption).foregroundStyle(model.theme.muted) }
                                }
                                Spacer(minLength: 0)
                                Button {
                                    Haptics.tap()
                                    Task { try? await model.morpheus.unpinMessage(roomIdOf: roomId, eventId: pin.eventId); await reload() }
                                } label: { Image(systemName: CoreIcons.symbol(unpin.icon)).frame(minWidth: 44, minHeight: 44) }
                                    .buttonStyle(.borderless).accessibilityLabel(unpin.label).testID("unpin-\(pin.eventId)")
                            }
                            .testID("pinned-item")
                        }
                    }
                } else {
                    // Skeleton rows in the real rows' shape, so nothing jumps when the pins arrive.
                    ForEach(0..<3, id: \.self) { _ in
                        RoundedRectangle(cornerRadius: 6).fill(model.theme.muted.opacity(0.2)).frame(height: 44)
                    }
                }
            }
            .listStyle(.insetGrouped)
            .task { await reload() }
        }
        }
        .eases(pins?.map(\.eventId))
    }

    private func reload() async { pins = (try? await model.morpheus.pinnedMessages(roomIdOf: roomId)) ?? [] }
}

/// Edit the room (Android's `EditPage`, opened from the room's menu): picture, name and topic.
struct RoomEditPage: View {
    @Environment(AppModel.self) private var model
    let roomId: String
    @State private var details: RoomDetails?
    @State private var name = ""
    @State private var topic = ""
    @State private var photos: [PhotosPickerItem] = []
    @State private var saved = false
    @State private var failure: String?

    var body: some View {
        BottomFirstList {
            PageSection {
                HStack(spacing: 12) {
                    Avatar(name: details?.name ?? name, media: details?.avatar, size: 56)
                    PhotosPicker(selection: $photos, maxSelectionCount: 1, matching: .images) { Text("Change picture") }
                }
                .frame(minHeight: 56)
                TextField("Name", text: $name).testID("room-name-field")
                TextField("Topic", text: $topic, axis: .vertical)
                Button { Task { await save() } } label: {
                    Label(saved ? "Saved" : "Save changes", systemImage: saved ? "checkmark" : "square.and.arrow.down")
                }
                if let failure { Text(failure).font(.footnote).foregroundStyle(model.theme.danger) }
            }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .background(model.theme.surface)
        .eases(failure)
        .eases(saved)
        .task {
            details = try? await model.morpheus.roomDetails(roomIdOf: roomId)
            name = details?.name ?? ""
            topic = details?.topic ?? ""
        }
        .onChange(of: photos) { _, items in
            guard let item = items.first else { return }
            Task {
                if let data = try? await item.loadTransferable(type: Data.self) {
                    try? await model.morpheus.setRoomPicture(roomIdOf: roomId, fileName: "picture.jpg", bytes: data)
                    details = try? await model.morpheus.roomDetails(roomIdOf: roomId)
                }
                photos = []
            }
        }
        .testID("room-edit")
    }

    private func save() async {
        do {
            try await model.morpheus.editRoom(roomIdOf: roomId, name: name, topic: topic)
            saved = true
            failure = nil
        } catch { failure = "\(error)" }
    }
}

/// A person to open a profile card for: from a message, a reaction row, a read receipt or the picture of a DM (#992).
struct ProfileTarget: Identifiable {
    let userId: String
    let name: String
    let avatar: MediaHandle?
    var id: String { userId }
}

/// Someone's profile card as a bottom sheet (Android's `ProfileSheet`, #431, #808), from the core's `profile-card` definition (#963) and for a user, not a
/// message: their picture, name and ID (a tap copies each), More, the role and status, the rooms you share, Message, the friend and ignore buttons, Mod view
/// and your private note; for yourself the name, the picture and the way to the account's settings. It opens at once with what is known; the card fills in
/// as it arrives.
struct ProfileCardSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let target: ProfileTarget
    let roomId: String?
    let openRoom: (String, String) -> Void
    @State private var card: ProfileCard?
    @State private var friend = false
    @State private var ignored = false
    @State private var note = ""
    @State private var noteLoaded = false
    @State private var ownName = ""
    @State private var photos: [PhotosPickerItem] = []
    @State private var moreOf: ProfileTarget?
    @State private var problem: String?

    private var mine: Bool { card?.isMe == true }

    private var flags: [String] {
        var out: [String] = []
        if mine { out.append("me") }
        if roomId != nil { out.append("room") }
        if friend { out.append("friend") }
        if ignored { out.append("ignored") }
        if noteLoaded && !mine { out.append("note") }
        return out
    }

    var body: some View {
        let def = coreScreen("profile-card", flags: flags)
        let name = card?.name ?? target.name
        // A native inset-grouped sheet, as a Contacts card is: the header on the system's background, then grouped sections of rows. The core says which
        // rows there are and their order, ids and words; how they look is the system's.
        List {
            header(def, name)
            if let card {
                if mine { own(def, card) }
                about(def, card)
                if !mine { actions(def) }
            } else {
                Section { ProgressView().frame(maxWidth: .infinity).testID("profile-skeleton") }.listRowBackground(Color.clear)
            }
            if let problem { Section { Text(problem).font(.footnote).foregroundStyle(model.theme.danger) } }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .background(model.theme.surface)
        // The card fills in as it arrives: the role, the status, the note and Save fade in, a problem fades in under the card (#1029).
        .eases(card != nil)
        .eases(card?.role)
        .eases(card?.status)
        .eases(problem)
        .eases(noteLoaded)
        .eases(!ownName.isEmpty && ownName != card?.name)
        // Your own card has the most rows (the name, the picture, the account): it opens tall enough to show its first group whole.
        .presentationDetents(mine ? [.large] : [.medium, .large])
        .presentationDragIndicator(.visible)
        .sheet(item: $moreOf) { person in
            MenuSheet(title: person.name, load: { try await model.morpheus.profileMoreRows(userId: person.userId) }, outcome: { outcome in
                if case let .openRoom(id) = outcome { dismiss(); openRoom(id, person.name) }
            })
        }
        .task { await load() }
        .onChange(of: photos) { _, items in setPicture(items) }
        .onDisappear { saveNote() }
        .accessibilityElement(children: .contain)
        .testID(def.id)
    }

    /// The picture over the name and the ID, centred as on a Contacts card; the role under them; More at the corner.
    private func header(_ def: ScreenDef, _ name: String) -> some View {
        Section {
            VStack(spacing: 4) {
                Avatar(name: name, media: card?.avatar ?? target.avatar, size: 88).testID(def.row("card-avatar").id)
                Button { copy(name) } label: { Text(name).font(.title2.bold()).foregroundStyle(model.theme.text) }
                    .buttonStyle(.plain).padding(.top, 8).testID(def.row("card-name").id)
                Button { copy(target.userId) } label: { Text(target.userId).font(.subheadline).foregroundStyle(model.theme.muted) }
                    .buttonStyle(.plain).testID(def.row("card-id").id)
                if let role = card?.role { Text(role).font(.subheadline.weight(.medium)).foregroundStyle(model.theme.accent).testID(def.row("card-role").id) }
            }
            .frame(maxWidth: .infinity)
            .overlay(alignment: .topTrailing) {
                if card != nil, !mine {
                    let more = def.row("card-more")
                    Button { Haptics.tap(); moreOf = target } label: { Image(systemName: CoreIcons.symbol(more.icon)).font(.title3).frame(width: 44, height: 44).contentShape(Rectangle()) }
                        .accessibilityLabel(more.label).testID(more.id)
                }
            }
        }
        .listRowBackground(Color.clear)
    }

    /// Your own card: the name to change in a labelled row, the picture, and the way to the account's settings.
    @ViewBuilder
    private func own(_ def: ScreenDef, _ card: ProfileCard) -> some View {
        let nameItem = def.row("card-own-name")
        let save = def.row("card-own-name-save")
        let picture = def.row("card-own-picture")
        let manage = def.row("card-manage-account")
        Section {
            LabeledContent(nameItem.label) {
                TextField(nameItem.label, text: $ownName).multilineTextAlignment(.trailing).testID(nameItem.id)
            }
            // Save comes with an edit, as in Contacts.
            if !ownName.isEmpty, ownName != card.name {
                Button(save.label) {
                    Haptics.tap()
                    Task { await run { try await model.morpheus.setOwnName(name: ownName) } }
                }
                .bold().testID(save.id)
            }
            PhotosPicker(selection: $photos, maxSelectionCount: 1, matching: .images) { Label(picture.label, systemImage: "photo") }
                .testID(picture.id)
            Button { Haptics.tap(); dismiss(); model.nav.push(.settingsPage("Account")) } label: {
                HStack {
                    Label(manage.label, systemImage: "person.crop.circle")
                    Spacer()
                    Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(model.theme.muted).accessibilityHidden(true)
                }
            }
            .testID(manage.id)
        }
        .listRowBackground(model.theme.raised)
    }

    /// The status, and the rooms you share under their heading.
    @ViewBuilder
    private func about(_ def: ScreenDef, _ card: ProfileCard) -> some View {
        if let status = card.status, !status.isEmpty {
            Section { Text(status).foregroundStyle(model.theme.text).testID(def.row("card-status").id) }
                .listRowBackground(model.theme.raised)
        }
        Section {
            Text(card.mutualRooms.joined(separator: ", ")).foregroundStyle(model.theme.text).testID(def.row("card-mutual-rooms").id)
        } header: {
            Text(card.mutualHeading).testID(def.row("card-mutual").id)
        }
        .listRowBackground(model.theme.raised)
    }

    /// Message, the friend and ignore rows, and your private note (Mod view is not on iPhone yet).
    @ViewBuilder
    private func actions(_ def: ScreenDef) -> some View {
        let message = def.row("card-message")
        let friendItem = def.row("card-friend")
        let ignore = def.row("card-ignore")
        Section {
            Button {
                Haptics.tap()
                Task {
                    if let id = try? await model.morpheus.startDm(typed: target.userId) { dismiss(); openRoom(id, target.name) }
                }
            } label: { Label(message.label, systemImage: "bubble.left") }
                .testID(message.id)
            Button {
                Haptics.tap()
                Task { await run { try await model.morpheus.setFriend(userId: target.userId, friend: !friend); friend.toggle() } }
            } label: { Label(friendItem.label, systemImage: friend ? "person.badge.minus" : "person.badge.plus") }
                .testID(friendItem.id)
            Button(role: ignored ? nil : .destructive) {
                Haptics.tap()
                Task { await run { try await model.morpheus.setIgnored(userId: target.userId, ignored: !ignored); ignored.toggle() } }
            } label: { Label(ignore.label, systemImage: "nosign") }
                .testID(ignore.id)
        }
        .listRowBackground(model.theme.raised)
        if noteLoaded, let noteItem = def.part("card-note").items.first {
            Section(noteItem.label) {
                TextField(noteItem.label, text: $note, prompt: Text(noteItem.supporting ?? ""), axis: .vertical).testID(noteItem.id)
            }
            .listRowBackground(model.theme.raised)
        }
    }

    private func copy(_ text: String) {
        UIPasteboard.general.string = text
        Haptics.tap()
    }

    private func run(_ work: () async throws -> Void) async {
        do { try await work(); problem = nil } catch { problem = "\(error)" }
    }

    private func load() async {
        card = try? await model.morpheus.profileCard(roomId: roomId, userId: target.userId)
        friend = card?.isFriend ?? false
        ownName = card?.name ?? ""
        ignored = ((try? await model.morpheus.ignoredPeople()) ?? []).contains(target.userId)
        if card?.isMe != true, let kept = try? await model.morpheus.noteOf(userId: target.userId) {
            note = kept
            noteLoaded = true
        }
    }

    private func saveNote() {
        guard noteLoaded else { return }
        let (id, text) = (target.userId, note)
        Task { try? await model.morpheus.setNote(userId: id, note: text) }
    }

    private func setPicture(_ items: [PhotosPickerItem]) {
        guard let item = items.first else { return }
        Task {
            if let data = try? await item.loadTransferable(type: Data.self) {
                await run { try await model.morpheus.setOwnPicture(fileName: "picture.jpg", bytes: data) }
                card = try? await model.morpheus.profileCard(roomId: roomId, userId: target.userId)
            }
            photos = []
        }
    }
}
