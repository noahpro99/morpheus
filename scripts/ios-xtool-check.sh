#!/usr/bin/env bash
# The xtool build (Package.swift, xtool.yml, Info.plist) says what project.yml says (#954): CI builds from project.yml, the iPad from
# Linux from these, and a change to one without the other is caught here. Run by `just ios-xtool` and by the Linux CI lint.
set -euo pipefail
cd "$(dirname "$0")/../apps/ios"
fail=0
bad() { echo "ios xtool check: $*" >&2; fail=1; }

yml_bundle=$(sed -n 's/^ *PRODUCT_BUNDLE_IDENTIFIER: \(dev\.morpheus\.ios\)$/\1/p' project.yml | head -n1)
[ "$(sed -n 's/^bundleID: //p' xtool.yml)" = "$yml_bundle" ] || bad "xtool.yml bundleID is not project.yml's ($yml_bundle)"

target=$(sed -n 's/^ *iOS: "\(.*\)"/\1/p' project.yml)
grep -q "platforms: \[.iOS(\"$target\")\]" Package.swift || bad "Package.swift platform is not iOS $target (project.yml deploymentTarget)"

name=$(sed -n 's/^ *CFBundleDisplayName: //p' project.yml)
grep -A1 CFBundleDisplayName Info.plist | grep -q "<string>$name</string>" || bad "Info.plist CFBundleDisplayName is not $name"

# Every framework and library the Rust library needs is linked by both.
sed -n '/OTHER_LDFLAGS/,/MorpheusUITests:/p' project.yml | sed -n 's/^ *- \([A-Za-z0-9]*\)$/\1/p' | grep -vx -e framework -e Morpheus > /tmp/ios-xtool-yml.$$ || true
for f in $(cat /tmp/ios-xtool-yml.$$); do
    grep -q "linkedFramework(\"$f\")" Package.swift || bad "Package.swift does not link the framework $f (project.yml does)"
done
rm -f /tmp/ios-xtool-yml.$$
for l in c++ resolv z; do grep -q "linkedLibrary(\"$l\")" Package.swift || bad "Package.swift does not link -l$l"; done
exit $fail
