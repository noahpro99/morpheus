#!/usr/bin/env bash
# The built app carries its icon (apps/ios/xtool/Morpheus.app, after `scripts/ios-xtool.sh build`), and the Xcode build has its catalog (#954).
set -euo pipefail
cd "$(dirname "$0")/../apps/ios"
app=xtool/Morpheus.app
[ -f "$app/icon.png" ] || { echo "ios icon check: $app has no icon.png (xtool.yml iconPath)" >&2; exit 1; }
strings "$app/Info.plist" | grep -q CFBundleIconFile || { echo "ios icon check: $app/Info.plist names no icon" >&2; exit 1; }
for f in icon.png icon-dark.png icon-tinted.png Contents.json; do
    [ -f "Icons/Assets.xcassets/AppIcon.appiconset/$f" ] || { echo "ios icon check: AppIcon.appiconset has no $f (scripts/ios-icon.sh)" >&2; exit 1; }
done
grep -q "ASSETCATALOG_COMPILER_APPICON_NAME: AppIcon" project.yml || { echo "ios icon check: project.yml does not name the app icon" >&2; exit 1; }
echo "ios icon check: the icon is in the bundle"
