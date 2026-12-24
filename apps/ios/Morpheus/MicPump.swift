import AVFoundation

/// The phone's microphone for a call that cleans it with the strong noise model (#531, as Android's MicPump): the call asks for the frames
/// (`callMicWanted`), this captures them with the voice-processing input (so the phone's echo canceller stays on), converts them to 48 kHz mono
/// 16-bit and hands them to Rust, which cleans them with DeepFilterNet and sends them into the call.
final class MicPump: @unchecked Sendable {
    private let engine = AVAudioEngine()
    private let lock = NSLock()
    private var running = false
    private(set) var frames: UInt64 = 0

    /// Starts once the call has asked for the microphone (it asks after making its track); gives up after 10 s.
    func start() {
        lock.lock(); defer { lock.unlock() }
        guard !running else { return }
        running = true
        Task.detached { [self] in
            var waited = 0
            while isRunning && !callMicWanted() && waited < 100 { try? await Task.sleep(nanoseconds: 100_000_000); waited += 1 }
            guard isRunning, callMicWanted() else { return }
            capture()
        }
    }

    func stop() {
        lock.lock(); defer { lock.unlock() }
        running = false
        if engine.isRunning { engine.inputNode.removeTap(onBus: 0); engine.stop() }
    }

    private var isRunning: Bool { lock.lock(); defer { lock.unlock() }; return running }

    private func capture() {
        let input = engine.inputNode
        try? input.setVoiceProcessingEnabled(true)
        let format = input.outputFormat(forBus: 0)
        guard let target = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 48_000, channels: 1, interleaved: true),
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
