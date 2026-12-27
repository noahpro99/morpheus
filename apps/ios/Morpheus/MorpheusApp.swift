import SwiftUI

@main
struct MorpheusApp: App {
    @State private var model = AppModel()

    init() {
        callSetCameraDriver(driver: CameraFeed.shared)
        Notifier.shared.install()
        Marks.startHeartbeat()
        SymbolWarmup.start()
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
    @Environment(\.scenePhase) private var scenePhase
    var body: some View {
        Group {
            switch model.phase {
            case .launching:
                ProgressView().testID("launching")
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
        .onAppear { Notifier.shared.onOpen = { [weak model] in model?.openRoomFromNotice() } }
        .onChange(of: scenePhase) { _, now in model.appMoved(active: now == .active) }
        // The look is the core's theme (Dark until one is picked), never the system's light or dark: the system's own chrome follows it.
        .preferredColorScheme(model.themeIsLight ? .light : .dark)
    }
}
