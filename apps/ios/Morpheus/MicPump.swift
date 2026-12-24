import AVFoundation

/// The phone's microphone for a call that cleans it with the strong noise model (#531, as Android's MicPump): the call asks for the frames
/// (`callMicWanted`), this captures them with the voice-processing input (so the phone's echo canceller stays on), converts them to 48 kHz mono
/// 16-bit and hands them to Rust, which cleans them with DeepFilterNet and sends them into the call.
final class MicPump: @unchecked Sendable {
    private let engine = AVAudioEngine()
    private let lock = NSLock()
    private var running = false
    private(set) var frames: UInt64 = 0

    /// Debug builds: `MORPHEUS_MIC_TONE=1` stands a tone in for the microphone (the simulator has none), as Android's `MicPump.tone`.
    static var tone: Bool {
        #if DEBUG
        return ProcessInfo.processInfo.environment["MORPHEUS_MIC_TONE"] == "1"
        #else
        return false
        #endif
    }

    /// Whether this phone can give frames: an input with a usable format (the simulator has none, and installing a tap on such an input
    /// raises an exception that ends the app). When it cannot, the call keeps the platform's microphone (`callSetAppMic`).
    static func canCapture() -> Bool {
        if tone { return true }
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playAndRecord, mode: .voiceChat, options: [.allowBluetooth, .defaultToSpeaker])
        try? session.setActive(true)
        // (The session only: touching the engine's input node in the simulator ends the app.)
        return session.isInputAvailable && session.inputNumberOfChannels > 0 && session.sampleRate > 0
    }

    /// Starts once the call has asked for the microphone (it asks after making its track); gives up after 10 s.
    func start() {
        lock.lock(); defer { lock.unlock() }
        guard !running else { return }
        running = true
        Task.detached { [self] in
            var waited = 0
            while isRunning && !callMicWanted() && waited < 100 { try? await Task.sleep(nanoseconds: 100_000_000); waited += 1 }
            guard isRunning, callMicWanted() else { return }
            if Self.tone { await playTone() } else { capture() }
        }
    }

    func stop() {
        lock.lock(); defer { lock.unlock() }
        running = false
        if engine.isRunning { engine.inputNode.removeTap(onBus: 0); engine.stop() }
    }

    private var isRunning: Bool { lock.lock(); defer { lock.unlock() }; return running }

    private func playTone() async {
        var phase = 0.0
        while isRunning {
            let chunk = (0..<480).map { _ -> Int16 in
                phase += 2 * Double.pi * 440 / 48_000
                return Int16(sin(phase) * 8000)
            }
            if !pushCallMic(samples: chunk) { return }
            frames += 1
            try? await Task.sleep(nanoseconds: 10_000_000)
        }
    }

    private func capture() {
        let input = engine.inputNode
        try? input.setVoiceProcessingEnabled(true)
        let format = input.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0,
              let target = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 48_000, channels: 1, interleaved: true),
              let converter = AVAudioConverter(from: format, to: target) else { return }
        var pending: [Int16] = []
        input.installTap(onBus: 0, bufferSize: 960, format: format) { [weak self] buffer, _ in
            guard let self, self.isRunning else { return }
            let capacity = AVAudioFrameCount(Double(buffer.frameLength) * 48_000 / format.sampleRate) + 16
            guard let out = AVAudioPCMBuffer(pcmFormat: target, frameCapacity: capacity) else { return }
            var supplied = false
            converter.convert(to: out, error: nil) { _, status in
                if supplied { status.pointee = .noDataNow; return nil }
                supplied = true
                status.pointee = .haveData
                return buffer
            }
            guard let data = out.int16ChannelData else { return }
            pending.append(contentsOf: UnsafeBufferPointer(start: data[0], count: Int(out.frameLength)))
            while pending.count >= 480 {
                let chunk = Array(pending.prefix(480))
                pending.removeFirst(480)
                if !pushCallMic(samples: chunk) { return }
                self.frames += 1
            }
        }
        try? engine.start()
    }
}
