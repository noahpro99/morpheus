#!/usr/bin/env bash
# Android 15+ 16 KB page size (#783): every lib/*/*.so in the APK must have all ELF LOAD segments aligned to at least 0x4000,
# and the APK must pass `zipalign -c -P 16 -v 4` (uncompressed libs stored 16 KB-aligned). Lists every failing lib.
# usage: scripts/check-16k.sh app.apk   (needs unzip, readelf, zipalign: the android dev shell)
set -euo pipefail
apk=${1:?usage: check-16k.sh app.apk}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
unzip -q -o "$apk" 'lib/*' -d "$tmp"
fail=0; n=0
for so in "$tmp"/lib/*/*.so; do
    [ -e "$so" ] || { echo "$apk has no native libraries" >&2; exit 1; }
    n=$((n+1))
    rel=${so#"$tmp"/}
    bad=$(readelf -lW "$so" | awk '$1=="LOAD" {a=strtonum($NF); if (a < 16384) print $NF}' | sort -u | tr '\n' ' ')
    if [ -n "$bad" ]; then echo "FAIL $rel: LOAD alignment $bad(< 0x4000)"; fail=1; else echo "ok   $rel"; fi
done
zipalign=$(command -v zipalign || ls "${ANDROID_HOME:-/nonexistent}"/build-tools/*/zipalign 2>/dev/null | sort -V | tail -1)
[ -n "$zipalign" ] || { echo "zipalign not found (android dev shell)" >&2; exit 1; }
if zalign=$("$zipalign" -c -P 16 -v 4 "$apk" 2>&1); then echo "ok   zipalign -P 16"; else
    echo "FAIL zipalign -c -P 16 -v 4:"; grep -v ' OK' <<<"$zalign" | head -20; fail=1
fi
[ "$fail" = 0 ] || { echo "$apk is not 16 KB page-size compatible ($n libs checked)" >&2; exit 1; }
echo "$apk is 16 KB page-size compatible ($n libs checked)"
