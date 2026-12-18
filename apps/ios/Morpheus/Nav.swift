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
    /// How many pages are open over a page of the stack (Info over a chat): the stack's own pages leave the drag to the one on top.
    var overlays = 0
    /// A sideways swipe is in progress, or ended a moment ago: a row's tap that comes with its release is not a tap (Android cancels the tap once the
    /// swipe claims the drag).
    var swiping = false

    func swipeBegan() { swiping = true }
    func swipeEnded() {
        Task { try? await Task.sleep(for: .milliseconds(300)); swiping = false }
    }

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
/// It moves as one rigid layer: the offset is a render effect, so the page is never laid out again while it is dragged. Only the topmost page
/// takes the drag (`active`), and a page that opens over a page (`overlay`) tells the stack, so a swipe back pops one page, never two.
struct SwipePage<Content: View>: View {
    @Environment(AppModel.self) private var model
    let back: () -> Void
    var active = true
    var overlay = false
    /// The side the page comes in from (a chat's is the core's `chat_edge_is_left`: a DM from the left, a channel from the right).
    var edge = Edge.trailing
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
                .visualEffect { view, _ in view.offset(x: offset) }
                .simultaneousGesture(drag(width: width), isEnabled: active)
        }
        .transition(.move(edge: edge))
        .onAppear { if overlay { model.nav.overlays += 1 } }
        .onDisappear { if overlay { model.nav.overlays -= 1 } }
    }

    private func drag(width: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 10)
            .onChanged { value in
                guard !leaving else { return }
                if !dragging {
                    // Only a mostly sideways drag is the page's; a vertical one scrolls what is under the finger.
                    guard abs(value.translation.width) > abs(value.translation.height) else { return }
                    dragging = true
                    totals.start(from: offset)
                    model.nav.swipeBegan()
                }
                offset = totals.move(to: value.translation.width)
            }
            .onEnded { value in
                guard dragging else { return }
                dragging = false
                model.nav.swipeEnded()
                let velocity = abs(value.velocity.width)
                if totals.commits(velocity: value.velocity.width, width: width) {
                    Haptics.commit()
                    leaving = true
                    let target: CGFloat = totals.total >= 0 ? width : -width
                    withAnimation(Motion.release(remaining: abs(target - offset), velocity: velocity)) { offset = target } completion: {
                        back()
                    }
                } else {
                    withAnimation(Motion.release(remaining: abs(offset), velocity: velocity)) { offset = 0 }
                }
            }
    }
}

/// The signed-in app: the lists, and over them the pages pushed so far, each swiped away to the one under it.
struct AppShell: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        ZStack {
            ListsView()
            ForEach(Array(model.nav.stack.enumerated()), id: \.offset) { index, route in
                destination(route).swipePage(back: { model.nav.popGone() }, active: index == model.nav.stack.count - 1 && model.nav.overlays == 0, edge: edge(of: route))
                    .zIndex(Double(index + 1))
            }
        }
        .background(model.theme.surface)
        .environment(\.openRoute) { model.nav.push($0) }
        .environment(\.startCall) { model.nav.calling = $0 }
        .onChange(of: model.nav.stack) { _, now in if case let .room(id, _)? = now.last { model.noteOpened(room: id) } }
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
    func swipePage(back: @escaping () -> Void, active: Bool = true, overlay: Bool = false, edge: Edge = .trailing) -> some View {
        SwipePage(back: back, active: active, overlay: overlay, edge: edge, content: { self })
    }
}

/// What a bottom-first page measures about its scroll view.
private struct PageMetrics: Equatable {
    var content: CGFloat = 0
    var viewport: CGFloat = 0
}

/// Android's bottom-first page (#868, `BottomFirst` + `stretch`), as one modifier on a scroll view or a list: it opens at its end and stays anchored
/// there, and bounces where it is pulled. The room above the first item (half the page, so a pull brings the top item to the middle and it stays
/// there, within the thumb's reach) is real scroll content: `BottomFirstList` and `BottomList` put it above their content. Nothing is scrolled by
/// code, ever.
private struct PullDownRoom: ViewModifier {
    func body(content: Content) -> some View {
        content
            .defaultScrollAnchor(.bottom)
            .scrollBounceBehavior(.always)
    }
}

extension View {
    func pullDownRoom() -> some View { modifier(PullDownRoom()) }
}

/// A list that is bottom-first like Android's pages: half a page of room above the first item (real content, so a pull comes down and stays), short
/// content against the bottom (a filler row of the empty height, measured from the scroll view), long content opening at its end.
struct BottomFirstList<Content: View>: View {
    @ViewBuilder let content: Content
    /// First frame: tall, so the content is at the bottom from the start (the anchor keeps it there while the exact heights settle).
    @State private var filler: CGFloat = 1600
    @State private var room: CGFloat = 400

    var body: some View {
        List {
            spacer(room)
            spacer(filler)
            content
        }
        .environment(\.defaultMinListRowHeight, 0)
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .onScrollGeometryChange(for: PageMetrics.self) { geometry in
            PageMetrics(content: geometry.contentSize.height, viewport: geometry.containerSize.height)
        } action: { _, now in
            // The content without the two spacers is what the page really holds; the filler is what is left of the screen below the room.
            let natural = now.content - filler - room
            let exact = max(0, now.viewport - natural)
            if abs(exact - filler) > 0.5 { filler = exact }
            let half = now.viewport / 2
            if abs(half - room) > 0.5 { room = half }
        }
        .pullDownRoom()
    }

    private func spacer(_ height: CGFloat) -> some View {
        Color.clear.frame(height: height)
            .listRowInsets(EdgeInsets())
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
            .accessibilityHidden(true)
    }
}

extension AppShell {
    /// A chat comes in from the side the core says (Android's `chatEdgeIsLeft`, Root.kt): a direct message from the left, a channel from the right.
    func edge(of route: Route) -> Edge {
        guard case let .room(id, _) = route else { return .trailing }
        let isDm = (model.sidebar?.scopes ?? []).flatMap { $0.sections.flatMap(\.rooms) }.first { $0.id == id }?.isDm ?? false
        return chatEdgeIsLeft(isDm: isDm) ? .leading : .trailing
    }
}
