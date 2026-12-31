#!/usr/bin/env bash
# The iOS app built on Linux with xtool, no Xcode (#954). Usage (in `nix develop .#ios`):
#   scripts/ios-xtool.sh build     the Rust core for aarch64-apple-ios, the UniFFI bindings, and the SwiftPM build
#   scripts/ios-xtool.sh sim       the same for the simulator (aarch64-apple-ios-sim, arm64-apple-ios-simulator): apps/ios/build/xtool-sim/Morpheus.app, run by `just ios-sim` (docs/IOS.md, Simbox)
#   scripts/ios-xtool.sh release   the Release build for devices, unsigned, as an .ipa (scripts/release-ios.sh)
#   scripts/ios-xtool.sh install   the same as build, then `xtool dev`: sign with your Apple ID and install on the plugged-in device
# It uses the iOS SDK xtool already holds (XTOOL_SDK, default ~/.config/xtool/darwin.xtoolsdk); it never signs in or downloads
# Xcode.xip: `xtool setup` is the one-time step of the user (docs/IOS.md).
set -euo pipefail
cd "$(dirname "$0")/.."
mode=${1:-build}
sdk=${XTOOL_SDK:-$HOME/.config/xtool/darwin.xtoolsdk}
out=apps/ios
if [ "$mode" = sim ]; then
    target=aarch64-apple-ios-sim; plat=iPhoneSimulator; libdir=xtool-sim; rt=iossim; clang_target=arm64-apple-ios18.0-simulator
else
    target=aarch64-apple-ios; plat=iPhoneOS; libdir=xtool; rt=ios; clang_target=arm64-apple-ios18.0
fi
under=${target//-/_}

# xtool 2 keeps the SDK under Xcode.app/Contents/Developer; older ones had Developer/ at the top.
dev=$sdk/Developer; [ -d "$dev" ] || dev=$sdk/Xcode.app/Contents/Developer
sysroot=${IOS_XTOOL_SYSROOT:-}; [ -n "$sysroot" ] || sysroot=$(ls -d "$dev"/Platforms/$plat.platform/Developer/SDKs/$plat[0-9]*.sdk 2>/dev/null | sort -V | tail -n1 || true)
if [ -z "$sysroot" ]; then
    echo "no iOS SDK in $sdk: run 'xtool setup' once (it asks for your Apple ID and Xcode.xip; docs/IOS.md, 'iPad from Linux')" >&2
    exit 1
fi
scripts/ios-xtool-check.sh

# The C, C++ and Rust compilers for the device: clang against the SDK, linked with the SDK's own ld64.lld.
cc=$PWD/scripts/ios-xtool-cc.sh
export XTOOL_SYSROOT=$sysroot XTOOL_TOOLSET_BIN=$(dirname "$(command -v ld64.lld)")
export IOS_CLANG_TARGET=$clang_target MORPHEUS_IOS_LIBDIR=$libdir
export "CC_$under=$cc" "CXX_$under=$cc" "AR_$under=llvm-ar" "CARGO_TARGET_${under^^}_LINKER=$cc"
export IPHONEOS_DEPLOYMENT_TARGET=18.0
export SDKROOT=$sysroot # (cc-rs would ask xcrun for it)
# The clang runtime Xcode would have given (libclang_rt.ios.a): built from LLVM's compiler-rt source once.
[ -f "$out/build/$libdir/rt/libclang_rt.$rt.a" ] || IOS_RT_NAME=$rt IOS_LIBDIR=$libdir scripts/ios-xtool-rt.sh
export MORPHEUS_CLANG_RT_DIR=$PWD/$out/build/$libdir/rt
export "BINDGEN_EXTRA_CLANG_ARGS_$under=--target=$clang_target -isysroot $sysroot"

# A static library from the crate's rlib (the manifest's cdylib is for Android).
cargo rustc -p morpheus-ffi --lib --release --target "$target" --crate-type staticlib -- --print native-static-libs
# (CARGO_TARGET_DIR, which the e2e jobs on envy and several agent scripts set, moves cargo output out of ./target: #1072)
tdir=${CARGO_TARGET_DIR:-target}; case $tdir in /*) ;; *) tdir=$PWD/$tdir ;; esac
lib=$tdir/$target/release/libmorpheus_ffi.a
[ -f "$lib" ] || { echo "ios-xtool: cargo left no $lib" >&2; exit 1; }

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
mkdir -p "$out/build/$libdir"
put "$lib" "$out/build/$libdir/libmorpheus_ffi.a"
echo "built $out/build/$libdir/libmorpheus_ffi.a"

cd "$out"

# xtool dev (SwiftPM through the SDK xtool holds, then the link, the signing and the install) in a sandbox of ours, so ~/.config/xtool
# stays as `xtool setup` left it:
# - /usr/bin holds only coreutils (SwiftBuild calls /usr/bin/touch, which NixOS has none of);
# - the SDK's toolset/bin is replaced by a copy whose ld64.lld drops the Linux link flags nix's clang wrapper adds to every link
#   (-dynamic-linker, -L/nix/store, glibc's libresolv.so): an iOS (Mach-O) link wants none. The linker itself is this shell's lld.
box=$PWD/build/xtool/sandbox
rm -rf "$box"
mkdir -p "$box/usr-bin" "$box/toolset-bin"
core=$(dirname "$(command -v touch)")
for t in cat chmod cp env false true ln mkdir mv rm touch; do ln -s "$core/$t" "$box/usr-bin/$t"; done
for f in "$sdk"/toolset/bin/*; do
    # (copies: links would point into the directory this copy is mounted over, a loop)
    case $(basename "$f") in ld64.lld|real) ;; *) cp -L "$f" "$box/toolset-bin/$(basename "$f")" ;; esac
done
lld=$(readlink -f "$(command -v ld64.lld)")
cat > "$box/toolset-bin/ld64.lld" <<W
#!/usr/bin/env bash
a=(); skip=0
for x in "\$@"; do
    if [ \$skip = 1 ]; then skip=0; case \$x in /nix/store/*) continue ;; *) a+=("\$prev" "\$x"); continue ;; esac; fi
    case \$x in
        -dynamic-linker=*|-L/nix/store/*|-rpath=/nix/store/*|/nix/store/*.so|/nix/store/*.so.*) ;;
        -L|-rpath|-dynamic-linker) skip=1; prev=\$x ;;
        *) a+=("\$x") ;;
    esac
done
exec -a ld64.lld "$lld" "\${a[@]}"
W
chmod +x "$box/toolset-bin/ld64.lld"
# (SwiftPM and xtool keep their state in the sandbox's view of the SDK read-only: only the toolset is overlaid.)
# (CC/CXX: the shell's stdenv sets gcc, which SwiftBuild would use for the C target; the clang beside swiftc knows its flags.)
# (LD: the nix shell exports LD=ld, which SwiftBuild takes for the link tool: it ran the host's GNU ld as if it were swiftc, so a build with no cache failed at its Ld step; unset, it links with the SDK's swiftc and the toolset's ld64.lld.)
sandboxed() { local s; s=$(dirname "$(command -v swiftc)"); env -u LD -u LDPLUSPLUS CC=$s/clang CXX=$s/clang++ bwrap --dev-bind / / --ro-bind "$box/usr-bin" /usr/bin --ro-bind "$box/toolset-bin" "$sdk/toolset/bin" -- "$@"; }
# SwiftBuild has no libclang here, so a compile error lands only in serialized .dia files (#988). When the build fails, print the
# error and warning lines of every .dia newer than the build's start (file:line:col and the message are plain strings in them).
stamp=$(mktemp)
trap 'rm -f "$stamp"' EXIT
swift_diags() {
    echo "--- Swift diagnostics (from the .dia files of this build) ---" >&2
    find . -name '*.dia' -newer "$stamp" -print0 2>/dev/null | xargs -0 -r strings -n 6 |
        grep -E '(\.swift|error|warning|cannot|expected|missing|ambiguous|extra argument|no member|not a member)' |
        grep -vE '^(\$|_|/nix/)' | awk '!seen[$0]++' | head -200 >&2 || true
    echo "--- end of Swift diagnostics ---" >&2
}
build_failed() { swift_diags; exit 1; }
case "$mode" in
build)
    # Builds (SwiftPM, the link) without a device: what to run to see it compiles.
    sandboxed nice -n 19 xtool dev build ${IOS_XTOOL_BUILD_ARGS:-} || build_failed
    ;;
sim)
    # The simulator: no signing (the Simbox simulator takes an unsigned .app); build/xtool-sim holds the Rust library.
    sandboxed nice -n 19 xtool dev build --triple arm64-apple-ios-simulator ${IOS_XTOOL_BUILD_ARGS:-} || build_failed
    ;;
release)
    # The Release configuration for devices, unsigned, as a .ipa (scripts/release-ios.sh): apps/ios/xtool/Morpheus.ipa (6 minutes warm; the bindings module is one huge file the
    # release compile optimises on one core): half an hour is normal.
    sandboxed nice -n 19 xtool dev build -c release --ipa ${IOS_XTOOL_BUILD_ARGS:-} || build_failed
    ;;
install)
    # Signs in with the Apple ID of `xtool setup` and installs on the plugged-in device (USB, unlocked, trusted, Developer Mode on).
    sandboxed nice -n 19 xtool dev ${IOS_XTOOL_DEV_ARGS:-}
    ;;
*)
    echo "usage: $0 build|sim|release|install" >&2
    exit 2
    ;;
esac
