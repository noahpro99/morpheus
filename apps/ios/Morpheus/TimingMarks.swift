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

    /// The time of the main thread's last heartbeat, read by the watchdog.
    private nonisolated(unsafe) static var lastBeat = Date()
    private nonisolated(unsafe) static var mainThread: mach_port_t = 0
    private nonisolated(unsafe) static var mainStack: (low: UInt, high: UInt) = (0, 0)

    /// A timer on the main run loop every 50 ms: a gap over 300 ms is a main thread that was busy or blocked for that long. A watchdog thread
    /// notes where the main thread is (its call stack, symbol names) while it is stalled, so a block names the call it sits in (#1053).
    @MainActor static func startHeartbeat() {
        guard on else { return }
        mainThread = pthread_mach_thread_np(pthread_self())
        let top = pthread_get_stackaddr_np(pthread_self())
        mainStack = (UInt(bitPattern: top) - UInt(pthread_get_stacksize_np(pthread_self())), UInt(bitPattern: top))
        lastBeat = Date()
        var last = Date()
        let timer = Timer(timeInterval: 0.05, repeats: true) { _ in
            let now = Date()
            let gap = now.timeIntervalSince(last)
            if gap > 0.3 { mark("main thread was blocked for \(Int(gap * 1000)) ms") }
            last = now
            lastBeat = now
        }
        RunLoop.main.add(timer, forMode: .common)
        let watchdog = Thread {
            var lastReport = Date.distantPast
            while true {
                Thread.sleep(forTimeInterval: 0.1)
                let stalled = Date().timeIntervalSince(lastBeat)
                if stalled > 0.25, Date().timeIntervalSince(lastReport) > 0.5 {
                    lastReport = Date()
                    mark("main thread stalled \(Int(stalled * 1000)) ms, in: \(stackOfMain())")
                }
            }
        }
        watchdog.qualityOfService = .userInteractive
        watchdog.start()
    }

    /// The main thread's frames (innermost first), found by walking the frame pointers while it is suspended for a moment.
    private static func stackOfMain() -> String {
        #if arch(arm64)
        var addresses: [UInt] = []
        guard thread_suspend(mainThread) == KERN_SUCCESS else { return "?" }
        var state = arm_thread_state64_t()
        var count = mach_msg_type_number_t(MemoryLayout<arm_thread_state64_t>.size / MemoryLayout<UInt32>.size)
        let got = withUnsafeMutablePointer(to: &state) {
            $0.withMemoryRebound(to: UInt32.self, capacity: Int(count)) { thread_get_state(mainThread, ARM_THREAD_STATE64, $0, &count) }
        }
        if got == KERN_SUCCESS {
            addresses.append(UInt(state.__pc))
            var frame = UInt(state.__fp)
            while addresses.count < 40, frame % 8 == 0, frame >= mainStack.low, frame < mainStack.high - 16 {
                guard let pointer = UnsafePointer<UInt>(bitPattern: frame) else { break }
                let next = pointer[0], returns = pointer[1]
                addresses.append(returns)
                if next <= frame { break }
                frame = next
            }
        }
        thread_resume(mainThread)
        return addresses.map { address -> String in
            var info = Dl_info()
            guard dladdr(UnsafeRawPointer(bitPattern: address), &info) != 0, let name = info.dli_sname else { return "0x" + String(address, radix: 16) }
            return String(cString: name)
        }.joined(separator: " < ")
        #else
        return "n/a"
        #endif
    }
}
