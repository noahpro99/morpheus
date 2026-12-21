import AVFoundation
import UIKit

/// The phone's camera for calls: the core asks it to start and stop (`CameraDriver`), each picture goes back through `callCameraFrame` as
/// the planes of an NV12 frame (Y, then U and V interleaved in one plane: a pixel stride of 2).
final class CameraFeed: NSObject, CameraDriver, AVCaptureVideoDataOutputSampleBufferDelegate, @unchecked Sendable {
    private let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "dev.morpheus.camera")
    private var configured = false
    private var position = AVCaptureDevice.Position.front

    static let shared = CameraFeed()

    func start() -> Bool {
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized: run()
        case .notDetermined: AVCaptureDevice.requestAccess(for: .video) { [self] granted in if granted { run() } }
        default: return false
        }
        return true
    }

    /// Whether the phone has a second camera to turn to (Android's `can-flip-camera`).
    var canFlip: Bool {
        AVCaptureDevice.DiscoverySession(deviceTypes: [.builtInWideAngleCamera], mediaType: .video, position: .unspecified).devices.count > 1
    }

    /// Front to back and back (Flip camera in the call's More).
    func flip() {
        queue.async { [self] in
            position = position == .front ? .back : .front
            guard let device = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: position),
                  let input = try? AVCaptureDeviceInput(device: device) else { return }
            session.beginConfiguration()
            for old in session.inputs { session.removeInput(old) }
            if session.canAddInput(input) { session.addInput(input) }
            session.commitConfiguration()
        }
    }

    func stop() {
        queue.async { [session] in if session.isRunning { session.stopRunning() } }
    }

    private func run() {
        queue.async { [self] in
            if !configured {
                guard let device = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: position)
                        ?? AVCaptureDevice.default(for: .video),
                      let input = try? AVCaptureDeviceInput(device: device) else { return }
                session.beginConfiguration()
                session.sessionPreset = .vga640x480
                if session.canAddInput(input) { session.addInput(input) }
                let output = AVCaptureVideoDataOutput()
                output.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarFullRange]
                output.alwaysDiscardsLateVideoFrames = true
                output.setSampleBufferDelegate(self, queue: queue)
                if session.canAddOutput(output) { session.addOutput(output) }
                session.commitConfiguration()
                configured = true
            }
            if !session.isRunning { session.startRunning() }
        }
    }

    func captureOutput(_: AVCaptureOutput, didOutput buffer: CMSampleBuffer, from _: AVCaptureConnection) {
        guard let pixels = CMSampleBufferGetImageBuffer(buffer) else { return }
        CVPixelBufferLockBaseAddress(pixels, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixels, .readOnly) }
        guard let luma = CVPixelBufferGetBaseAddressOfPlane(pixels, 0), let chroma = CVPixelBufferGetBaseAddressOfPlane(pixels, 1) else { return }
        let width = CVPixelBufferGetWidth(pixels), height = CVPixelBufferGetHeight(pixels)
        let yStride = CVPixelBufferGetBytesPerRowOfPlane(pixels, 0), uvStride = CVPixelBufferGetBytesPerRowOfPlane(pixels, 1)
        let y = Data(bytes: luma, count: yStride * height)
        let uv = Data(bytes: chroma, count: uvStride * (height / 2))
        // U is every other byte from the start of the chroma plane, V every other byte from the second.
        callCameraFrame(y: y, u: uv, v: uv.dropFirst(1), yStride: UInt32(yStride), uvStride: UInt32(uvStride), uvPixelStride: 2,
                        width: UInt32(width), height: UInt32(height), rotation: position == .front ? 270 : 90)
    }
}
