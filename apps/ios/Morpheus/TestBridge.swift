import SwiftUI

/// Marks a view as something the e2e suite samples frame by frame (`msg-body`, `msg-sender`, Android's names). In a release build it is `self`.
extension View {
    /// Sets the view's `accessibilityIdentifier` (the e2e suite's handle for it), and in DEBUG builds also reports its frame and opacity on every
    /// display frame to the test bridge (the motion guard, #1037): every identified view is sampled with no per-site work. In a release it is just the identifier.
    func testID(_ identifier: String) -> some View {
        #if DEBUG
        accessibilityIdentifier(identifier).background(IdentifierProbe(identifier: identifier))
        #else
        accessibilityIdentifier(identifier)
        #endif
    }

    func testProbe(_ tag: String, _ text: String) -> some View {
        #if DEBUG
        modifier(TestProbe(tag: tag, text: text))
        #else
        self
        #endif
    }
}

#if DEBUG
import Network
import QuartzCore

// The iOS half of the e2e suite's debug bridge (#971): a loopback socket in DEBUG builds only (the simulator shares the host's loopback), JSON lines
// as Android's TestBridge. It answers what the accessibility tree cannot: where each marked view is on every display frame (`sample_start` /
// `sample_stop`, which the driver turns into Android's `sample_all`), and `older_delay`. A release build has none of this: the whole file is #if DEBUG,
// and scripts/check-ipa.sh asserts that the marker string below is not in the .ipa.

/// A link's card as the e2e suite answers it.
struct PreviewFixture {
    var site: String?
    var title: String
    var description: String?
    var ms: UInt64
}

/// One marked view's last place on the screen.
struct ProbeFrame {
    var tag: String
    var text: String
    var rect: CGRect
}

struct TestProbe: ViewModifier {
    let tag: String
    let text: String
    @State private var id = UUID()

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { rect in
                MainActor.assumeIsolated { MorpheusTestBridge.shared.place(id, ProbeFrame(tag: tag, text: text, rect: rect)) }
            }
            .onDisappear { MainActor.assumeIsolated { MorpheusTestBridge.shared.remove(id) } }
    }
}

/// The probe behind `testID`: an invisible, untouchable UIKit view laid behind the identified view, so it has its frame and sits under its opacity.
struct IdentifierProbe: UIViewRepresentable {
    let identifier: String

    func makeUIView(context: Context) -> IdentifierProbeView { IdentifierProbeView(identifier) }
    func updateUIView(_ view: IdentifierProbeView, context: Context) { view.identifier = identifier }
}

final class IdentifierProbeView: UIView {
    var identifier: String

    init(_ identifier: String) {
        self.identifier = identifier
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        isAccessibilityElement = false
        backgroundColor = .clear
    }

    required init?(coder: NSCoder) { nil }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        MainActor.assumeIsolated {
            if window != nil { MorpheusTestBridge.shared.register(self) } else { MorpheusTestBridge.shared.unregister(self) }
        }
    }

    /// A layer's box in window points as drawn this frame: each layer up the tree contributes its presentation position, anchor and transform, so a
    /// system transition (a navigation push, a sheet) that animates in Core Animation, off the model values `convert` reads, is seen moving.
    private static func screenRect(of start: CALayer, _ box: CGRect) -> CGRect {
        var points = [CGPoint(x: box.minX, y: box.minY), CGPoint(x: box.maxX, y: box.minY), CGPoint(x: box.minX, y: box.maxY), CGPoint(x: box.maxX, y: box.maxY)]
        var layer: CALayer? = start
        while let current = layer {
            let shown = current.presentation() ?? current
            let size = shown.bounds
            let anchor = CGPoint(x: size.minX + shown.anchorPoint.x * size.width, y: size.minY + shown.anchorPoint.y * size.height)
            let transform = CATransform3DGetAffineTransform(shown.transform)
            points = points.map { point in
                let moved = CGPoint(x: point.x - anchor.x, y: point.y - anchor.y).applying(transform)
                return CGPoint(x: shown.position.x + moved.x, y: shown.position.y + moved.y)
            }
            layer = current.superlayer
        }
        let xs = points.map(\.x), ys = points.map(\.y)
        return CGRect(x: xs.min() ?? 0, y: ys.min() ?? 0, width: (xs.max() ?? 0) - (xs.min() ?? 0), height: (ys.max() ?? 0) - (ys.min() ?? 0))
    }

    /// Where the view is drawn now, in window points, and how opaque: its own opacity and every ancestor's, as animated this frame (the presentation layers).
    func look() -> (rect: CGRect, opacity: Float)? {
        guard window != nil, !isHidden else { return nil }
        var opacity: Float = 1
        var layer: CALayer? = self.layer
        while let current = layer {
            if current.isHidden { opacity = 0 }
            opacity *= (current.presentation() ?? current).opacity
            layer = current.superlayer
        }
        let rect = Self.screenRect(of: layer, bounds)
        guard rect.width > 0, rect.height > 0 else { return nil }
        return (rect, opacity)
    }
}

/// A menu load the e2e suite made fail (`servermenu_fail`).
enum MenuLoadError: Error { case held }

private final class FrameTicker: NSObject {
    var onTick: () -> Void = {}
    @objc func tick() { onTick() }
}

@MainActor
final class MorpheusTestBridge {
    static let shared = MorpheusTestBridge()
    static let marker = "MorpheusTestBridge"
    static let port: UInt16 = 47101
    /// How long each page of older messages is held back before it is asked for (the `older_delay` op), in ms.
    nonisolated(unsafe) static var olderDelayMs: UInt64 = 0
    /// How long each picture is held back before it loads (the `image_delay` op), in ms.
    nonisolated(unsafe) static var imageDelayMs: UInt64 = 0
    /// How long the server menu's rows are held back (`servermenu_delay`), in ms, and how many asks then fail (`servermenu_fail`) (#1027).
    nonisolated(unsafe) static var serverMenuDelayMs: UInt64 = 0
    nonisolated(unsafe) static var serverMenuFails = 0
    /// The words a link's card is answered with (after `ms`) instead of asking the homeserver, which the dev one cannot preview a local page for (`preview_fixture`).
    nonisolated(unsafe) static var previewFixture: PreviewFixture?

    private var probes: [UUID: ProbeFrame] = [:]
    private var listener: NWListener?
    private var link: CADisplayLink?
    private let ticker = FrameTicker()
    private var frames: [[Any]] = []
    private var only: Set<String>?
    /// Sample every view or accessibility element that has an identifier too (the motion guard, #1037), not just the marked ones.
    private var everything = false
    /// Also walk the accessibility tree for identifiers the probes do not mark (the system's own, UIKit controls): slow, so only on request (`walk`).
    private var walking = false

    /// A line the app leaves for the next sampled frame (a node tagged `note`): what a fix decided, for the person reading a failing run.
    nonisolated(unsafe) static var notes: [String] = []
    static func note(_ text: String) { MainActor.assumeIsolated { notes.append(text) } }

    private let identified = NSHashTable<IdentifierProbeView>.weakObjects()

    func register(_ view: IdentifierProbeView) { identified.add(view) }
    func unregister(_ view: IdentifierProbeView) { identified.remove(view) }

    func place(_ id: UUID, _ frame: ProbeFrame) { probes[id] = frame }
    func remove(_ id: UUID) { probes[id] = nil }

    func start() {
        guard listener == nil, let port = NWEndpoint.Port(rawValue: Self.port), let made = try? NWListener(using: .tcp, on: port) else { return }
        made.newConnectionHandler = { connection in
            MainActor.assumeIsolated { MorpheusTestBridge.shared.accept(connection) }
        }
        made.start(queue: .main)
        listener = made
    }

    private func accept(_ connection: NWConnection) {
        connection.start(queue: .main)
        receive(connection, pending: Data())
    }

    private func receive(_ connection: NWConnection, pending: Data) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 65536) { data, _, finished, error in
            MainActor.assumeIsolated {
                var buffer = pending
                if let data { buffer.append(data) }
                while let newline = buffer.firstIndex(of: 10) {
                    let line = buffer.subdata(in: buffer.startIndex ..< newline)
                    buffer.removeSubrange(buffer.startIndex ... newline)
                    MorpheusTestBridge.shared.handle(line, on: connection)
                }
                if finished || error != nil { connection.cancel() } else { MorpheusTestBridge.shared.receive(connection, pending: buffer) }
            }
        }
    }

    private func reply(_ connection: NWConnection, id: Any?, result: Any) {
        let object: [String: Any] = ["id": id ?? NSNull(), "ok": true, "result": result]
        guard var data = try? JSONSerialization.data(withJSONObject: object) else { return }
        data.append(10)
        connection.send(content: data, completion: .contentProcessed { _ in })
    }

    // swiftlint:disable:next cyclomatic_complexity
    private func handle(_ line: Data, on connection: NWConnection) {
        guard let request = try? JSONSerialization.jsonObject(with: line) as? [String: Any], let op = request["op"] as? String else { return }
        let id = request["id"]
        switch op {
        case "sample_start":
            beginSampling(only: (request["only"] as? [String]).map(Set.init), everything: request["all"] as? Bool ?? false, walk: request["walk"] as? Bool ?? false)
            reply(connection, id: id, result: [String: Any]())
        case "sample_stop":
            reply(connection, id: id, result: endSampling())
        case "older_delay":
            Self.olderDelayMs = (request["ms"] as? NSNumber)?.uint64Value ?? 0
            reply(connection, id: id, result: [String: Any]())
        case "servermenu_delay":
            Self.serverMenuDelayMs = (request["ms"] as? NSNumber)?.uint64Value ?? 0
            reply(connection, id: id, result: [String: Any]())
        case "servermenu_fail":
            Self.serverMenuFails = (request["count"] as? NSNumber)?.intValue ?? 0
            reply(connection, id: id, result: [String: Any]())
        case "image_delay":
            Self.imageDelayMs = (request["ms"] as? NSNumber)?.uint64Value ?? 0
            reply(connection, id: id, result: [String: Any]())
        case "notice_tap":
            noticeTap(request)
            reply(connection, id: id, result: [String: Any]())
        case "preview_fixture":
            if let title = request["title"] as? String, !title.isEmpty {
                Self.previewFixture = PreviewFixture(site: request["site"] as? String, title: title, description: request["description"] as? String, ms: (request["ms"] as? NSNumber)?.uint64Value ?? 0)
            } else {
                Self.previewFixture = nil
            }
            reply(connection, id: id, result: [String: Any]())
        default:
            reply(connection, id: id, result: ["error": "unknown op \(op)"])
        }
    }

    /// What the system hands the app when a notification is tapped (the simulator on this PC cannot route a tap from the Lock Screen).
    private func noticeTap(_ request: [String: Any]) {
        guard let room = request["room"] as? String else { return }
        Task { @MainActor in Notifier.shared.open(room: room) }
    }

    private func beginSampling(only: Set<String>?, everything: Bool = false, walk: Bool = false) {
        self.only = only
        self.everything = everything
        walking = walk
        if walk { Self.enableAccessibilityTree() }
        frames = []
        ticker.onTick = { MainActor.assumeIsolated { MorpheusTestBridge.shared.sample() } }
        let made = CADisplayLink(target: ticker, selector: #selector(FrameTicker.tick))
        made.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120)
        made.add(to: .main, forMode: .common)
        link = made
    }

    private func endSampling() -> [[Any]] {
        link?.invalidate()
        link = nil
        defer { frames = [] }
        return frames
    }

    /// One display frame: [tag, text, "", x, y, width, height] for each marked view, as Android's `sample_all` lists its nodes.
    private func sample() {
        let nodes: [Any] = probes.values
            .filter { only?.contains($0.tag) ?? true }
            .map { [$0.tag, $0.text, "", $0.rect.minX, $0.rect.minY, $0.rect.width, $0.rect.height] as [Any] }
        var withNotes = nodes
        if everything {
            withNotes += identifiedViews()
            if walking { withNotes += identifiedElements() }
            // The time of this frame, in ms, for the analyser (frames come as fast as the display link runs, which the simulator keeps low).
            withNotes.append(["clock", "", "", Double(CACurrentMediaTime() * 1000), 0, 0, 0] as [Any])
        }
        for text in Self.notes { withNotes.append(["note", text, "", 0, 0, 0, 0] as [Any]) }
        Self.notes = []
        frames.append(withNotes)
    }

    /// SwiftUI builds its accessibility elements (and so the identifiers the walk below reads) only while an assistive client is attached, as XCUITest
    /// is: the same switch the automation framework flips, found at run time (a private C function of libAccessibility, simulator and debug builds only).
    private static func enableAccessibilityTree() {
        typealias SetFlag = @convention(c) (Bool) -> Void
        guard let lib = dlopen("/usr/lib/libAccessibility.dylib", RTLD_NOW), let symbol = dlsym(lib, "_AXSSetAutomationEnabled") else { return }
        unsafeBitCast(symbol, to: SetFlag.self)(true)
    }

    /// Every view marked by `testID` (every identifier the app sets): [identifier, "#n", "", x, y, width, height, opacity], n numbering the views that share an
    /// identifier by when they appeared, so each keeps its own key while it lives. The opacity is the view's own times its ancestors' as drawn this frame.
    private func identifiedViews() -> [Any] {
        var out: [Any] = []
        for view in identified.allObjects {
            guard let look = view.look() else { continue }
            let order = ObjectIdentifier(view).hashValue & 0xffff
            out.append([view.identifier, "#\(order)", "", look.rect.minX, look.rect.minY, look.rect.width, look.rect.height, Double(look.opacity)] as [Any])
        }
        return out
    }

    /// Every other view and accessibility element with an identifier (the system's own, a UIKit control), as one frame's nodes: [identifier, label, "", x, y, width, height, opacity].
    /// SwiftUI exposes its identifiers as accessibility elements of its hosting views, so the walk goes through both.
    private func identifiedElements() -> [Any] {
        var out: [Any] = []
        var seen = Set<String>()
        let marked = Set(identified.allObjects.map(\.identifier))
        func add(_ object: NSObject, _ frame: CGRect) {
            guard let id = (object as? UIAccessibilityIdentification)?.accessibilityIdentifier, !id.isEmpty, !marked.contains(id), frame.width > 0, frame.height > 0 else { return }
            let key = "\(id)@\(Int(frame.minX)),\(Int(frame.minY)),\(Int(frame.width)),\(Int(frame.height))"
            guard seen.insert(key).inserted else { return }
            out.append([id, object.accessibilityLabel ?? "", "", frame.minX, frame.minY, frame.width, frame.height, 1.0] as [Any])
        }
        func walk(_ object: NSObject, _ depth: Int) {
            guard depth < 40 else { return }
            if let view = object as? UIView, !view.isHidden, view.alpha > 0.01 {
                add(view, view.convert(view.bounds, to: nil))
                view.subviews.forEach { walk($0, depth + 1) }
            } else if !(object is UIView) {
                add(object, object.accessibilityFrame)
            }
            for case let element as NSObject in object.accessibilityElements ?? [] { walk(element, depth + 1) }
            let count = object.accessibilityElementCount()
            guard count != NSNotFound, count > 0 else { return }
            for index in 0 ..< count {
                if let element = object.accessibilityElement(at: index) as? NSObject { walk(element, depth + 1) }
            }
        }
        for scene in UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }) {
            for window in scene.windows where !window.isHidden { walk(window, 0) }
        }
        return out
    }
}
#endif
