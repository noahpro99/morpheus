#!/usr/bin/env bash
# Does the other side hear the iPhone? (#531) Alice is the iOS app in the Simbox simulator, with a voice-like test signal in place of the
# microphone (MORPHEUS_MIC_TONE=1: through the same strong noise model), in #hangout of the dev homeserver; bob is the desktop e2e app
# recording what arrives (morpheus-e2e tests/ios_call_audio.rs). Checks bob hears alice's 220 Hz voice, that muting on the iPhone silences it
# and that unmuting brings it back. Needs `just hs-up hs-seed`, the app installed in the simulator (`just ios-sim`) and the desktop e2e app
# built (`just e2e-build`, or MORPHEUS_E2E_BIN). Run it as: nix shell nixpkgs#python312 nixpkgs#vulkan-tools -c env SIM_LOCKED=1 flock -o ~/morpheus-agent-scratch/ios-sim.lock scripts/ios-call-audio.sh
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
e2e=${MORPHEUS_E2E_DIR:-$repo/../morpheus-e2e$(basename "$repo" | sed "s/^morpheus//; s/-ios$//")}
export IOS_SIM_INNER=1 PATH=$HOME/morpheus-agent-scratch/simbox/bin:$PATH SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt SIMBOX_X86SIM_BIN=$repo/scripts/ios-sim-x86sim
export MORPHEUS_REPO=$repo MORPHEUS_E2E_BIN=${MORPHEUS_E2E_BIN:-$(ls $repo/target/debug/morpheus-desktop-e2e $HOME/repos/morpheus/target/debug/morpheus-desktop-e2e 2>/dev/null | head -1)}
export IOS_CALL_DIR=$(mktemp -d)
export MORPHEUS_TEST_HOMESERVER=${MORPHEUS_TEST_HOMESERVER:-http://localhost:8008}
# #1040: refuse an app built from other code than this tree's (the one installed below, or the one NO_INSTALL leaves in place).
if [ -n "${NO_INSTALL:-}" ]; then scripts/ios-sim.sh fresh installed; else scripts/ios-sim.sh fresh built; fi
(cd "$e2e" && cargo test --test ios_call_audio -- --nocapture 2>&1 | sed 's/^/[bob] /') &
bob=$!
for _ in $(seq 1 240); do [ -e "$IOS_CALL_DIR/bob-ready" ] && break; sleep 1; done
[ -e "$IOS_CALL_DIR/bob-ready" ] || { echo "bob never joined" >&2; kill $bob 2>/dev/null || true; exit 1; }
[ -n "${NO_INSTALL:-}" ] || simbox native install iphone apps/ios/xtool/Morpheus.app >/dev/null
MORPHEUS_MIC_TONE=1 scripts/ios-sim.sh launch >/dev/null
sleep 8
python3 scripts/ios-sim-check.py call --bob
wait $bob
