#!/usr/bin/env bash
# What the Android checks that never run the app need (lint, detekt, the JVM tests): the Kotlin
# bindings of crates/ffi and the one WebRTC class the app names. Nothing is cross-built: the
# bindings are read from the HOST build of the library (they are the same on every target), and
# libwebrtc.jar is a one-class stub (the real one comes with the Android build of crates/call,
# which these checks never call).
#
#   scripts/android-check-prep.sh [out-dir]    # default target/android-checks
#
# Then: gradle -PrustPrebuilt=<out-dir> ... (`just android-lint` does both).
set -euo pipefail
cd "$(dirname "$0")/.."

out=$(realpath -m "${1:-target/android-checks}")
mkdir -p "$out/kotlin" "$out/libs"

profile=${ANDROID_CHECK_PROFILE:-debug}   # CI builds release: the Linux cache is a release one
tdir=${CARGO_TARGET_DIR:-target}   # the lanes build into their own CARGO_TARGET_DIR, not ./target
flags=(); [ "$profile" = release ] && flags=(--release)
# (The debug bridge, which the lint and the JVM tests compile, calls the test hooks.)
cargo build -p morpheus-ffi "${flags[@]}" --features test-hooks
cargo run -q "${flags[@]}" -p morpheus-ffi --features bindgen,test-hooks --bin uniffi-bindgen -- \
    generate --library "$tdir/$profile/libmorpheus_ffi.so" --language kotlin --no-format --out-dir "$out/kotlin"

# The tests load the library itself (the colour helpers) through JNA.
mkdir -p "$out/lib" && cp "$tdir/$profile/libmorpheus_ffi.so" "$out/lib/"

scripts/android-check-stub.sh "$out"
echo "android checks prepared in $out"
