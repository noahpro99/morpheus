import SwiftUI

@main
struct MorpheusApp: App {
    @State private var model = AppModel()

    init() {
        callSetCameraDriver(driver: CameraFeed.shared)
        #if DEBUG
        MorpheusTestBridge.shared.start()
        #endif
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(model)
        }
    }
}

struct RootView: View {
    @Environment(AppModel.self) private var model
    var body: some View {
        Group {
            switch model.phase {
            case .launching:
                ProgressView().accessibilityIdentifier("launching")
            case .signedOut:
                SignInView()
            case .signedIn:
                AppShell()
                    .fullScreenCover(isPresented: Bindable(model).addingAccount) {
                        SignInView(onCancel: { model.addingAccount = false })
                    }
            }
        }
        .background(model.theme.background)
        .tint(model.theme.accent)
        .task { await model.start() }
        // The look is the core's theme (Dark until one is picked), never the system's light or dark: the system's own chrome follows it.
        .preferredColorScheme(model.themeIsLight ? .light : .dark)
    }
}
