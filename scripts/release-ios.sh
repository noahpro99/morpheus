#!/usr/bin/env bash
# The iOS app as a release file: target/release-ios/morpheus-<version>-ios-arm64-unsigned.ipa (#993)
#
# Built here with xtool, no Xcode and no Mac (docs/IOS.md): the Rust core in the cargo release profile for aarch64-apple-ios, the Swift app in
# the Release configuration, arm64, NOT signed (people sideload it with SideStore, AltStore or xtool, which sign it with their own Apple ID).
# Measured on this PC (2026-12-18): 6 minutes (5.5 min the Rust release core, about 1 min the Release Swift build); a cold target dir takes about 30 minutes.
# Run inside `nix develop .#ios` (`just release-ios`). The file is uploaded by hand like the APK (docs/releasing.md); the
# `ios-ipa.yml` workflow is only an optional fallback that builds the same file on GitHub's Macs.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "morpheus-ffi") | .version')
workspace=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
[ "$version" = "$workspace" ] || { echo "morpheus-ffi $version is not the workspace version $workspace" >&2; exit 1; }

# The app's version is the release's (xtool would otherwise say 1.0): put it in Info.plist for the build, and give the file back after.
plist=apps/ios/Info.plist
cp "$plist" "$plist.release-bak"
trap 'mv -f "$plist.release-bak" "$plist"' EXIT
build=$(echo "$version" | awk -F. '{ printf "%d", $1 * 10000 + $2 * 100 + $3 }')
sed -i "s|<key>CFBundleDisplayName</key>|<key>CFBundleShortVersionString</key>\n    <string>$version</string>\n    <key>CFBundleVersion</key>\n    <string>$build</string>\n    <key>CFBundleDisplayName</key>|" "$plist"

start=$(date +%s)
rm -f apps/ios/xtool/*.ipa
scripts/ios-xtool.sh release
ipa=$(ls apps/ios/xtool/*.ipa 2>/dev/null | head -n1 || true)
[ -n "$ipa" ] || { echo "xtool made no .ipa in apps/ios/xtool" >&2; exit 1; }
echo "built in $(( ($(date +%s) - start) / 60 )) min"

mkdir -p target/release-ios
out="target/release-ios/morpheus-$version-ios-arm64-unsigned.ipa"
cp "$ipa" "$out"
scripts/check-ipa.sh "$out" "$version"
echo "$out"
