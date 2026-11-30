import Foundation

/// Timing marks for the UI tests' "the echo is on screen at once" check: when the environment variable MORPHEUS_TIMING_MARKS names a file, each
/// mark (time since launch in ms, what) is appended to it, and a heartbeat on the main thread marks every time it was blocked for over 300 ms.
/// Off (and free) otherwise. The simulator shares the host's file system, so the test reads the file.
enum Marks {
    private static let path = ProcessInfo.processInfo.environment["MORPHEUS_TIMING_MARKS"]
    private static let start = Date()
    private static let lock = NSLock()
    /// The text of the message being sent, to tell when the rows hold its echo.
    nonisolated(unsafe) static var pending: String?

    static var on: Bool { path != nil }

    static func mark(_ what: String) {
        guard let path else { return }
        let line = "\(Int(Date().timeIntervalSince(start) * 1000)) ms \(what)\(Thread.isMainThread ? "" : " (off main)")\n"
        lock.lock()
        defer { lock.unlock() }
        if let handle = FileHandle(forWritingAtPath: path) {
            handle.seekToEndOfFile()
            handle.write(Data(line.utf8))
            try? handle.close()
        } else {
            try? Data(line.utf8).write(to: URL(fileURLWithPath: path))
        }
    }

    /// A timer on the main run loop every 50 ms: a gap over 300 ms is a main thread that was busy or blocked for that long.
    @MainActor static func startHeartbeat() {
        guard on else { return }
        var last = Date()
        let timer = Timer(timeInterval: 0.05, repeats: true) { _ in
            let now = Date()
            let gap = now.timeIntervalSince(last)
            if gap > 0.3 { mark("main thread was blocked for \(Int(gap * 1000)) ms") }
            last = now
        }
        RunLoop.main.add(timer, forMode: .common)
    }
}
