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
    @Environment(AppModel.self) private var model
    let roomId: String
    let timeline: RoomTimeline?
    @State private var details: RoomDetails?
    @State private var members: [MemberRow]?
    @State private var mode = "all"
    @State private var sure = false
    @State private var encrypted = false

    var body: some View {
        List {
            if let members {
                ForEach(Array(memberSections(members).enumerated()), id: \.offset) { _, section in
                    Section(section.title) {
                        ForEach(section.members, id: \.userId) { member in
                            HStack(spacing: 12) {
                                Avatar(name: member.name, media: member.avatar, size: 36)
                                Text(member.name).foregroundStyle(model.theme.text)
                                Spacer()
                                if member.role != "Member" { Text(member.role).font(.footnote).foregroundStyle(model.theme.muted) }
                            }
                            .frame(minHeight: 48)
                        }
                    }
                    .listRowBackground(model.theme.raised)
                }
            } else {
                Section("Members") {
                    ForEach(0..<3, id: \.self) { _ in
                        RoundedRectangle(cornerRadius: 6).fill(model.theme.muted.opacity(0.2)).frame(height: 36)
                    }
                }
                .listRowBackground(model.theme.raised)
            }
            Section("Notifications") {
                Picker("Notify me", selection: $mode) {
                    Text("All messages").tag("all")
                    Text("Mentions only").tag("mentions")
                    Text("Mute").tag("mute")
                }
                .onChange(of: mode) { _, now in Task { try? await timeline?.setNotifyMode(mode: now) } }
            }
            .listRowBackground(model.theme.raised)
            Section("Files") {
                Text("Files shared in this room are in the chat.").foregroundStyle(model.theme.muted)
            }
            .listRowBackground(model.theme.raised)
            Section {
                Button(role: .destructive) { leave() } label: {
                    Label(sure ? "Tap again to leave" : "Leave room", systemImage: "rectangle.portrait.and.arrow.right")
                }
                .accessibilityIdentifier("leave-room")
            }
            .listRowBackground(model.theme.raised)
            Section {
                HStack(spacing: 12) {
                    Avatar(name: details?.name ?? "", media: details?.avatar, size: 56)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(details?.name ?? " ").font(.headline)
                        if let topic = details?.topic, !topic.isEmpty { Text(topic).font(.footnote).foregroundStyle(model.theme.muted) }
                    }
                }
                .frame(minHeight: 56)
                Label(encrypted ? "End-to-end encrypted" : "Not encrypted", systemImage: encrypted ? "lock" : "lock.open")
                    .font(.footnote).foregroundStyle(model.theme.muted)
            }
            .listRowBackground(model.theme.raised)
        }
        .listStyle(.insetGrouped)
        .defaultScrollAnchor(.bottom)
        .pullDownRoom()
        .task {
            details = try? await model.morpheus.roomDetails(roomIdOf: roomId)
            mode = (try? await timeline?.notifyMode()) ?? "all"
            members = try? await timeline?.members()
            encrypted = (model.sidebar?.scopes ?? []).flatMap { $0.sections.flatMap(\.rooms) }.first { $0.id == roomId }?.isEncrypted ?? false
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
            model.nav.stack.removeAll()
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
                List {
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
                        .listRowBackground(model.theme.raised)
                    }
                }
                .listStyle(.insetGrouped)
                .scrollContentBackground(.hidden)
                .defaultScrollAnchor(.bottom)
                .pullDownRoom()
                HStack(spacing: 8) {
                    Image(systemName: "at").foregroundStyle(model.theme.muted).padding(.leading, 14).accessibilityHidden(true)
                    TextField("Username or @user:server", text: $typed)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                        .submitLabel(.send)
                        .onSubmit { Task { await invite(typed) } }
                        .padding(.vertical, 12)
                        .accessibilityIdentifier("invite-field")
                }
                .glass(in: Capsule())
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
        VStack(spacing: 0) {
            List {
                ForEach(Array(hits.enumerated().reversed()), id: \.offset) { _, hit in
                    VStack(alignment: .leading, spacing: 2) {
                        HStack {
                            Text(hit.sender).font(.subheadline.bold()).foregroundStyle(model.theme.accent)
                            Text(hit.when).font(.caption).foregroundStyle(model.theme.muted)
                        }
                        Text(hit.body).lineLimit(3)
                    }
                    .listRowBackground(model.theme.raised)
                }
                if searched && hits.isEmpty {
                    Text("Nothing found").foregroundStyle(model.theme.muted).listRowBackground(Color.clear)
                }
            }
            .listStyle(.insetGrouped)
            .defaultScrollAnchor(.bottom)
            .pullDownRoom()
            // The search field is at the bottom, by the keyboard.
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(model.theme.muted).padding(.leading, 14).accessibilityHidden(true)
                TextField("Search this room", text: $query)
                    .submitLabel(.search)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .onSubmit { Task { await run() } }
                    .padding(.vertical, 12)
                    .accessibilityIdentifier("room-search")
            }
            .glass(in: Capsule())
            .padding(.horizontal, 16).padding(.vertical, 8)
        }
    }

    private func run() async {
        hits = (try? await timeline?.search(query: query)) ?? []
        searched = true
    }
}

private struct PinsList: View {
    @Environment(AppModel.self) private var model
    let roomId: String
    @State private var pins: [PinnedItem]?

    var body: some View {
        List {
            if let pins {
                if pins.isEmpty {
                    ContentUnavailableView("No pinned messages", systemImage: "pin")
                        .listRowBackground(Color.clear)
                }
                ForEach(Array(pins.enumerated().reversed()), id: \.offset) { _, pin in
                    VStack(alignment: .leading, spacing: 2) {
                        HStack {
                            if let sender = pin.sender { Text(sender).font(.subheadline.bold()).foregroundStyle(model.theme.accent) }
                            if let when = pin.when { Text(when).font(.caption).foregroundStyle(model.theme.muted) }
                        }
                        Text(pin.body).lineLimit(4)
                    }
                    .listRowBackground(model.theme.raised)
                }
            } else {
                // Skeleton rows in the real rows' shape, so nothing jumps when the pins arrive.
                ForEach(0..<3, id: \.self) { _ in
                    RoundedRectangle(cornerRadius: 6).fill(model.theme.muted.opacity(0.2)).frame(height: 44)
                        .listRowBackground(model.theme.raised)
                }
            }
        }
        .listStyle(.insetGrouped)
        .defaultScrollAnchor(.bottom)
        .pullDownRoom()
        .task { pins = (try? await model.morpheus.pinnedMessages(roomIdOf: roomId)) ?? [] }
    }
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
        List {
            Section {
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
            .listRowBackground(model.theme.raised)
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .defaultScrollAnchor(.bottom)
        .pullDownRoom()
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
