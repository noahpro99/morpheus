#!/usr/bin/env bash
# The iOS app built on Linux with xtool, no Xcode (#954). Usage (in `nix develop .#ios`):
#   scripts/ios-xtool.sh build     the Rust core for aarch64-apple-ios, the UniFFI bindings, and the SwiftPM build
#   scripts/ios-xtool.sh install   the same, then `xtool dev`: sign with your Apple ID and install on the plugged-in device
# It uses the iOS SDK xtool already holds (XTOOL_SDK, default ~/.config/xtool/darwin.xtoolsdk); it never signs in or downloads
# Xcode.xip: `xtool setup` is the one-time step of the user (docs/IOS.md).
set -euo pipefail
cd "$(dirname "$0")/.."
mode=${1:-build}
sdk=${XTOOL_SDK:-$HOME/.config/xtool/darwin.xtoolsdk}
target=aarch64-apple-ios
out=apps/ios

sysroot=$(ls -d "$sdk"/Developer/Platforms/iPhoneOS.platform/Developer/SDKs/iPhoneOS*.sdk 2>/dev/null | sort -V | tail -n1 || true)
if [ -z "$sysroot" ]; then
    echo "no iOS SDK in $sdk: run 'xtool setup' once (it asks for your Apple ID and Xcode.xip; docs/IOS.md, 'iPad from Linux')" >&2
    exit 1
fi
scripts/ios-xtool-check.sh

# The C, C++ and Rust compilers for the device: clang against the SDK, linked with the SDK's own ld64.lld.
cc=$PWD/scripts/ios-xtool-cc.sh
export XTOOL_SYSROOT=$sysroot XTOOL_TOOLSET_BIN=$(dirname "$(command -v ld64.lld)")
export CC_aarch64_apple_ios=$cc CXX_aarch64_apple_ios=$cc AR_aarch64_apple_ios=llvm-ar
export CARGO_TARGET_AARCH64_APPLE_IOS_LINKER=$cc
export IPHONEOS_DEPLOYMENT_TARGET=18.0
export SDKROOT=$sysroot # (cc-rs would ask xcrun for it)
# The clang runtime Xcode would have given (libclang_rt.ios.a): built from LLVM's compiler-rt source once.
[ -f "$out/build/xtool/rt/libclang_rt.ios.a" ] || scripts/ios-xtool-rt.sh
export MORPHEUS_CLANG_RT_DIR=$PWD/$out/build/xtool/rt
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_apple_ios="--target=arm64-apple-ios18.0 -isysroot $sysroot"

# A static library from the crate's rlib (the manifest's cdylib is for Android).
cargo rustc -p morpheus-ffi --lib --release --target "$target" --crate-type staticlib -- --print native-static-libs
lib=target/$target/release/libmorpheus_ffi.a

CARGO_TARGET_DIR=target/uniffi-bindgen cargo build -q --manifest-path tools/uniffi-bindgen/Cargo.toml
gen=$out/build/xtool/gen
rm -rf "$gen"
mkdir -p "$out/Generated" "$out/XtoolFFI/include" "$gen"
target/uniffi-bindgen/debug/uniffi-bindgen generate --library "$lib" --language swift --no-format --out-dir "$gen"
# Only what changed is written: SwiftPM compiles the bindings again when their file is newer, and that is most of a build.
put() { cmp -s "$1" "$2" || cp "$1" "$2"; }
put "$gen/morpheus_ffi.swift" "$out/Generated/morpheus_ffi.swift"
put "$gen/morpheus_ffiFFI.h" "$out/XtoolFFI/include/morpheus_ffiFFI.h"
put "$gen/morpheus_ffiFFI.modulemap" "$out/XtoolFFI/include/module.modulemap"
# SwiftPM wants a C target to have a source.
[ -f "$out/XtoolFFI/empty.c" ] || echo "// The C module of the Rust library (morpheus_ffiFFI): its header is in include/." > "$out/XtoolFFI/empty.c"
put "$lib" "$out/build/xtool/libmorpheus_ffi.a"
echo "built $out/build/xtool/libmorpheus_ffi.a"

cd "$out"
case "$mode" in
build)
    # SwiftPM with the xtool Swift SDK: a private SDK directory that points at the one xtool has.
    # A private copy of the SDK's layout (symlinks) with the clang headers of THIS Swift (the SDK's `clang` link points at the headers of the
    # Swift it was made with, which are not there): the C headers of the SDK must match the compiler that reads them.
    sdks=$PWD/build/xtool/swift-sdks
    b=$sdks/darwin.artifactbundle
    xc=Developer/Toolchains/XcodeDefault.xctoolchain/usr
    # (Made again only when the SDK changed: new links are new files to SwiftPM, which then builds everything again.)
    stamp=v4-$(cat "$sdk/darwin-sdk-version.txt")-$(readlink -f "$(command -v swiftc)")
    if [ "$(cat "$sdks/stamp" 2>/dev/null)" != "$stamp" ]; then
    rm -rf "$sdks"; mkdir -p "$b/Developer/Platforms" "$b/$xc/lib/swift"
    for f in info.json swift-sdk.json darwin-sdk-version.txt; do ln -s "$sdk/$f" "$b/$f"; done
    # The SDK's own linker and archiver are for the machine that ran `xtool setup` (aarch64 here): this machine's LLVM ones do the same work.
    mkdir -p "$b/toolset/bin"
    ln -s "$(command -v ld64.lld)" "$b/toolset/bin/ld64.lld"
    # The SDK's toolset, with our clang for C, C++ and the link (SwiftPM links through the cCompiler of the toolset).
    cat > "$b/toolset.json" <<T
{"schemaVersion": "1.0", "rootPath": "toolset/bin", "linker": {"path": "ld64.lld"}, "cCompiler": {"path": "$PWD/scripts/ios-xtool-cc.sh"}, "cxxCompiler": {"path": "$PWD/scripts/ios-xtool-cc.sh"}, "swiftCompiler": {"extraCLIOptions": ["-Xfrontend", "-enable-cross-import-overlays", "-use-ld=lld"]}}
T
    # The link goes through clang (the one beside swiftc is nix's wrapper, which adds Linux linker flags): ours.
    ln -s "$PWD/scripts/ios-xtool-cc.sh" "$b/toolset/bin/clang"
    ln -s "$(command -v llvm-libtool-darwin)" "$b/toolset/bin/libtool"
    ln -s "$(command -v dsymutil || command -v llvm-dsymutil)" "$b/toolset/bin/dsymutil"
    ln -s "$sdk/Developer/Platforms/iPhoneOS.platform" "$b/Developer/Platforms/iPhoneOS.platform"
    for f in "$sdk/$xc"/*; do [ "$(basename "$f")" = lib ] || ln -s "$f" "$b/$xc/$(basename "$f")"; done
    for f in "$sdk/$xc"/lib/*; do [ "$(basename "$f")" = swift ] || ln -s "$f" "$b/$xc/lib/$(basename "$f")"; done
    for f in "$sdk/$xc"/lib/swift/*; do [ "$(basename "$f")" = clang ] || ln -s "$f" "$b/$xc/lib/swift/$(basename "$f")"; done
    ln -s "$(dirname "$(dirname "$(readlink -f "$(command -v swiftc)")")")/lib/swift/clang" "$b/$xc/lib/swift/clang"
    echo "$stamp" > "$sdks/stamp"
    fi
    # The Observation module of the SDK (iOS 18.5, Swift 6.1) declares @Observable without the `shouldNotifyObservers` member that
    # this Swift (6.2)'s macro also writes: add it to the declaration (a copy of the interface, mapped over the SDK's with a VFS overlay).
    obs=$sysroot/usr/lib/swift/Observation.swiftmodule
    seen=$b/${sysroot#"$sdk"/}/usr/lib/swift/Observation.swiftmodule # (the path the compiler opens it by: through the bundle)
    mkdir -p build/xtool/patch
    sed 's/named(withMutation))/named(withMutation), named(shouldNotifyObservers))/' "$obs/arm64-apple-ios.swiftinterface" > build/xtool/patch/arm64-apple-ios.swiftinterface
    cat > build/xtool/patch/vfs.yaml <<Y
{ "version": 0, "case-sensitive": "true", "roots": [ { "name": "$seen", "type": "directory", "contents": [ { "name": "arm64-apple-ios.swiftinterface", "type": "file", "external-contents": "$PWD/build/xtool/patch/arm64-apple-ios.swiftinterface" } ] } ] }
Y
    # Debug by default: no optimiser, batch mode, parallel and incremental (a release build of the 900 KB of bindings took over 40 minutes on one core).
    # IOS_XTOOL_CONFIG=release for an optimised build; IOS_XTOOL_JOBS caps the compile jobs.
    # (NIX_DYNAMIC_LINKER: nix's clang wrapper would add a Linux dynamic linker to the iOS link.)
    env -u SDKROOT NIX_DYNAMIC_LINKER_x86_64_unknown_linux_gnu= nice -n 19 swift build --swift-sdks-path "$sdks" --swift-sdk arm64-apple-ios -Xswiftc -vfsoverlay -Xswiftc "$PWD/build/xtool/patch/vfs.yaml" -Xswiftc -tools-directory -Xswiftc "$b/toolset/bin" -c "${IOS_XTOOL_CONFIG:-debug}" -j "${IOS_XTOOL_JOBS:-4}"
    ;;
install)
    # The same debug/release choice as the build above (xtool dev builds with SwiftPM itself): see `xtool dev --help`.
    nice -n 19 xtool dev ${IOS_XTOOL_DEV_ARGS:-}
    ;;
*)
    echo "usage: $0 build|install" >&2
    exit 2
    ;;
esac
