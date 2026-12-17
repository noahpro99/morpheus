#!/usr/bin/env bash
# clang for the iPhone/iPad from Linux (#954): the SDK xtool holds as the sysroot and its ld64.lld as the linker. Used as the C,
# C++ and linker of the aarch64-apple-ios Rust build (scripts/ios-xtool.sh sets XTOOL_SYSROOT and XTOOL_TOOLSET_BIN).
exec "${IOS_CLANG:-clang}" -resource-dir "${IOS_CLANG_RESOURCE:-$(clang -print-resource-dir)}" --target=arm64-apple-ios18.0 -isysroot "$XTOOL_SYSROOT" -fuse-ld=lld -B "$XTOOL_TOOLSET_BIN" -Wno-unused-command-line-argument "$@"
