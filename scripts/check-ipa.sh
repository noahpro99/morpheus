#!/usr/bin/env bash
# Checks a release .ipa (#993): Payload/Morpheus.app with the app's icon, the release's version, an arm64 binary, no provisioning profile, no test hooks.
# The test hooks (pause_sync / continue_sync) exist only with the core's `test-hooks` feature, which the release profile leaves out; the control: the same
# search must find resume_sync (a shipped call) in the binary, so an empty result cannot come from a search that sees nothing.
# usage: scripts/check-ipa.sh file.ipa version
set -euo pipefail
ipa=${1:?usage: check-ipa.sh file.ipa version}
version=${2:?usage: check-ipa.sh file.ipa version}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
unzip -q "$ipa" -d "$tmp"
app=$tmp/Payload/Morpheus.app
fail() { echo "$ipa: $*" >&2; exit 1; }
[ -d "$app" ] || fail "no Payload/Morpheus.app"
[ -f "$app/Morpheus" ] || fail "no Morpheus executable"
[ -f "$app/Info.plist" ] || fail "no Info.plist"
# The icon: xtool ships icon.png named by CFBundleIconFile; the Xcode build (CI) an asset catalogue with AppIcon files.
{ [ -f "$app/icon.png" ] && strings "$app/Info.plist" | grep -q CFBundleIconFile; } || { ls "$app" | grep -q "^AppIcon" && [ -f "$app/Assets.car" ]; } || fail "no app icon (icon.png named by CFBundleIconFile, or AppIcon files and Assets.car)"
LC_ALL=C grep -qaP "(^|[^0-9.])${version//./\\.}($|[^0-9.])" "$app/Info.plist" || fail "Info.plist does not say version $version"
head -c 4 "$app/Morpheus" | od -An -tx1 | tr -d ' \n' | grep -qE 'cffaedfe|cafebabe' || fail "the executable is not a Mach-O"
# Mach-O 64-bit header: cputype 0x0100000c is arm64.
od -An -tx1 -j4 -N4 "$app/Morpheus" | tr -d ' \n' | grep -q '0c000001' || fail "the executable is not arm64"
# Unsigned: no provisioning profile, so no Apple ID identity is embedded (xtool leaves an ad-hoc _CodeSignature; the sideloader replaces it).
[ ! -e "$app/embedded.mobileprovision" ] || fail "it carries a provisioning profile: a release .ipa is unsigned"
bin=$(strings "$app/Morpheus")
grep -qi 'resume_sync' <<<"$bin" || fail "control failed: no resume_sync in the binary"
if grep -qiE 'pause_sync|continue_sync' <<<"$bin"; then fail "it carries the test hooks (pause_sync/continue_sync)"; fi
# The debug-only bridge (TestBridge.swift, #971) is #if DEBUG: its marker string, its sampler and its socket must not be in a release.
if grep -qE "MorpheusTestBridge|sample_start|older_delay|preview_fixture|image_delay" <<<"$bin"; then fail "it carries the debug test bridge (MorpheusTestBridge)"; fi
echo "ok: $ipa is Morpheus $version, arm64, unsigned (no provisioning profile), no test hooks, no test bridge, $(du -h "$ipa" | cut -f1)"
