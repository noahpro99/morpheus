import SwiftUI

// Screens defined once in the Rust core (#963, crates/view-model/src/screens.rs): which sections a screen has, their order, titles, notes and each row's
// id, label, icon, kind and supporting line. The Android app draws the same definition with Material 3; iOS draws it with native SwiftUI lists, so the two
// cannot drift apart in structure. The core lists a bottom-first screen from the lowest up; `NativeBottomList` and `NativeSection` take their content
// top to bottom (and flip it), so a page declares `topDown`.

extension ScreenDef {
    /// The sections from the top of the page down.
    var topDown: [ScreenSection] { sections.reversed() }

    /// A section by its id (the tag its Android group has).
    func part(_ id: String) -> ScreenSection { sections.first { $0.id == id } ?? sections[0] }
}

extension ScreenSection {
    /// The rows from the top of the section down.
    var topDown: [ScreenItem] { items.reversed() }

    func row(_ id: String) -> ScreenItem { items.first { $0.id == id } ?? items[0] }
}

/// A core screen by its id (`settings:Appearance`) with the facts only the app knows its structure depends on (`screen` in the ffi).
func coreScreen(_ id: String, flags: [String] = []) -> ScreenDef {
    guard let found = screen(id: id, flags: flags) else { fatalError("no core screen \(id)") }
    return found
}

enum CoreIcons {
    private static let symbols: [ScreenIcon: String] = [
        .user: "person.crop.circle", .person: "person.crop.circle", .shield: "lock.shield", .bell: "bell", .palette: "paintpalette", .mic: "mic",
        .eyeOff: "eye.slash", .link: "link", .help: "questionmark.circle", .logout: "rectangle.portrait.and.arrow.right", .switchAccount: "person.2",
        .refresh: "arrow.triangle.2.circlepath", .rocket: "paperplane", .settings: "gearshape", .phone: "phone", .search: "magnifyingglass",
        .pin: "pin", .info: "info.circle", .lock: "lock", .lockOpen: "lock.open", .zoom: "arrow.up.left.and.arrow.down.right", .add: "plus",
        .remove: "minus", .copy: "doc.on.doc", .forum: "bubble.left.and.bubble.right", .star: "star", .heart: "heart", .bug: "ladybug",
        .forward: "square.and.arrow.up", .login: "qrcode.viewfinder", .manageAccounts: "person.crop.circle.badge.checkmark", .image: "photo",
        .delete: "trash", .edit: "pencil", .mood: "face.smiling", .video: "video", .videoOff: "video.slash", .micOff: "mic.slash", .key: "key",
        .verified: "checkmark.shield", .devices: "laptopcomputer.and.iphone",
        .folder: "folder", .noEncryption: "lock.open", .pinOff: "pin.slash", .send: "arrow.up", .more: "ellipsis", .headphones: "headphones", .screenShare: "rectangle.on.rectangle", .volumeUp: "speaker.wave.2", .callEnd: "phone.down", .personAdd: "person.badge.plus", .chat: "bubble.left",
    ]

    /// The core's semantic icon as an SF Symbol.
    static func symbol(_ icon: ScreenIcon?) -> String {
        icon.flatMap { symbols[$0] } ?? "circle"
    }
}

/// A switch the core defines: its label with the supporting line under it, the id as the accessibility identifier.
struct CoreToggle: View {
    @Environment(AppModel.self) private var model
    let item: ScreenItem
    @Binding var isOn: Bool

    var body: some View {
        Toggle(isOn: $isOn) {
            VStack(alignment: .leading, spacing: 2) {
                Text(item.label)
                if let supporting = item.supporting { Text(supporting).font(.footnote).foregroundStyle(model.theme.muted) }
            }
        }
        .testID(item.id)
    }
}

/// A row the core defines, as a button: its icon, label and supporting line, and a chevron when it opens a page. `label` replaces the core's (a row whose
/// words are the app's, like the update notice).
struct CoreRow: View {
    @Environment(AppModel.self) private var model
    let item: ScreenItem
    var label: String?
    var supporting: String?
    let action: () -> Void

    var body: some View {
        Button {
            Haptics.tap()
            action()
        } label: {
            HStack(spacing: 12) {
                Image(systemName: CoreIcons.symbol(item.icon)).frame(width: 24)
                    .foregroundStyle(item.kind == .destructive ? model.theme.danger : model.theme.accent).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(label ?? item.label).foregroundStyle(item.kind == .destructive ? model.theme.danger : model.theme.text)
                    if let supporting = supporting ?? item.supporting { Text(supporting).font(.footnote).foregroundStyle(model.theme.muted) }
                }
                Spacer(minLength: 0)
                if item.kind == .navigation {
                    Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(model.theme.muted).accessibilityHidden(true)
                }
            }
            .eases(supporting ?? item.supporting)
            .contentShape(Rectangle())
        }
        .testID(item.id)
    }
}

extension ScreenDef {
    /// An item anywhere on the screen by its id (a sheet whose sections are few and whose ids are unique).
    func row(_ id: String) -> ScreenItem {
        guard let found = sections.lazy.flatMap(\.items).first(where: { $0.id == id }) else { fatalError("no item \(id) on \(self.id)") }
        return found
    }
}
