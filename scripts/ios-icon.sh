#!/usr/bin/env bash
# The iOS app icon (apps/ios/Icons/Assets.xcassets/AppIcon.appiconset and apps/ios/Icons/icon.png), rendered from the desktop mark
# (apps/desktop/icons/icon.svg: the Morpheus mark in the accent on the rail colour), the way Android's adaptive icon lays it out: the mark inside the
# safe zone on the app's dark surface. iOS rounds the corners itself, so the square is full bleed. Three looks: any (the mark on the dark surface),
# dark (the mark on transparent) and tinted (the mark in grey on black, which the system tints). Regenerate with `scripts/ios-icon.sh`.
set -euo pipefail
cd "$(dirname "$0")/.."
src=apps/desktop/icons/icon.svg
set=apps/ios/Icons/Assets.xcassets/AppIcon.appiconset
mkdir -p "$set" apps/ios/Icons
work=$(mktemp -d)
mark=$(sed -n '/<g transform/,/<\/g>/p' "$src")
svg() { # background fill (or none), mark colour replacement, output
    local back=$1 colour=$2 out=$3
    {
        echo '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">'
        [ "$back" = none ] || echo "<rect width=\"1024\" height=\"1024\" fill=\"$back\"/>"
        # (the desktop mark is sized for macOS's 824 px icon grid; iOS is full bleed, so it is larger here: about 77% of the width)
        echo "$mark" | sed "s/#7C8CFF/$colour/g; s/scale(1.45)/scale(2.0)/"
        echo '</svg>'
    } > "$work/$(basename "$out").svg"
    nix run nixpkgs#resvg -- -w 1024 -h 1024 "$work/$(basename "$out").svg" "$out"
}
svg '#0D0F14' '#7C8CFF' "$set/icon.png"
svg none '#7C8CFF' "$set/icon-dark.png"
svg '#000000' '#BBBBBB' "$set/icon-tinted.png"
cp "$set/icon.png" apps/ios/Icons/icon.png
cat > "$set/Contents.json" <<'JSON'
{
  "images" : [
    { "filename" : "icon.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" },
    { "appearances" : [ { "appearance" : "luminosity", "value" : "dark" } ], "filename" : "icon-dark.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" },
    { "appearances" : [ { "appearance" : "luminosity", "value" : "tinted" } ], "filename" : "icon-tinted.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" }
  ],
  "info" : { "author" : "xcode", "version" : 1 }
}
JSON
echo '{ "info" : { "author" : "xcode", "version" : 1 } }' > apps/ios/Icons/Assets.xcassets/Contents.json
rm -rf "$work"
echo "wrote $set"
