import SwiftUI

/// What the room's menu can open.
enum RoomSheet: String, Identifiable {
    case info, search, pins
    var id: String { rawValue }
}

/// The room's Info, Search and Pins as sheets with detents, each on an inset-grouped list resting at the bottom.
struct RoomSheetView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let sheet: RoomSheet
    let roomId: String
    let title: String
    let timeline: RoomTimeline?

    var body: some View {
        NavigationStack {
            Group {
                switch sheet {
                case .info: InfoList(roomId: roomId, timeline: timeline)
                case .search: SearchList(timeline: timeline)
                case .pins: PinsList(roomId: roomId)
                }
            }
            .scrollContentBackground(.hidden)
            .background(model.theme.surface)
            .navigationTitle(heading)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() }.accessibilityIdentifier("sheet-done") } }
        }
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .accessibilityIdentifier("sheet-\(sheet.rawValue)")
    }

    private var heading: String {
        switch sheet {
        case .info: title
        case .search: "Search"
        case .pins: "Pinned"
        }
    }
}

private struct InfoList: View {
    @Environment(AppModel.self) private var model
    let roomId: String
    let timeline: RoomTimeline?
    @State private var details: RoomDetails?
    @State private var members: [MemberRow]?

    var body: some View {
        List {
            // The people come last in the list, so they are nearest the thumb with the room's name above them.
            if let details {
                Section {
                    HStack(spacing: 12) {
                        Avatar(name: details.name, media: details.avatar, size: 56)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(details.name).font(.headline)
                            if !details.topic.isEmpty { Text(details.topic).font(.footnote).foregroundStyle(model.theme.muted) }
                        }
                    }
                    .frame(minHeight: 56)
                }
                .listRowBackground(model.theme.raised)
            }
            if let members {
                Section("Members") {
                    ForEach(Array(members.enumerated()), id: \.offset) { _, row in
                        switch row {
                        case let .heading(title):
                            Text(title).font(.footnote.bold()).foregroundStyle(model.theme.muted)
                        case let .member(member):
                            HStack(spacing: 12) {
                                Avatar(name: member.name, media: member.avatar, size: 32)
                                Text(member.name)
                                Spacer()
                                if member.role != "Member" { Text(member.role).font(.footnote).foregroundStyle(model.theme.muted) }
                            }
                        }
                    }
                }
                .listRowBackground(model.theme.raised)
            }
        }
        .listStyle(.insetGrouped)
        .defaultScrollAnchor(.bottom)
        .task {
            details = try? await model.morpheus.roomDetails(roomIdOf: roomId)
            members = try? await timeline?.members()
        }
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
            .glass(in: Capsule(), interactive: true)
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
        .task { pins = (try? await model.morpheus.pinnedMessages(roomIdOf: roomId)) ?? [] }
    }
}
