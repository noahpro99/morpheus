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
    case roomPage(kind: String, roomId: String, extra: String = "")
}

/// One page of the stack. It keeps its identity (and so its place on screen) while it leaves, so a swipe that took it can be followed at once by
/// another swipe on the page under it.
struct PageEntry: Identifiable {
    let id = UUID()
    let route: Route
    /// Where it starts when it was already on screen as a peek (a chat followed the finger in), and how fast it was going.
    var from: CGFloat = 0
    /// A swipe has taken it: it is no longer in the stack (the page under it is the one on top), and it is removed when it has slid off.
    var leaving = false
}

@Observable
@MainActor
final class Navigator {
    private(set) var entries: [PageEntry] = []
    /// Controls that take a sideways drag for themselves (sliders, the colour wheel, horizontal scrollers): a drag that starts inside one never starts a
    /// page's or the lists' swipe (Android's `SwipeTouch.setHorizontalScrollerBounds`).
    @ObservationIgnored var exempt: [UUID: CGRect] = [:]

    func isExempt(_ point: CGPoint) -> Bool { exempt.values.contains { $0.contains(point) } }
    /// The call on screen, full screen over everything.
    var calling: CallTarget?
    /// How many pages are open over a page of the stack (Info over a chat): the stack's own pages leave the drag to the one on top.
    var overlays = 0
    /// A sideways swipe is in progress, or ended a moment ago: a row's tap that comes with its release is not a tap (Android cancels the tap once the
    /// swipe claims the drag). It never blocks another drag.
    /// (A time, not a flag: a drag the system cancels without a lift can never leave it stuck.)
    @ObservationIgnored private var swipingUntil = Date.distantPast
    var swiping: Bool { Date() < swipingUntil }

    /// The pages in the stack: the ones a swipe has taken are already gone from it.
    var stack: [Route] { entries.filter { !$0.leaving }.map(\.route) }
    var topId: UUID? { entries.last { !$0.leaving }?.id }

    func swipeBegan() { swipingUntil = Date().addingTimeInterval(5) }
    func swipeEnded() { swipingUntil = Date().addingTimeInterval(0.3) }

    func push(_ route: Route) {
        withAnimation(Motion.slide) { entries.append(PageEntry(route: route)) }
    }

    /// A page that is already in place (a chat peeked in under the finger): no slide of its own.
    func pushInPlace(_ route: Route, from: CGFloat = 0) {
        var transaction = Transaction()
        transaction.disablesAnimations = true
        withTransaction(transaction) { entries.append(PageEntry(route: route, from: from)) }
    }

    /// A swipe committed on this page: it leaves the stack now, so the next swipe acts on the page under it, and it stays drawn while it slides off.
    func markLeaving(_ id: UUID) {
        if let index = entries.firstIndex(where: { $0.id == id }) { entries[index].leaving = true }
    }

    /// The page has slid off: it goes.
    func finish(_ id: UUID) {
        var transaction = Transaction()
        transaction.disablesAnimations = true
        withTransaction(transaction) { entries.removeAll { $0.id == id } }
    }

    func pop() {
        guard let id = topId else { return }
        withAnimation(Motion.slide) { entries.removeAll { $0.id == id } }
    }

    func clear() {
        withAnimation(Motion.slide) { entries.removeAll() }
    }
}

/// Android's motion tokens (M3.kt): a slide is 300 ms on the emphasized curve; a release lasts as long as the rest of the distance takes at
/// the speed of the finger, between 200 and 300 ms.
enum Motion {
    static let slide = Animation.timingCurve(0.2, 0, 0, 1, duration: 0.3)

    /// Rows arriving, leaving or moving in a list (#1029): a room that appears fades in, one that goes fades out, the rest ease to their new place.
    static let rows = Animation.easeOut(duration: 0.2)

    /// A finger moving a page: an interactive spring, which SwiftUI retargets from the presented value (a swipe can start while the last settles).
    static let follow = Animation.interactiveSpring(response: 0.12, dampingFraction: 0.9)
    /// A page or the lists going on to where a swipe was heading, or back.
    static let settle = Animation.spring(response: 0.32, dampingFraction: 0.92)

    /// A short ease for a change of what a screen shows: something that appears or goes fades, a colour blends, a row that moves slides (#1029).
    static let fade = Animation.easeOut(duration: 0.2)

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
    /// A swipe committed: the page leaves the stack now (called before it slides off).
    var onLeave: () -> Void = {}
    /// The page has slid off.
    let back: () -> Void
    var active = true
    var overlay = false
    /// The side the page comes in from (a chat's is the core's `chat_edge_is_left`: a DM from the left, a channel from the right).
    var edge = Edge.trailing
    /// Where the page is already (a peek that was committed), settling from there.
    var entering: CGFloat = 0
    @ViewBuilder let content: Content
    @State private var offset: CGFloat
    @State private var totals = SwipeTotals()
    @State private var dragging = false
    @State private var leaving = false
    @State private var counted = false

    init(onLeave: @escaping () -> Void = {}, back: @escaping () -> Void, active: Bool = true, overlay: Bool = false, edge: Edge = .trailing,
         entering: CGFloat = 0, @ViewBuilder content: () -> Content) {
        self.onLeave = onLeave
        self.back = back
        self.active = active
        self.overlay = overlay
        self.edge = edge
        self.entering = entering
        self.content = content()
        _offset = State(initialValue: entering)
    }

    var body: some View {
        GeometryReader { proxy in
            let width = proxy.size.width
            content
                .frame(width: width, height: proxy.size.height)
                .background(model.theme.surface)
                .visualEffect { view, _ in view.offset(x: offset) }
                // A page that is sliding off no longer takes touches: they go to what is under it.
                .allowsHitTesting(!leaving)
                .simultaneousGesture(drag(width: width), isEnabled: active && !leaving)
        }
        .onChange(of: active) { _, now in
            // Disabled in the middle of a drag (another page took the top): the drag is over, whatever the system says.
            if !now, dragging { dragging = false; model.nav.swipeEnded(); withAnimation(Motion.settle) { offset = 0 } }
        }
        .transition(.move(edge: edge))
        .onAppear {
            if overlay { model.nav.overlays += 1; counted = true }
            if entering != 0 { withAnimation(Motion.settle) { offset = 0 } }
        }
        .onDisappear { uncount() }
    }

    private func uncount() {
        if overlay, counted { model.nav.overlays -= 1; counted = false }
    }

    private func drag(width: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 10, coordinateSpace: .global)
            .onChanged { value in
                guard !leaving else { return }
                if !dragging {
                    guard !model.nav.isExempt(value.startLocation) else { return }
                    // Only a mostly sideways drag is the page's; a vertical one scrolls what is under the finger.
                    guard abs(value.translation.width) > abs(value.translation.height) else { return }
                    dragging = true
                    // A page that is still settling from the last touch is taken up where it visibly is.
                    totals.start(from: offset)
                    model.nav.swipeBegan()
                }
                // An interactive spring: a page still settling from the last touch is taken up from where it visibly is (SwiftUI retargets it).
                withAnimation(Motion.follow) { offset = totals.move(to: value.translation.width) }
            }
            .onEnded { value in
                guard dragging else { return }
                dragging = false
                model.nav.swipeEnded()
                if totals.commits(velocity: value.velocity.width, width: width) {
                    Haptics.commit()
                    leaving = true
                    // At once, not when the slide ends: the next swipe goes to the page under this one.
                    uncount()
                    onLeave()
                    let target: CGFloat = totals.total >= 0 ? width : -width
                    // A timed slide (200 to 300 ms as Android's, the rest of the distance at the finger's speed): the page is gone the frame it has slid off. A spring's
                    // long tail kept it in the tree, off screen, well after its last visible move.
                    withAnimation(Motion.release(remaining: abs(target - offset), velocity: abs(value.velocity.width))) { offset = target } completion: { back() }
                } else {
                    withAnimation(Motion.settle) { offset = 0 }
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
            ForEach(Array(model.nav.entries.enumerated()), id: \.element.id) { index, entry in
                destination(entry.route)
                    .swipePage(onLeave: { model.nav.markLeaving(entry.id) }, back: { model.nav.finish(entry.id) },
                               active: entry.id == model.nav.topId && model.nav.overlays == 0, edge: edge(of: entry.route),
                               entering: entry.from)
                    .zIndex(Double(index + 1))
            }
        }
        .background(model.theme.surface)
        .environment(\.openRoute) { model.nav.push($0) }
        .environment(\.startCall) { model.nav.calling = $0 }
        .onChange(of: model.nav.stack) { _, now in
            if case let .room(id, _)? = now.last { model.noteOpened(room: id) }
            // What a restart comes back to: the chat that is open, none when the lists are in front.
            var open: String?
            for case let .room(id, _) in now { open = id }
            model.keepOpenRoom(open)
        }
        .fullScreenCover(item: Bindable(model.nav).calling) { CallView(roomId: $0.id, title: $0.name) }
    }

    @ViewBuilder
    private func roomPage(_ kind: String, _ roomId: String, _ extra: String) -> some View {
        switch kind {
        case "invite": InvitePeopleSheet(roomId: roomId)
        case "edit": RoomEditPage(roomId: roomId)
        case "privacy": PrivacyPage(roomId: roomId)
        case "select-text": SelectTextPage(text: extra)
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
        case let .roomPage(kind, roomId, extra): roomPage(kind, roomId, extra)
        }
    }
}

extension View {
    /// This view as a pushed screen (`SwipePage`): it slides in, follows the finger sideways, and goes back past the core's threshold.
    func swipePage(onLeave: @escaping () -> Void = {}, back: @escaping () -> Void, active: Bool = true, overlay: Bool = false, edge: Edge = .trailing,
                   entering: CGFloat = 0) -> some View {
        SwipePage(onLeave: onLeave, back: back, active: active, overlay: overlay, edge: edge, entering: entering, content: { self })
    }
}

/// Android's bottom-first page (#868), the way Android does it (`reverseLayout`): the scroll view is flipped upside down and its content flipped back,
/// so the scroll's natural start is the visual bottom. Short content sits against the bottom, long content opens at its end, a pull at the top
/// reveals the room above the first item (half a page of real content, the first thing in the block, so it renders at the top), and nothing is
/// anchored, measured or scrolled by code. The content is one upright block (not lazy: a flipped lazy stack would realise the wrong end).
struct BottomFirstList<Content: View>: View {
    @Environment(AppModel.self) private var model
    @ViewBuilder let content: Content

    var body: some View {
        ScrollView {
            VStack(spacing: 20) {
                // Half a page of room above the first item, real content.
                Color.clear.containerRelativeFrame(.vertical) { length, _ in length / 2 }.accessibilityHidden(true)
                content
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 12)
            .frame(maxWidth: .infinity)
            .scaleEffect(x: 1, y: -1)
        }
        .scaleEffect(x: 1, y: -1)
        .scrollIndicators(.hidden)
        .scrollBounceBehavior(.always)
        .background(model.theme.surface)
        .softTopEdge(flipped: true)
    }
}

/// A group of rows in the inset-grouped look: an optional heading over a rounded container of rows separated by hairlines.
struct PageSection<Content: View>: View {
    @Environment(AppModel.self) private var model
    var title: String?
    @ViewBuilder let content: Content

    init(_ title: String? = nil, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let title {
                Text(title).font(.footnote).textCase(.uppercase).foregroundStyle(model.theme.muted).padding(.leading, 16)
                    .accessibilityAddTraits(.isHeader)
            }
            VStack(spacing: 0) {
                Group(subviews: content) { rows in
                    ForEach(rows.indices, id: \.self) { index in
                        rows[index]
                            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                            .padding(.horizontal, 16)
                            .contentShape(Rectangle())
                        if index < rows.count - 1 { Divider().padding(.leading, 16) }
                    }
                    .eases(rows.count)
                }
            }
            .background(model.theme.raised, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        }
    }
}

extension View {
    /// What a bottom-first page does when it is pulled (Android's `stretch`): it bounces even where the content fits.
    func pullDownRoom() -> some View { scrollBounceBehavior(.always) }
}

extension AppShell {
    /// A chat comes in from the side the core says (Android's `chatEdgeIsLeft`, Root.kt): a direct message from the left, a channel from the right.
    func edge(of route: Route) -> Edge {
        guard case let .room(id, _) = route else { return .trailing }
        let isDm = (model.sidebar?.scopes ?? []).flatMap { $0.sections.flatMap(\.rooms) }.first { $0.id == id }?.isDm ?? false
        return chatEdgeIsLeft(isDm: isDm) ? .leading : .trailing
    }
}

private struct SwipeExempt: ViewModifier {
    @Environment(AppModel.self) private var model
    @State private var id = UUID()

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { model.nav.exempt[id] = $0 }
            .onDisappear { model.nav.exempt[id] = nil }
    }
}

extension View {
    /// This control keeps a sideways drag that starts on it (a slider, the colour wheel, a horizontal scroller): no page or list swipe begins there.
    func swipeExempt() -> some View { modifier(SwipeExempt()) }
}

extension View {
    /// Upside down (and flipped back by each row): Android's `reverseLayout` for a native scroll view whose own look must survive.
    var flipped: some View { scaleEffect(x: 1, y: -1) }
}

/// A native inset-grouped list that is bottom-first like Android's (flipped, and its rows and sections flipped back): declare the sections as you
/// would top to bottom, `NativeSection`s and rows alike are put in the flipped order for you, so the page reads as written and rests at the bottom,
/// with all of the system's list look (row heights, insets, separators, fonts, controls) intact.
struct NativeBottomList<Content: View>: View {
    @Environment(AppModel.self) private var model
    @ViewBuilder let content: Content

    var body: some View {
        List {
            Group(subviews: content) { sections in
                ForEach(sections.reversed()) { $0 }
            }
            // Half a page of room above the first item, real content (the first row of the flipped list at its top).
            Color.clear.containerRelativeFrame(.vertical) { length, _ in length / 2 }
                .listRowBackground(Color.clear).listRowSeparator(.hidden).accessibilityHidden(true)
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .scrollIndicators(.hidden)
        .scrollBounceBehavior(.always)
        .padding(.top, -6)
        .background(model.theme.surface)
        .softTopEdge(flipped: true)
        .flipped
    }
}

/// A section of a `NativeBottomList`: its rows read top to bottom as written, its heading above them. (Measured in the iOS 27.2 simulator: inside a section the
/// flipped list keeps the declared order, so the heading is the first row and the rows are not reversed; only the sections themselves come out in the flipped order.)
struct NativeSection<Content: View>: View {
    @Environment(AppModel.self) private var model
    var title: String?
    @ViewBuilder let content: Content

    init(_ title: String? = nil, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }

    var body: some View {
        Section {
            if let title {
                Text(title).font(.footnote).textCase(.uppercase).foregroundStyle(model.theme.muted)
                    .accessibilityAddTraits(.isHeader)
                    .listRowBackground(Color.clear).listRowInsets(EdgeInsets(top: 12, leading: 20, bottom: 4, trailing: 16))
                    .flipped
            }
            Group(subviews: content) { rows in
                ForEach(rows.indices, id: \.self) { index in
                    rows[index].flipped.listRowBackground(Self.group(index, of: rows.count).fill(model.theme.raised))
                        // (The list is upside down: a row's visual top edge is its bottom edge here.)
                        .listRowSeparator(index == 0 ? .hidden : .automatic, edges: .bottom)
                        .listRowSeparator(index == rows.count - 1 ? .hidden : .automatic, edges: .top)
                }
            }
        }
        .listSectionSeparator(.hidden, edges: .top)
    }

    /// One row's share of the group's rounded shape: the first row (visually) gets the top corners and the last the bottom ones (both for a lone row), in the
    /// continuous corners of the system's inset groups; the list is flipped, so the shape is drawn upside down.
    private static func group(_ index: Int, of count: Int) -> UnevenRoundedRectangle {
        let radius: CGFloat = 26
        return UnevenRoundedRectangle(topLeadingRadius: index == count - 1 ? radius : 0, bottomLeadingRadius: index == 0 ? radius : 0,
                                      bottomTrailingRadius: index == 0 ? radius : 0, topTrailingRadius: index == count - 1 ? radius : 0, style: .continuous)
    }
}

extension View {
    /// What scrolls under the status bar fades out softly at the top of the screen (#863: Android's system bars are never darker than the app, so the
    /// first rows must not run into the clock). The system's own scroll edge effect on iOS 26 and later; a bar material under the status bar before.
    /// `flipped` is for the bottom-first scroll views, which are upside down, so the screen's top is the scroll view's bottom.
    func softTopEdge(flipped: Bool = false) -> some View {
        modifier(SoftTopEdge(flipped: flipped))
    }
}

private struct SoftTopEdge: ViewModifier {
    let flipped: Bool

    func body(content: Content) -> some View {
        if #available(iOS 26, *) {
            content.scrollEdgeEffectStyle(.soft, for: flipped ? .bottom : .top)
        } else {
            content.safeAreaInset(edge: flipped ? .bottom : .top, spacing: 0) { Color.clear.frame(height: 0).background(.bar) }
        }
    }
}

extension View {
    /// A change of `value` eases (`Motion.fade`): a branch that appears or goes cross-fades, a colour blends, a row that moves slides. Reduce Motion: it
    /// changes at once, as every motion of the app does (#1029, AGENTS.md section 4).
    func eases<Value: Equatable>(_ value: Value) -> some View { modifier(Eases(value: value)) }
}

private struct Eases<Value: Equatable>: ViewModifier {
    let value: Value
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        content.animation(reduceMotion ? nil : Motion.fade, value: value)
    }
}

/// A plain button that dims to 78 % while it is held, eased (the press feedback of a control that has no fill of its own, #1029).
struct PressDim: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .opacity(configuration.isPressed ? 0.78 : 1)
            .animation(reduceMotion ? nil : .easeOut(duration: 0.12), value: configuration.isPressed)
    }
}
