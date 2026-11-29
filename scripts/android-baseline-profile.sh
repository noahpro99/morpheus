#!/usr/bin/env bash
# Records the app's baseline profile from what ART has just profiled on the phone (the lane's ANDROID_SERIAL): run the flows against the
# non-minified build first (`just android-native-build-phone-gen`, then the flows with MORPHEUS_APK=target/phone-apk-gen/app-debug.apk), then this.
# Writes apps/android/app/src/main/baseline-prof.txt in the profile text format (the app's names, which R8 rewrites for the release build).
set -euo pipefail
pkg=dev.morpheus.mobile.debug
out=${1:-apps/android/app/src/main/baseline-prof.txt}
pid=$(adb shell pidof "$pkg" | tr -d '\r' | awk '{print $1}')
[ -n "$pid" ] || { echo "the app is not running: run the flows first" >&2; exit 1; }
# ART saves the profile of a running app on SIGUSR1.
adb shell "kill -SIGUSR1 $pid" 2>/dev/null || true  # (not permitted for a build that is not debuggable: ART saves the profile on its own every little while)
sleep 5
adb shell cmd package dump-profiles "$pkg" >/dev/null || true
sleep 2
tmp=$(mktemp)
adb shell "cat /data/misc/profman/$pkg-primary.prof.txt" > "$tmp" || true
[ -s "$tmp" ] || { echo "no profile text: dump-profiles wrote nothing readable on this phone" >&2; exit 2; }
grep -E '^(H|S|P|L)' "$tmp" | grep -E 'dev/morpheus|uniffi|androidx|kotlin|com/sun/jna' > "$out" || cp "$tmp" "$out"
echo "wrote $out: $(wc -l < "$out") lines"
