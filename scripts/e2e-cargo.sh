#!/usr/bin/env bash
# Runs `cargo test` for the end-to-end tests, which live in the private repo
# noahpro99/morpheus-e2e (checked out next to this one, or at
# $MORPHEUS_E2E_DIR). Builds into this repo's target/ and tells the tests
# where this repo is. Usage: scripts/e2e-cargo.sh [cargo test arguments]
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
name=$(basename "$repo")
dir=${MORPHEUS_E2E_DIR:-$repo/../morpheus-e2e${name#morpheus}} # morpheus-android uses ../morpheus-e2e-android
if [ ! -f "$dir/Cargo.toml" ]; then
    echo "The end-to-end tests are in a private repo that is not checked out at $dir." >&2
    echo "Clone it next to this one (git clone git@github.com:noahpro99/morpheus-e2e.git ../morpheus-e2e)" >&2
    echo "or set MORPHEUS_E2E_DIR to where it is. Only people with access to it can run them." >&2
    exit 1
fi
"$repo/scripts/e2e-link.sh"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$repo/target}
export MORPHEUS_REPO=$repo
# A run that runs no test fails: a test name that matches nothing (a typo, or the test in another checkout's
# e2e repo) otherwise reads "ok. 0 passed" and is taken for a pass.
log=$(mktemp)
trap 'rm -f "$log"' EXIT
# Every test run gets an audio server of its own (#845): a call test must
# never open the developer's microphone and speakers, a screen-share test
# never captures the session's sound, and nothing left behind may reach the
# session (scripts/private-audio.sh puts the session back if it does).
# A build of the tests (`--no-run`) needs no audio.
runner=()
case " $* " in *" --no-run "*) ;; *) runner=("$repo/scripts/private-audio.sh" run --) ;; esac
set +e
"${runner[@]}" cargo test --manifest-path "$dir/Cargo.toml" "$@" 2>&1 | tee "$log"
rc=${PIPESTATUS[0]}
set -e
[ "$rc" -ne 0 ] && exit "$rc"
case " $* " in *" --no-run "*) exit 0 ;; esac # a build of the tests only
if ! grep -qE '^running [1-9][0-9]* tests?$' "$log"; then
    echo "e2e-cargo: no test ran (the name or file matched nothing in $dir): failing" >&2
    exit 1
fi
