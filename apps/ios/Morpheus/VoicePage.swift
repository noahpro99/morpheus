import AVFoundation
import SwiftUI

/// Settings, Voice & Video, as Android's `VoicePage` (VoiceSettings.kt), top to bottom: the volumes kept for people, the screen share's size and
/// frame rate, the input sensitivity, noise suppression, and the microphone (its volume, the test and its level). (The camera check is not here yet.)
struct VoicePage: View {
    @Environment(AppModel.self) private var model
    @State private var people: [KeptPerson] = []
    @State private var sizes: [ShareChoice] = []
    @State private var rates: [ShareChoice] = []
    @State private var noise: [NoiseChoice] = []
    @State private var sensitivity = InputSensitivity(auto: true, thresholdDb: -100, active: true)
    @State private var threshold: Float = -100
    @State private var volume: Float = 1
    @State private var test = MicTest()

    var body: some View {
        let inCall = model.nav.calling != nil
        NativeBottomList {
            // The page is the core's definition (#963): its sections from the top, their titles and rows. (The camera check is not on iPhone yet.)
            ForEach(coreScreen("settings:VoiceVideo", flags: inCall ? ["in-call"] : []).topDown, id: \.id) { section in
            switch section.id {
            case "kept-people":
            if people.isEmpty {
                NativeSection("People") {
                    Text("Open a person's volume in a call and it is kept here.").foregroundStyle(model.theme.muted)
                        .testID("kept-people-none")
                }
            }
            ForEach(people, id: \.userId) { person in keptPerson(person) }
            case "share-size":
            NativeSection(section.title) {
                ForEach(sizes, id: \.key) { size in
                    ChoiceRow(label: size.label, chosen: size.selected, identifier: "share-size-\(size.key)") {
                        model.morpheus.setShareResolution(key: size.key)
                        sizes = model.morpheus.shareResolutions()
                    }
                }
            }
            case "share-fps":
            NativeSection(section.title) {
                ForEach(rates, id: \.key) { rate in
                    ChoiceRow(label: rate.label, chosen: rate.selected, identifier: "share-fps-\(rate.key)") {
                        model.morpheus.setShareFrameRate(fps: UInt32(rate.key) ?? 30)
                        rates = model.morpheus.shareFrameRates()
                    }
                }
            }
            case "sensitivity":
            NativeSection(section.title) {
                CoreToggle(item: section.row("gate-auto"), isOn: Binding(get: { sensitivity.auto }, set: { on in
                    model.morpheus.setInputSensitivity(automatic: on, thresholdDb: threshold)
                    sensitivity = model.morpheus.inputSensitivity()
                }))
                .testID("gate-auto")
                if !sensitivity.auto {
                    VStack(alignment: .leading, spacing: 4) {
                        HStack {
                            Text("Sensitivity")
                            Spacer()
                            Text(threshold <= -99.5 ? "Off" : "\(Int(threshold.rounded())) dB").foregroundStyle(model.theme.muted)
                                .testID("gate-threshold-value")
                        }
                        Slider(value: $threshold, in: -100...0) { editing in
                            if !editing {
                                model.morpheus.setInputSensitivity(automatic: false, thresholdDb: threshold)
                                sensitivity = model.morpheus.inputSensitivity()
                            }
                        }
                        .accessibilityLabel("Sensitivity").testID("gate-threshold").swipeExempt()
                    }
                    .padding(.vertical, 4)
                }
                meter(section.row("gate-meter").label, level: (test.levelDb + 100) / 100, value: test.running ? "\(Int(test.levelDb.rounded())) dB" : "\u{2014}",
                      marker: sensitivity.auto ? nil : (threshold + 100) / 100, quiet: !sensitivity.auto && threshold > test.levelDb,
                      supporting: test.running ? nil : "Test your microphone above to see your level.", identifier: "gate-meter")
            }
            case "noise":
            NativeSection(section.title) {
                ForEach(noise, id: \.key) { choice in
                    ChoiceRow(label: choice.label, chosen: choice.selected, identifier: "noise-\(choice.key)", supporting: choice.about) {
                        model.morpheus.setNoiseChoice(key: choice.key)
                        noise = model.morpheus.noiseChoices()
                    }
                }
            }
            case "microphone":
            NativeSection(section.title) {
                volumeRow(section.row("input-volume").label, value: volume, identifier: "input-volume") {
                    volume = $0
                    test.volume = $0
                    model.morpheus.setCallInputVolume(volume: $0)
                }
                if inCall {
                    Label(section.row("mic-test-busy").label, systemImage: CoreIcons.symbol(section.row("mic-test-busy").icon)).foregroundStyle(model.theme.muted)
                        .testID("mic-test-busy")
                } else {
                    Button { test.running ? test.stop() : test.start(volume: volume) } label: {
                        Label(test.running ? "Stop testing" : section.row("mic-test").label, systemImage: CoreIcons.symbol(section.row("mic-test").icon))
                    }
                    .testID("mic-test")
                    meter(section.row("mic-test-meter").label, level: (test.levelDb + 100) / 100, value: "\(Int(((test.levelDb + 100)).rounded()))%", marker: nil, quiet: false,
                          supporting: section.row("mic-test-meter").supporting, identifier: "mic-test-meter")
                }
            }
            default: EmptyView()
            }
            }
        }
        // Rows that come and go with a setting (the kept people, the sensitivity slider, the mic test) fade and the rest ease (#1029).
        .eases(people.map(\.userId))
        .eases(sensitivity.auto)
        .eases(inCall)
        .eases(test.running)
        .onAppear {
            people = model.morpheus.keptPeople()
            sizes = model.morpheus.shareResolutions()
            rates = model.morpheus.shareFrameRates()
            noise = model.morpheus.noiseChoices()
            sensitivity = model.morpheus.inputSensitivity()
            threshold = sensitivity.thresholdDb
            volume = model.morpheus.callVolumes().input
        }
        .onDisappear { test.stop() }
    }

    private func keptPerson(_ person: KeptPerson) -> some View {
        let local = person.userId.drop { $0 == "@" }.split(separator: ":").first.map(String.init) ?? person.userId
        return NativeSection(local) {
            volumeRow("Volume", value: person.volume, identifier: "kept-voice-\(local)") {
                model.morpheus.keepPersonVolume(userId: person.userId, volume: $0, muted: person.muted)
                people = model.morpheus.keptPeople()
            }
            Toggle("Muted for me", isOn: Binding(get: { person.muted }, set: { on in
                model.morpheus.keepPersonVolume(userId: person.userId, volume: person.volume, muted: on)
                people = model.morpheus.keptPeople()
            }))
            .testID("kept-mute-\(local)")
        }
    }

    /// Android's `VolumeRow`: the label, then Less, the percentage, More and a slider from 0 to 200%, in steps of 10%.
    private func volumeRow(_ title: String, value: Float, identifier: String, set: @escaping (Float) -> Void) -> some View {
        let steps = { (v: Float) in min(2, max(0, (v * 10).rounded() / 10)) }
        return VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.subheadline).foregroundStyle(model.theme.muted)
            HStack(spacing: 4) {
                Button { set(steps(value - 0.1)) } label: { Image(systemName: "minus").frame(minWidth: 44, minHeight: 44) }
                    .accessibilityLabel("Less").testID("\(identifier)-less")
                Text("\(Int((value * 100).rounded()))%").frame(minWidth: 52).testID("\(identifier)-label")
                Button { set(steps(value + 0.1)) } label: { Image(systemName: "plus").frame(minWidth: 44, minHeight: 44) }
                    .accessibilityLabel("More").testID("\(identifier)-more")
                Slider(value: Binding(get: { value }, set: { set(steps($0)) }), in: 0...2)
                    .accessibilityLabel(title).testID("\(identifier)-slider").swipeExempt()
            }
            .buttonStyle(.borderless)
        }
        .padding(.vertical, 4)
    }

    // swiftlint:disable:next function_parameter_count
    private func meter(_ title: String, level: Float, value: String, marker: Float?, quiet: Bool, supporting: String?, identifier: String) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(title)
                Spacer()
                Text(value).font(.subheadline).foregroundStyle(model.theme.muted).testID("\(identifier)-value")
            }
            ProgressView(value: Double(min(1, max(0, level))))
                .tint(quiet ? model.theme.muted : model.theme.accent)
                .overlay(alignment: .leading) {
                    if let marker {
                        GeometryReader { proxy in
                            Rectangle().fill(model.theme.text).frame(width: 2, height: 8)
                                .offset(x: proxy.size.width * CGFloat(min(1, max(0, marker))) - 1)
                        }
                    }
                }
            if let supporting { Text(supporting).font(.footnote).foregroundStyle(model.theme.muted) }
        }
        .eases(quiet)
        .eases(marker != nil)
        .eases(supporting)
        .padding(.vertical, 4)
        .testID(identifier)
    }
}

/// The microphone test (Android's `MicTest`): the microphone is opened, its level (dBFS, with the chosen volume applied) is read, nothing is played back.
@Observable
@MainActor
final class MicTest {
    private(set) var running = false
    private(set) var levelDb: Float = -100
    var volume: Float = 1
    private let engine = AVAudioEngine()

    func start(volume: Float) {
        self.volume = volume
        AVAudioApplication.requestRecordPermission { granted in
            Task { @MainActor in if granted { self.begin() } }
        }
    }

    private func begin() {
        try? AVAudioSession.sharedInstance().setCategory(.record, mode: .measurement)
        try? AVAudioSession.sharedInstance().setActive(true)
        let input = engine.inputNode
        input.installTap(onBus: 0, bufferSize: 2048, format: input.outputFormat(forBus: 0)) { [weak self] buffer, _ in
            guard let samples = buffer.floatChannelData?[0] else { return }
            let count = Int(buffer.frameLength)
            var sum: Float = 0
            for i in 0..<count { sum += samples[i] * samples[i] }
            let rms = count > 0 ? (sum / Float(count)).squareRoot() : 0
            Task { @MainActor in
                guard let self else { return }
                self.levelDb = max(-100, 20 * log10(max(rms * self.volume, 0.000_01)))
            }
        }
        do {
            try engine.start()
            running = true
        } catch { stop() }
    }

    func stop() {
        guard running || engine.isRunning else { return }
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        running = false
        levelDb = -100
    }
}
