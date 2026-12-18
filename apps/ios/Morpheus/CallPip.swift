import AVKit
import SwiftUI

/// Picture-in-picture for a call: a sample-buffer layer fed with the call's pictures (a camera or screen when there is one, else the call's name),
/// which iOS floats over other apps when the call is left for them.
@MainActor
final class CallPip: NSObject, AVPictureInPictureSampleBufferPlaybackDelegate {
    let layer = AVSampleBufferDisplayLayer()
    private var controller: AVPictureInPictureController?

    override init() {
        super.init()
        layer.videoGravity = .resizeAspect
    }

    func setUp() {
        guard controller == nil, AVPictureInPictureController.isPictureInPictureSupported() else { return }
        try? AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: .voiceChat, options: [.allowBluetooth, .defaultToSpeaker])
        try? AVAudioSession.sharedInstance().setActive(true)
        let source = AVPictureInPictureController.ContentSource(sampleBufferDisplayLayer: layer, playbackDelegate: self)
        let pip = AVPictureInPictureController(contentSource: source)
        pip.canStartPictureInPictureAutomaticallyFromInline = true
        controller = pip
    }

    func start() { if controller?.isPictureInPicturePossible == true { controller?.startPictureInPicture() } }
    func stop() { controller?.stopPictureInPicture() }

    /// A picture for the floating window.
    func show(_ image: UIImage) {
        guard let buffer = Self.sampleBuffer(of: image) else { return }
        if layer.status == .failed { layer.flush() }
        layer.enqueue(buffer)
    }

    private static func sampleBuffer(of image: UIImage) -> CMSampleBuffer? {
        guard let cg = image.cgImage else { return nil }
        let width = cg.width, height = cg.height
        var pixels: CVPixelBuffer?
        CVPixelBufferCreate(kCFAllocatorDefault, width, height, kCVPixelFormatType_32BGRA,
                            [kCVPixelBufferCGImageCompatibilityKey: true, kCVPixelBufferCGBitmapContextCompatibilityKey: true] as CFDictionary, &pixels)
        guard let pixels else { return nil }
        CVPixelBufferLockBaseAddress(pixels, [])
        defer { CVPixelBufferUnlockBaseAddress(pixels, []) }
        guard let context = CGContext(data: CVPixelBufferGetBaseAddress(pixels), width: width, height: height, bitsPerComponent: 8,
                                      bytesPerRow: CVPixelBufferGetBytesPerRow(pixels), space: CGColorSpaceCreateDeviceRGB(),
                                      bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) else { return nil }
        context.draw(cg, in: CGRect(x: 0, y: 0, width: width, height: height))
        var format: CMVideoFormatDescription?
        CMVideoFormatDescriptionCreateForImageBuffer(allocator: kCFAllocatorDefault, imageBuffer: pixels, formatDescriptionOut: &format)
        guard let format else { return nil }
        var timing = CMSampleTimingInfo(duration: .invalid, presentationTimeStamp: CMClockGetTime(CMClockGetHostTimeClock()), decodeTimeStamp: .invalid)
        var buffer: CMSampleBuffer?
        CMSampleBufferCreateReadyWithImageBuffer(allocator: kCFAllocatorDefault, imageBuffer: pixels, formatDescription: format, sampleTiming: &timing, sampleBufferOut: &buffer)
        if let buffer, let attachments = CMSampleBufferGetSampleAttachmentsArray(buffer, createIfNecessary: true) as? [NSMutableDictionary] {
            attachments.first?[kCMSampleAttachmentKey_DisplayImmediately] = true
        }
        return buffer
    }

    // The call is live: there is nothing to pause or seek.
    nonisolated func pictureInPictureController(_: AVPictureInPictureController, setPlaying _: Bool) {}
    nonisolated func pictureInPictureControllerTimeRangeForPlayback(_: AVPictureInPictureController) -> CMTimeRange {
        CMTimeRange(start: .negativeInfinity, duration: .positiveInfinity)
    }
    nonisolated func pictureInPictureControllerIsPlaybackPaused(_: AVPictureInPictureController) -> Bool { false }
    nonisolated func pictureInPictureController(_: AVPictureInPictureController, didTransitionToRenderSize _: CMVideoDimensions) {}
    nonisolated func pictureInPictureController(_: AVPictureInPictureController, skipByInterval _: CMTime, completion: @escaping () -> Void) { completion() }
}

/// Hosts the layer in the view tree (iOS wants it there for the floating window to start), 1 pt big and invisible.
struct PipHost: UIViewRepresentable {
    let pip: CallPip

    func makeUIView(context _: Context) -> UIView {
        let view = UIView()
        view.isUserInteractionEnabled = false
        view.layer.addSublayer(pip.layer)
        return view
    }

    func updateUIView(_ view: UIView, context _: Context) { pip.layer.frame = view.bounds }
}

extension CallPip {
    struct Colours {
        let accent: UIColor
        let ink: UIColor
        let background: UIColor
    }

    /// The picture for a call with no video: the person speaking (or the first in the call) as a card, their picture and name, the call's name above.
    static func card(title: String, name: String, picture: UIImage?, colours: Colours) -> UIImage {
        let (accent, ink, background) = (colours.accent, colours.ink, colours.background)
        let size = CGSize(width: 640, height: 360)
        return UIGraphicsImageRenderer(size: size).image { context in
            background.setFill()
            context.fill(CGRect(origin: .zero, size: size))
            let centre = CGPoint(x: size.width / 2, y: size.height / 2 - 20)
            let radius: CGFloat = 70
            let circle = CGRect(x: centre.x - radius, y: centre.y - radius, width: radius * 2, height: radius * 2)
            context.cgContext.saveGState()
            UIBezierPath(ovalIn: circle).addClip()
            if let picture {
                picture.draw(in: circle)
            } else {
                accent.setFill()
                context.fill(circle)
                let letter = NSAttributedString(string: String(name.first ?? "?").uppercased(), attributes: [.font: UIFont.boldSystemFont(ofSize: 64), .foregroundColor: ink])
                let box = letter.size()
                letter.draw(at: CGPoint(x: centre.x - box.width / 2, y: centre.y - box.height / 2))
            }
            context.cgContext.restoreGState()
            let text = NSAttributedString(string: name, attributes: [.font: UIFont.boldSystemFont(ofSize: 28), .foregroundColor: ink])
            text.draw(at: CGPoint(x: size.width / 2 - text.size().width / 2, y: centre.y + radius + 16))
            let sub = NSAttributedString(string: title, attributes: [.font: UIFont.systemFont(ofSize: 20), .foregroundColor: UIColor.lightGray])
            sub.draw(at: CGPoint(x: size.width / 2 - sub.size().width / 2, y: 20))
        }
    }
}
