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
        .accessibilityIdentifier("sheet-\(sheet.rawValue)")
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
                        Text(files.label).foregroundStyle(model.theme.muted).accessibilityIdentifier(files.id)
                    }
                case "info-leave":
                    PageSection {
                        let row = section.row("leave-room")
                        Button(role: .destructive) { leave() } label: {
                            Label(sure ? (row.confirm ?? row.label) : row.label, systemImage: CoreIcons.symbol(row.icon))
                        }
                        .accessibilityIdentifier(row.id)
                    }
                case "info-header":
                    PageSection {
                        ForEach(section.topDown, id: \.id) { row in
                            if row.id == "info-header-row" {
                                HStack(spacing: 12) {
                                    Avatar(name: details?.name ?? "", media: details?.avatar, size: 56)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(details?.name ?? " ").font(.headline).accessibilityIdentifier("info-name")
                                        if let topic = details?.topic, !topic.isEmpty { Text(topic).font(.footnote).foregroundStyle(model.theme.muted).accessibilityIdentifier("info-topic") }
                                    }
                                }
                                .frame(minHeight: 56)
                                .accessibilityIdentifier(row.id)
                            } else if row.id == "info-encryption-row" {
                                Label(row.label, systemImage: CoreIcons.symbol(row.icon))
                                    .font(.footnote).foregroundStyle(model.theme.muted).accessibilityIdentifier(row.id)
                            }
                        }
                    }
                default: EmptyView()
                }
            }
        }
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
                                .accessibilityIdentifier("member-role-\(member.name)")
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
                .listStyle(.insetGrouped)
                .scrollContentBackground(.hidden)
                HStack(spacing: 8) {
                    Image(systemName: "at").foregroundStyle(model.theme.muted).padding(.leading, 14).accessibilityHidden(true)
                    TextField("Username or @user:server", text: $typed)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                        .submitLabel(.send)
                        .onSubmit { Task { await invite(typed) } }
                        .padding(.vertical, 12)
                        .accessibilityIdentifier("invite-field")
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
        .accessibilityIdentifier("invite-sheet")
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
                    .accessibilityIdentifier(none.id)
            } else {
                BottomFirstList {
                    ForEach(Array(hits.enumerated().reversed()), id: \.offset) { _, hit in
                        HStack(spacing: 12) {
                            Avatar(name: hit.sender, media: nil, size: 40)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(hit.sender + "  \u{00B7}  " + hit.when).font(.caption).foregroundStyle(model.theme.muted)
                                Text(hit.body).lineLimit(3)
                            }
                        }
                        .accessibilityIdentifier("search-hit")
                    }
                }
                .listStyle(.insetGrouped)
            }
            // The search field is at the bottom, by the keyboard.
            if query.isEmpty {
                Text(hint.label).font(.footnote).foregroundStyle(model.theme.muted)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 16).padding(.vertical, 8)
                    .accessibilityIdentifier(hint.id)
            }
            HStack(spacing: 8) {
                Image(systemName: CoreIcons.symbol(none.icon)).foregroundStyle(model.theme.muted).padding(.leading, 14).accessibilityHidden(true)
                TextField(input.label, text: $query)
                    .submitLabel(.search)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .padding(.vertical, 12)
                    .accessibilityIdentifier(input.id)
            }
            .glassBackground(in: Capsule())
            .padding(.horizontal, 16).padding(.vertical, 8)
        }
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
        if let pins, pins.isEmpty {
            EmptyState(symbol: CoreIcons.symbol(empty.icon), title: empty.label, message: empty.supporting ?? "")
                .accessibilityIdentifier(empty.id)
                .task { await reload() }
        } else {
            BottomFirstList {
                if let pins {
                    PageSection(def.part("pinned-group").title) {
                        ForEach(Array(pins.enumerated().reversed()), id: \.offset) { _, pin in
                            HStack(spacing: 12) {
                                Avatar(name: pin.sender ?? "", media: nil, size: 40)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(pin.body).lineLimit(4).accessibilityIdentifier("pinned-body")
                                    if let sender = pin.sender { Text(sender).font(.footnote).foregroundStyle(model.theme.muted) }
                                    if let when = pin.when { Text(when).font(.caption).foregroundStyle(model.theme.muted) }
                                }
                                Spacer(minLength: 0)
                                Button {
                                    Haptics.tap()
                                    Task { try? await model.morpheus.unpinMessage(roomIdOf: roomId, eventId: pin.eventId); await reload() }
                                } label: { Image(systemName: CoreIcons.symbol(unpin.icon)).frame(minWidth: 44, minHeight: 44) }
                                    .buttonStyle(.borderless).accessibilityLabel(unpin.label).accessibilityIdentifier("unpin-\(pin.eventId)")
                            }
                            .accessibilityIdentifier("pinned-item")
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
                TextField("Name", text: $name).accessibilityIdentifier("room-name-field")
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
        .accessibilityIdentifier("room-edit")
    }

    private func save() async {
        do {
            try await model.morpheus.editRoom(roomIdOf: roomId, name: name, topic: topic)
            saved = true
            failure = nil
        } catch { failure = "\(error)" }
    }
}

/// Someone's profile card as a bottom sheet (Android's `ProfileSheet`, #431): their picture, name, role and status, the rooms you share, and the
/// message button. It opens at once with what is known; the card fills in as it arrives.
struct ProfileCardSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let message: MessageItem
    let timeline: RoomTimeline?
    let openRoom: (String, String) -> Void
    @State private var card: ProfileCard?

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 12) {
                Avatar(name: card?.name ?? message.senderName, media: card?.avatar ?? message.senderAvatar, size: 56)
                VStack(alignment: .leading, spacing: 2) {
                    Text(card?.name ?? message.senderName).font(.title3.bold()).foregroundStyle(model.theme.text)
                    Text(message.senderId).font(.footnote).foregroundStyle(model.theme.muted)
                    if let role = card?.role { Text(role).font(.footnote.bold()).foregroundStyle(model.theme.accent) }
                }
                Spacer(minLength: 0)
            }
            if let status = card?.status, !status.isEmpty { Text(status).font(.subheadline).foregroundStyle(model.theme.text) }
            if let card, !card.mutualRooms.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text(card.mutualHeading).font(.footnote.bold()).foregroundStyle(model.theme.muted)
                    Text(card.mutualRooms.joined(separator: ", ")).font(.subheadline).foregroundStyle(model.theme.text)
                }
            }
            if card?.isMe != true {
                Button {
                    Haptics.tap()
                    Task {
                        if let id = try? await model.morpheus.startDm(typed: message.senderId) {
                            dismiss()
                            openRoom(id, message.senderName)
                        }
                    }
                } label: {
                    Label("Message", systemImage: "bubble.left").font(.body.bold()).frame(maxWidth: .infinity, minHeight: 48)
                        .foregroundStyle(model.theme.onAccentSolid).background(model.theme.accentSolid, in: Capsule())
                }
                .accessibilityIdentifier("profile-message")
            }
        }
        .padding(.horizontal, 16).padding(.top, 24).padding(.bottom, 16)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .background(model.theme.surface)
        .presentationDetents([.medium])
        .presentationDragIndicator(.visible)
        .task { card = try? await timeline?.profile(userId: message.senderId) }
        .accessibilityIdentifier("profile-card")
    }
}
