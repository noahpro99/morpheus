#!/usr/bin/env bash
# The one WebRTC class the app names, as a stub jar for the Android checks that never run a call (lint, detekt, the JVM
# tests): written fresh every run (two seconds) and never taken from a cache, because a cached jar that came back empty
# or half written failed the whole run twice (Gradle's IdentityTransform on libwebrtc.jar, #358). Checked before it is
# used: it exists, it is not empty, and it holds the class.
#
#   scripts/android-check-stub.sh [out-dir]    # default target/android-checks
set -euo pipefail
cd "$(dirname "$0")/.."

out=$(realpath -m "${1:-target/android-checks}")
mkdir -p "$out/libs"

stub=$(mktemp -d)
trap 'rm -rf "$stub"' EXIT
mkdir -p "$stub/src/livekit/org/webrtc" "$stub/classes"
cat > "$stub/src/livekit/org/webrtc/ContextUtils.java" <<'J'
package livekit.org.webrtc;
public class ContextUtils {
    public static void initialize(Object applicationContext) {}
}
J
javac -d "$stub/classes" "$stub/src/livekit/org/webrtc/ContextUtils.java"
rm -f "$out/libs/libwebrtc.jar"
(cd "$stub/classes" && jar cf "$stub/libwebrtc.jar" .)
cp "$stub/libwebrtc.jar" "$out/libs/libwebrtc.jar"

[ -s "$out/libs/libwebrtc.jar" ] || { echo "android-check-stub: $out/libs/libwebrtc.jar is missing or empty" >&2; exit 1; }
jar tf "$out/libs/libwebrtc.jar" | grep -qx 'livekit/org/webrtc/ContextUtils.class' \
    || { echo "android-check-stub: the jar does not hold livekit/org/webrtc/ContextUtils.class" >&2; exit 1; }
echo "android check stub ready: $out/libs/libwebrtc.jar"
