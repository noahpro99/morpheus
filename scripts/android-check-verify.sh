#!/usr/bin/env bash
# Whether what the Android checks need from target/android-checks is all there and whole: the Kotlin bindings (at least one
# file), the host library the JVM tests load (not empty) and the WebRTC stub (see android-check-stub.sh). Exit 0 when it
# is, 1 (and what is missing on stderr) when it is not: after a cache restore that answers "build it again", before a cache
# is saved it answers "do not save this".
#
#   scripts/android-check-verify.sh [out-dir]
set -uo pipefail
cd "$(dirname "$0")/.."
out=$(realpath -m "${1:-target/android-checks}")
bad=0
[ -n "$(find "$out/kotlin" -name '*.kt' -size +0 2>/dev/null | head -n 1)" ] || { echo "verify: no Kotlin bindings in $out/kotlin" >&2; bad=1; }
[ -s "$out/lib/libmorpheus_ffi.so" ] || { echo "verify: $out/lib/libmorpheus_ffi.so is missing or empty" >&2; bad=1; }
[ -s "$out/libs/libwebrtc.jar" ] || { echo "verify: $out/libs/libwebrtc.jar is missing or empty" >&2; bad=1; }
exit $bad
