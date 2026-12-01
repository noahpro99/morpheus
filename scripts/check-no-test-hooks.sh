#!/usr/bin/env bash
# Refuses an APK that carries the test hooks (pause_sync / continue_sync, #647): they exist only with the core's `test-hooks`
# feature, which a release profile build leaves out. The control: the same search must find resume_sync (a shipped call) in the
# library and in the dex, so an empty result cannot come from a search that sees nothing.
# usage: scripts/check-no-test-hooks.sh app.apk
set -euo pipefail
apk=${1:?usage: check-no-test-hooks.sh app.apk}
libs=$(unzip -p "$apk" 'lib/*/libmorpheus_ffi.so' | strings)
dex=$(unzip -p "$apk" 'classes*.dex' | strings)
[ -n "$libs" ] || { echo "$apk has no libmorpheus_ffi.so" >&2; exit 1; }
grep -qi 'resume_sync' <<<"$libs" || { echo "control failed: no resume_sync in the library of $apk" >&2; exit 1; }
grep -q 'resumeSync' <<<"$dex" || { echo "control failed: no resumeSync in the dex of $apk" >&2; exit 1; }
if grep -qiE 'pause_sync|continue_sync' <<<"$libs" || grep -qiE 'pauseSync|continueSync' <<<"$dex"; then
    echo "$apk carries the test hooks (pause_sync/continue_sync): it was not built with the release profile" >&2
    exit 1
fi
echo "no test hooks in $apk"
