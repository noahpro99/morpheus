// swift-tools-version: 6.0
// The app for xtool (#954): builds on Linux, with no Xcode, from the iOS SDK xtool keeps in ~/.config/xtool (docs/IOS.md, `just ios-xtool`).
// CI keeps using Xcode: the Xcode project is generated from project.yml (XcodeGen); this file and xtool.yml say the same things (same
// sources, bundle id, deployment target, frameworks), and scripts/ios-xtool-check.sh fails when they drift.
// The Rust core and the UniFFI bindings are not in git: scripts/ios-xtool.sh builds libmorpheus_ffi.a (build/xtool) and writes
// Generated/morpheus_ffi.swift and XtoolFFI/ (the C header and module map of the library).
import Foundation
import PackageDescription

let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().path

let package = Package(
    name: "Morpheus",
    platforms: [.iOS("18.0")],
    products: [
        .library(name: "Morpheus", targets: ["Morpheus"]),
    ],
    targets: [
        // The C side of the UniFFI bindings: the header and its module (morpheus_ffiFFI), the module the generated Swift imports.
        .target(name: "morpheus_ffiFFI", path: "XtoolFFI"),
        // The generated UniFFI Swift (a million characters) in a module of its own: compiled once and cached, so a change to the app does not
        // compile it again. The app sees it through Morpheus/Bindings.swift.
        .target(name: "MorpheusBindings", dependencies: ["morpheus_ffiFFI"], path: "Generated"),
        .target(
            name: "Morpheus",
            dependencies: ["MorpheusBindings", "morpheus_ffiFFI"],
            path: ".",
            exclude: ["MorpheusUITests", "ci", "rules", "build", "XtoolFFI", "Generated", "Icons", "project.yml", "xtool.yml", "Info.plist"],
            sources: ["Morpheus"],
            swiftSettings: [.define("XTOOL")],
            linkerSettings: [
                // What the static Rust library (matrix-sdk, libwebrtc) links against (project.yml OTHER_LDFLAGS).
                .unsafeFlags(["-Xlinker", "-L\(root)/build/\(ProcessInfo.processInfo.environment["MORPHEUS_IOS_LIBDIR"] ?? "xtool")", "-Xlinker", "-lmorpheus_ffi", "-Xlinker", "-ObjC"]),
                .linkedLibrary("c++"),
                .linkedLibrary("resolv"),
                .linkedLibrary("z"),
                .linkedFramework("Security"),
                .linkedFramework("SystemConfiguration"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("CoreGraphics"),
                .linkedFramework("CoreAudio"),
                .linkedFramework("AudioToolbox"),
                .linkedFramework("AVFoundation"),
                .linkedFramework("CoreMedia"),
                .linkedFramework("CoreVideo"),
                .linkedFramework("VideoToolbox"),
                .linkedFramework("Metal"),
                .linkedFramework("QuartzCore"),
                .linkedFramework("UIKit"),
                .linkedFramework("Network"),
                .linkedFramework("CoreMotion"),
                .linkedFramework("ImageIO"),
                .linkedFramework("CoreText"),
                .linkedFramework("CoreServices"),
                .linkedFramework("AVFAudio"),
                .linkedFramework("Accelerate"),
                .linkedFramework("CoreImage"),
                .linkedFramework("OpenGLES"),
                .linkedFramework("GLKit"),
                .linkedFramework("MetalKit"),
            ]
        ),
    ],
    swiftLanguageModes: [.v5]
)
