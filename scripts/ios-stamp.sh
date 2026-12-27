#!/usr/bin/env bash
# A fingerprint of what the iOS app is built from (#1040): the contents of every tracked file under apps/ios and crates (plus the
# workspace manifest and toolchain), as they are on disk now, so a commit and a dirty edit both change it. scripts/ios-sim.sh writes
# it beside the built and the installed app and compares: an app whose stamp differs was built from other code.
set -euo pipefail
cd "$(dirname "$0")/.."
git ls-files -z -- apps/ios crates Cargo.toml rust-toolchain.toml rust-toolchain |
    while IFS= read -r -d '' f; do [ -f "$f" ] && printf '%s\0' "$f"; done |
    xargs -0 -r sha256sum | sha256sum | cut -c1-16
