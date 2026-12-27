#!/usr/bin/env bash
# A fingerprint of what the iOS app is built from (#1040): the contents of every tracked file under apps/ios and crates (plus the
# workspace manifest and toolchain), as they are on disk now, so a commit and a dirty edit both change it. scripts/ios-sim.sh writes
# it beside the built and the installed app and compares: an app whose stamp differs was built from other code.
# A tree without .git (the job trees rsynced to envy) lists the same folders with find, minus the build output.
set -euo pipefail
cd "$(dirname "$0")/.."
list() {
    if git rev-parse --git-dir >/dev/null 2>&1; then
        git ls-files -z -- apps/ios crates Cargo.toml rust-toolchain.toml rust-toolchain
    else
        find apps/ios crates Cargo.toml rust-toolchain.toml rust-toolchain -type f -not -path '*/xtool/*' -not -path '*/target/*' -not -path '*/.build/*' -print0 2>/dev/null | sort -z || true
    fi
}
list |
    while IFS= read -r -d '' f; do [ -f "$f" ] && printf '%s\0' "$f"; done |
    xargs -0 -r sha256sum | sha256sum | cut -c1-16
