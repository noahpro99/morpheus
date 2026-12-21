import SwiftUI

/// The shield on a message from a session nobody verified (#409, Android's `MessageShield`): grey for a weak reason, red for a real problem; a tap opens
/// the sheet that explains it (#866). It stands in the row's last column, 16 pt wide, level with the first line.
struct MessageShield: View {
    @Environment(AppModel.self) private var model
    let shield: ShieldItem
    let open: () -> Void

    var body: some View {
        Button { Haptics.tap(); open() } label: {
            Image(systemName: "shield").font(.system(size: 14)).foregroundStyle(shield.red ? model.theme.danger : model.theme.muted)
                .frame(width: 16, height: 16).accessibilityHidden(true)
        }
        .buttonStyle(.plain)
        .padding(.top, 2)
        .accessibilityLabel(shield.reason)
        .accessibilityValue(shield.red ? "red" : "grey")
        .accessibilityIdentifier("msg-shield")
    }
}

/// The sheet a tap on a message's shield opens (Android's `ShieldSheet`, #866): who sent it, from which session, why it is flagged, and what can be
/// done: a tap on the sender opens their profile, Learn more the Security page.
struct ShieldSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let message: MessageItem
    let shield: ShieldItem
    let profile: () -> Void
    let learnMore: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Image(systemName: "shield").foregroundStyle(shield.red ? model.theme.danger : model.theme.muted).accessibilityHidden(true)
                Text("Why the shield?").font(.headline).accessibilityIdentifier("shield-sheet-title")
            }
            Button { dismiss(); profile() } label: {
                HStack(spacing: 16) {
                    Avatar(name: message.senderName, media: message.senderAvatar, size: 40)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(message.senderName).foregroundStyle(model.theme.text).accessibilityIdentifier("shield-sheet-sender")
                        Text(message.senderId).font(.subheadline).foregroundStyle(model.theme.muted)
                    }
                    Spacer(minLength: 0)
                }
                .frame(minHeight: 56)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("shield-sheet-who")
            if let device = shield.device {
                HStack(spacing: 8) {
                    Text("Device").font(.subheadline).foregroundStyle(model.theme.muted)
                    Text(device).font(.subheadline).accessibilityIdentifier("shield-sheet-device")
                }
            }
            Text(shield.reason).accessibilityIdentifier("shield-sheet-reason")
            HStack(spacing: 8) {
                Button("Learn more") { dismiss(); learnMore() }.accessibilityIdentifier("shield-sheet-learn")
                Button("Close") { dismiss() }.accessibilityIdentifier("shield-sheet-close")
            }
            .buttonStyle(.bordered)
        }
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .leading)
        .presentationDetents([.medium])
        .presentationBackground(model.theme.surface)
    }
}
