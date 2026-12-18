import SwiftUI

/// Where the app can be taken over the lists: a room, a thread, Settings and its pages, a form. Pages are full screens that slide in from
/// the right and are swiped away with the finger from anywhere on them, as Android's pushed screens are (`SwipeBack`).
enum Route: Hashable {
    case room(id: String, name: String)
    case thread(roomId: String, root: String, name: String)
    case settings
    case settingsPage(String)
    case verify
    case new(NewKind)
    case inbox
    case onboarding
    case roomPage(kind: String, roomId: String)
}

@Observable
@MainActor
final class Navigator {
    var stack: [Route] = []
    /// The call on screen, full screen over everything.
    var calling: CallTarget?

    func push(_ route: Route) {
        withAnimation(Motion.slide) { stack.append(route) }
    }

    /// The page has already left the screen (a swipe took it): no animation of its own.
    func popGone() {
        var transaction = Transaction()
        transaction.disablesAnimations = true
        withTransaction(transaction) { if !stack.isEmpty { stack.removeLast() } }
    }

    func pop() {
        withAnimation(Motion.slide) { if !stack.isEmpty { stack.removeLast() } }
    }
}

/// Android's motion tokens (M3.kt): a slide is 300 ms on the emphasized curve; a release lasts as long as the rest of the distance takes at
/// the speed of the finger, between 200 and 300 ms.
enum Motion {
    static let slide = Animation.timingCurve(0.2, 0, 0, 1, duration: 0.3)

    static func release(remaining: CGFloat, velocity: CGFloat) -> Animation {
        guard velocity > 0, remaining > 0 else { return slide }
        return .timingCurve(0.2, 0, 0, 1, duration: min(0.3, max(0.2, Double(remaining / velocity))))
    }
}

/// One horizontal drag kept the way Android keeps it (`SwipeDrag`): its distance and side from the core's rule (the touch lock and the
/// reversal), and what it does when the finger lifts from the core's distance and speed thresholds (`swipe_commits_with_velocity`).
struct SwipeTotals {
    private(set) var total: CGFloat = 0
    private var lock: Float = 0
    private var last: CGFloat = 0

    mutating func start(from: CGFloat = 0) {
        total = from
        lock = 0
        last = 0
    }

    /// The finger is now `translation` from where it began: the distance the pane has been taken.
    mutating func move(to translation: CGFloat) -> CGFloat {
        let amount = Float(translation - last)
        last = translation
        lock = swipeDragLock(lock: lock, amount: amount)
        total = CGFloat(swipeDragTotal(total: Float(total), amount: amount, lock: lock))
        return total
    }

    func commits(velocity: CGFloat, width: CGFloat) -> Bool {
        swipeCommitsWithVelocity(distance: Float(total), velocity: Float(velocity), width: Float(width))
    }
}

/// A pushed screen: it slides in from the right, follows the finger sideways from anywhere on it (the centre too), and a drag that goes
/// through by its length or its speed (the core's rule, the one Android uses) slides it away and goes back. The page under it shows as it moves.
struct SwipePage<Content: View>: View {
    @Environment(AppModel.self) private var model
    let back: () -> Void
    @ViewBuilder let content: Content
    @State private var offset: CGFloat = 0
    @State private var totals = SwipeTotals()
    @State private var dragging = false
    @State private var leaving = false

    var body: some View {
        GeometryReader { proxy in
            let width = proxy.size.width
            content
                .frame(width: width, height: proxy.size.height)
                .background(model.theme.surface)
                .offset(x: offset)
                .simultaneousGesture(DragGesture(minimumDistance: 10)
                    .onChanged { value in
                        guard !leaving else { return }
                        if !dragging {
                            // Only a mostly sideways drag is the page's; a vertical one scrolls what is under the finger.
                            guard abs(value.translation.width) > abs(value.translation.height) else { return }
                            dragging = true
                            totals.start(from: offset)
                        }
                        offset = totals.move(to: value.translation.width)
                    }
                    .onEnded { value in
                        guard dragging else { return }
                        dragging = false
                        let velocity = abs(value.velocity.width)
                        if totals.commits(velocity: value.velocity.width, width: width) {
                            Haptics.tap()
                            leaving = true
                            let target: CGFloat = totals.total >= 0 ? width : -width
                            withAnimation(Motion.release(remaining: abs(target - offset), velocity: velocity)) { offset = target } completion: {
                                back()
                            }
                        } else {
                            withAnimation(Motion.release(remaining: abs(offset), velocity: velocity)) { offset = 0 }
                        }
                    })
        }
        .transition(.move(edge: .trailing))
    }
}

/// The signed-in app: the lists, and over them the pages pushed so far, each swiped away to the one under it.
struct AppShell: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        ZStack {
            ListsView()
            ForEach(Array(model.nav.stack.enumerated()), id: \.offset) { index, route in
                destination(route).swipePage(back: { model.nav.popGone() })
                    .zIndex(Double(index + 1))
            }
        }
        .background(model.theme.surface)
        .environment(\.openRoute) { model.nav.push($0) }
        .environment(\.startCall) { model.nav.calling = $0 }
        .fullScreenCover(item: Bindable(model.nav).calling) { CallView(roomId: $0.id, title: $0.name) }
    }

    @ViewBuilder
    private func roomPage(_ kind: String, _ roomId: String) -> some View {
        switch kind {
        case "invite": InvitePeopleSheet(roomId: roomId)
        case "edit": RoomEditPage(roomId: roomId)
        default: ContentUnavailableView(kind.capitalized, systemImage: "gearshape", description: Text("Not on iPhone yet."))
        }
    }

    @ViewBuilder
    private func destination(_ route: Route) -> some View {
        switch route {
        case let .room(id, name): RoomView(roomId: id, title: name)
        case let .thread(roomId, root, _): RoomView(roomId: roomId, title: "Thread", thread: root)
        case .settings: SettingsRoot()
        case let .settingsPage(key): SettingsPageView(key: key)
        case .verify: VerifyPage()
        case let .new(kind): NewPage(kind: kind)
        case .inbox: InboxPage()
        case .onboarding: OnboardingView()
        case let .roomPage(kind, roomId): roomPage(kind, roomId)
        }
    }
}

extension View {
    /// This view as a pushed screen (`SwipePage`): it slides in, follows the finger sideways, and goes back past the core's threshold.
    func swipePage(back: @escaping () -> Void) -> some View {
        SwipePage(back: back, content: { self })
    }
}

/// The room above a page's first item (Android's #868, #612, #658: the page scrolls down until its top item is about half way down the screen),
/// and the platform's stretch when a list that fits is pulled (Android's `stretch`): half the page's height of margin above the content, and
/// bounce even when the content fits. Used by every list and page that rests at the bottom.
private struct PullDownRoom: ViewModifier {
    @State private var height: CGFloat = 0

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
            .contentMargins(.top, height / 2, for: .scrollContent)
            .scrollBounceBehavior(.always)
    }
}

extension View {
    func pullDownRoom() -> some View { modifier(PullDownRoom()) }
}
