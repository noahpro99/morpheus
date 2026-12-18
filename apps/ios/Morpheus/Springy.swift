import QuartzCore
import SwiftUI

/// A value a finger can take over at any moment: it settles to a target on a critically damped spring that is run here, frame by frame, so its
/// *current* (presented) value and speed are always known. A swipe that begins while the last one is still settling starts from where the page
/// visibly is, and carries its speed; nothing waits for an animation to finish (Android chains swipes the same way, #680). SwiftUI's own animations
/// only expose their target, which is what made a second quick swipe start from the wrong place.
@MainActor
@Observable
final class Springy {
    private(set) var value: CGFloat
    @ObservationIgnored private var from: CGFloat = 0
    @ObservationIgnored private var velocity0: CGFloat = 0
    @ObservationIgnored private var target: CGFloat = 0
    @ObservationIgnored private var started: CFTimeInterval = 0
    @ObservationIgnored private var current: CGFloat = 0
    @ObservationIgnored private var link: CADisplayLink?
    @ObservationIgnored private var done: (() -> Void)?
    @ObservationIgnored private let proxy = LinkProxy()
    /// About 0.3 s to settle, like Android's slide.
    private let omega: CGFloat = 22

    init(_ value: CGFloat = 0) {
        self.value = value
        proxy.tick = { [weak self] in self?.step() }
    }

    var isSettling: Bool { link != nil }

    /// The speed now, in value units a second (zero when still).
    var speed: CGFloat { link == nil ? 0 : current }

    /// A finger moves it: whatever was settling stops where it is.
    func set(_ new: CGFloat) {
        stop()
        value = new
    }

    /// Settle to `target`, carrying `velocity` (or, when 0, the speed it has now).
    func settle(to target: CGFloat, velocity: CGFloat? = nil, completion: (() -> Void)? = nil) {
        var carried = velocity ?? speed
        stop()
        from = value
        // A critically damped spring overshoots when it starts toward its target faster than it can slow down: the speed is held below that.
        let d = value - target
        if d != 0, (carried + omega * d) * d < 0 { carried = -omega * d }
        velocity0 = carried
        self.target = target
        started = CACurrentMediaTime()
        done = completion
        link = CADisplayLink(target: proxy, selector: #selector(LinkProxy.fire))
        link?.add(to: .main, forMode: .common)
    }

    private func stop() {
        link?.invalidate()
        link = nil
        current = 0
    }

    private func step() {
        let t = CGFloat(CACurrentMediaTime() - started)
        let d = from - target
        let decay = exp(-omega * t)
        value = target + (d + (velocity0 + omega * d) * t) * decay
        current = ((velocity0 + omega * d) - omega * (d + (velocity0 + omega * d) * t)) * decay
        if t > 0.04, abs(value - target) < 0.25, abs(current) < 6 {
            value = target
            let finished = done
            done = nil
            stop()
            finished?()
        }
    }
}

private final class LinkProxy: NSObject {
    var tick: (() -> Void)?
    @objc func fire() { tick?() }
}
