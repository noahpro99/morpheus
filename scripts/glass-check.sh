#!/usr/bin/env bash
# Does the frosted-glass window blur what is behind it on this Mac (#1054)? A stripe backdrop
# (1-point red/blue lines, scripts/glass-backdrop.swift) is drawn behind the app's window; a screenshot
# with the backdrop alone is the baseline, and one with the glass window over it must have lost most
# of the stripes' contrast (smoothed) while keeping the colour (a purple mean, not a flat grey/black).
# MORPHEUS_BLUR_VARIANT=nsvev is the old NSVisualEffectView path, reported but never failed.
#
#   scripts/glass-check.sh path/to/Morpheus.app out-dir [variant ...]   (default variant: "")
set -uo pipefail
app="$1"; out="$2"; shift 2
variants=("$@"); [ ${#variants[@]} -eq 0 ] && variants=("")
mkdir -p "$out"
here="$(dirname "$0")"
echo "macOS $(sw_vers -productVersion) ($(sw_vers -buildVersion))" | tee "$out/os.txt"
swiftc -O "$here/glass-backdrop.swift" -o "$out/backdrop" || exit 1
swiftc -O "$here/glass-measure.swift" -o "$out/measure" || exit 1
"$out/backdrop" > "$out/backdrop.log" 2>&1 &
bd=$!
sleep 4
cat "$out/backdrop.log"
screencapture -x "$out/backdrop-only.png"
base=$("$out/measure" "$out/backdrop-only.png")
echo "backdrop alone: $base"
base_change=$(echo "$base" | sed -n 's/stripe_change=\([0-9.]*\).*/\1/p')
failed=0
for v in "${variants[@]}"; do
    name="${v:-default}"
    MORPHEUS_BLUR_VARIANT="$v" MORPHEUS_TITLEBAR_SHOT=14 MORPHEUS_TITLEBAR_SHOT_GLASS=30 MORPHEUS_DATA_DIR="$(mktemp -d)" \
        "$app/Contents/MacOS/morpheus-desktop" > "$out/app-$name.log" 2>&1 &
    pid=$!
    sleep 9
    screencapture -x "$out/glass-$name.png"
    m=$("$out/measure" "$out/glass-$name.png")
    wait "$pid" 2>/dev/null
    change=$(echo "$m" | sed -n 's/stripe_change=\([0-9.]*\).*/\1/p')
    ratio=$(awk -v a="$change" -v b="$base_change" 'BEGIN { printf "%.3f", (b > 0 ? a / b : 1) }')
    echo "variant $name: $m ratio $ratio"
    echo "$name ratio=$ratio $m" >> "$out/results.txt"
    if [ "$v" = nsvev ]; then echo "(the old NSVisualEffectView path, for comparison only)"; continue; fi
    awk -v r="$ratio" 'BEGIN { exit !(r < 0.35) }' || { echo "FAIL: variant $name does not blur (ratio $ratio, want < 0.35)"; failed=1; }
done
kill "$bd" 2>/dev/null
exit $failed
