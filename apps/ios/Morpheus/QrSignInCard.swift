import SwiftUI

final class QrBridge: QrSignInListener, @unchecked Sendable {
    let handler: @Sendable (QrSignInState) -> Void
    init(_ handler: @escaping @Sendable (QrSignInState) -> Void) { self.handler = handler }
    func onState(state: QrSignInState) { handler(state) }
}

extension AppModel {
    /// Starts (again) the QR sign-in at `homeserver`; another device that is signed in scans the code (Android's `startQrSignIn`, #818).
    func startQrSignIn(_ homeserver: String) {
        qrTask?.cancel()
        qrState = nil
        let server = homeserver.trimmingCharacters(in: .whitespaces)
        guard !server.isEmpty else { return }
        qrTask = Task {
            do {
                let bridge = QrBridge { [weak self] state in Task { @MainActor in self?.qrState = state } }
                let account = try await morpheus.qrSignIn(homeserver: server, listener: bridge)
                finishSignIn(account)
            } catch is CancellationError {
                return
            } catch {
                // A server without OAuth cannot do it: the card says so, and the form stays as it is.
                if Task.isCancelled { return }
                if case .unavailable? = qrState { return }
                qrState = .unavailable(reason: AppModel.sentence(error))
            }
        }
    }

    func stopQrSignIn() {
        qrTask?.cancel()
        qrTask = nil
        qrState = nil
    }
}

/// Sign in with a QR code (Android's `QrSignInSection`, #818, #745): the code another signed-in device scans, a place for the check code it then shows,
/// and where the server cannot do it a note instead. The card is one size whatever it holds, so nothing moves when the server answers.
struct QrSignInCard: View {
    @Environment(AppModel.self) private var model
    @State private var checkCode = ""
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        VStack(spacing: 8) {
            ZStack {
                RoundedRectangle(cornerRadius: 12, style: .continuous).fill(model.theme.raised)
                content.padding(12)
            }
            // One size whatever it holds, so nothing moves when the server answers; at the accessibility text sizes it grows with its words (a fixed card let them run over the fields above).
            .frame(width: 220, height: textSize.isAccessibilitySize ? nil : 220)
            .frame(minHeight: 220)
            .eases(stateKey)
            .accessibilityElement(children: .contain)
            .testID("qr-card")
            if case .unavailable? = model.qrState {} else {
                Label("Scan with a device that is signed in", systemImage: "qrcode").font(.footnote).foregroundStyle(model.theme.muted)
                    .testID("qr-caption")
            }
        }
        .frame(maxWidth: .infinity)
    }

    /// Which of the card's states it is in; the card cross-fades between them (#1029).
    private var stateKey: String {
        switch model.qrState {
        case nil: "loading"
        case .ready?: "ready"
        case .unavailable?: "unavailable"
        case .checkCodeNeeded?: "check"
        case .connecting?: "connecting"
        case .done?: "done"
        }
    }

    @ViewBuilder
    private var content: some View {
        switch model.qrState {
        case nil:
            RoundedRectangle(cornerRadius: 8, style: .continuous).fill(model.theme.muted.opacity(0.15)).aspectRatio(1, contentMode: .fit).testID("qr-loading")
        case let .ready(width, dark, _):
            QrCode(width: Int(width), dark: dark).aspectRatio(1, contentMode: .fit).testID("qr-code")
        case let .unavailable(reason):
            Label("QR sign-in is not available on this server", systemImage: "qrcode").font(.subheadline).foregroundStyle(model.theme.muted)
                .multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true).accessibilityValue(reason).testID("qr-unavailable")
        case .checkCodeNeeded:
            VStack(spacing: 8) {
                Text("Type the code the other device shows").font(.subheadline).multilineTextAlignment(.center)
                    .testID("qr-check-code-prompt")
                TextField("", text: $checkCode).keyboardType(.numberPad).multilineTextAlignment(.center).textFieldStyle(.roundedBorder).frame(maxWidth: 120)
                    .onChange(of: checkCode) { _, typed in
                        let digits = String(typed.filter(\.isNumber).prefix(2))
                        if digits != typed { checkCode = digits }
                        if digits.count == 2 { _ = model.morpheus.qrSignInCheckCode(code: digits) }
                    }
                    .testID("qr-check-code-entry")
            }
        case let .connecting(code):
            Text(code.isEmpty ? "Signing in…" : "Confirm code on your other device: \(code)").font(.subheadline).multilineTextAlignment(.center)
                .testID("qr-connecting")
        case .done:
            Text("Signing in…").font(.subheadline).testID("qr-connecting")
        }
    }
}

/// The code's modules, row by row: dark on light whatever the theme, so a camera reads it.
private struct QrCode: View {
    let width: Int
    let dark: [Bool]

    var body: some View {
        Canvas { context, size in
            let cell = size.width / CGFloat(width)
            context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(.white))
            for index in dark.indices where dark[index] {
                let rect = CGRect(x: CGFloat(index % width) * cell, y: CGFloat(index / width) * cell, width: cell + 0.5, height: cell + 0.5)
                context.fill(Path(rect), with: .color(.black))
            }
        }
        .accessibilityLabel("QR code")
    }
}
