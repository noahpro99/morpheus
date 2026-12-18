#!/usr/bin/env bash
# clang for the iPhone/iPad from Linux (#954): the SDK xtool holds as the sysroot and its ld64.lld as the linker. Used as the C,
# C++ and linker of the aarch64-apple-ios Rust build (scripts/ios-xtool.sh sets XTOOL_SYSROOT and XTOOL_TOOLSET_BIN).
# (NAN and INFINITY: LLVM 21's float.h no longer defines them for the SDK's math.h, which leaves them to it when modules are on: webrtc-sys's headers use NAN.)
exec "${IOS_CLANG:-clang}" -DNAN='__builtin_nanf("0x7fc00000")' -DINFINITY='__builtin_inff()' -resource-dir "${IOS_CLANG_RESOURCE:-$(clang -print-resource-dir)}" --target=${IOS_CLANG_TARGET:-arm64-apple-ios18.0} -isysroot "$XTOOL_SYSROOT" -fuse-ld=lld -B "$XTOOL_TOOLSET_BIN" -Wno-unused-command-line-argument "$@"
