#!/usr/bin/env bash
# The iOS app in Apple's simulator on this Linux PC, through Simbox + x86sim (docs/IOS.md, "iOS simulator on this PC"). Usage:
#   scripts/ios-sim.sh up                 boot the iPhone simulator (a minute or two; no-op when it runs)
#   scripts/ios-sim.sh run                build (scripts/ios-xtool.sh sim), install, launch against the dev homeserver on :8008, signed out
#   scripts/ios-sim.sh launch             launch the installed app again (-reset: a fresh sign-in)
#   scripts/ios-sim.sh relaunch           restart it with its data kept (a picked theme, a signed-in session)
#   scripts/ios-sim.sh shot NAME          screenshot to $IOS_SIM_SHOTS/NAME.png (default ~/morpheus-agent-scratch/simbox/shots)
#   scripts/ios-sim.sh check NAME         the driver scripts/ios-sim-check.py (frames | lists | settings | signin)
#   scripts/ios-sim.sh tree               the accessibility tree as text
#   scripts/ios-sim.sh stop
# One-time setup (Simbox, the iOS runtime, NixOS notes) is in docs/IOS.md; its files live in $IOS_SIM_HOME (~/morpheus-agent-scratch/simbox).
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
home=${IOS_SIM_HOME:-$HOME/morpheus-agent-scratch/simbox}
shots=${IOS_SIM_SHOTS:-$home/shots}
dev=${IOS_SIM_DEVICE:-iphone}
bundle=dev.morpheus.ios

# simbox needs python 3.12 and vulkan-tools on the PATH; x86sim runs in appimage-run (scripts/ios-sim-x86sim); re-exec inside such a shell.
if [ -z "${IOS_SIM_INNER:-}" ]; then
    [ -x "$home/bin/simbox" ] || { echo "Simbox is not installed in $home: follow docs/IOS.md, 'iOS simulator on this PC'" >&2; exit 1; }
    export IOS_SIM_INNER=1
    exec nix shell nixpkgs#python312 nixpkgs#vulkan-tools -c "$0" "$@"
fi
export PATH=$home/bin:$PATH SSL_CERT_FILE=${SSL_CERT_FILE:-/etc/ssl/certs/ca-certificates.crt}
export SIMBOX_X86SIM_BIN=$repo/scripts/ios-sim-x86sim

phone() { "$SIMBOX_X86SIM_BIN" --phone "$dev" "$@"; }
up() { simbox status 2>/dev/null | grep -q "$dev.*running" || simbox start "$dev"; }

case "${1:-}" in
up) up ;;
stop) simbox stop "$dev" ;;
run)
    t0=$(date +%s)
    (cd "$repo" && nix develop .#ios -c scripts/ios-xtool.sh sim)
    echo "built in $(($(date +%s) - t0)) s"
    up
    simbox native install "$dev" "$repo/apps/ios/xtool/Morpheus.app"
    exec "$0" launch
    ;;
launch)
    up
    # The test hooks of the XCUITests (MorpheusTestCase.setUpWithError): the dev homeserver, a file session store, no onboarding.
    phone terminate "$bundle" >/dev/null 2>&1 || true
    phone launch --env MORPHEUS_HOMESERVER=http://localhost:8008 --env MORPHEUS_FILE_SESSION_STORE=1 --env MORPHEUS_SKIP_ONBOARDING=1 ${MORPHEUS_MIC_TONE:+--env MORPHEUS_MIC_TONE=1} ${MORPHEUS_OPEN_DELAY_MS:+--env MORPHEUS_OPEN_DELAY_MS=$MORPHEUS_OPEN_DELAY_MS} "$bundle" -reset
    ;;
relaunch)
    # The app again with its data kept (no -reset): what a restart shows.
    up
    phone terminate "$bundle" >/dev/null 2>&1 || true
    # MORPHEUS_OPEN_DELAY_MS=N holds a room's first rows back N ms (a slow network, #1007).
    phone launch --env MORPHEUS_HOMESERVER=http://localhost:8008 --env MORPHEUS_FILE_SESSION_STORE=1 --env MORPHEUS_SKIP_ONBOARDING=1 ${MORPHEUS_MIC_TONE:+--env MORPHEUS_MIC_TONE=1} ${MORPHEUS_OPEN_DELAY_MS:+--env MORPHEUS_OPEN_DELAY_MS=$MORPHEUS_OPEN_DELAY_MS} "$bundle"
    ;;
shot)
    [ -n "${2:-}" ] || { echo "usage: $0 shot NAME" >&2; exit 2; }
    mkdir -p "$shots"
    sleep "${IOS_SIM_SETTLE:-2}" # (animations settle: a shot taken while a page slides in is not the resting layout)
    simbox screenshot "$dev" -o "$shots/$2.png" >/dev/null
    echo "$shots/$2.png"
    ;;
check) shift; exec python3 "$repo/scripts/ios-sim-check.py" -d "$dev" "${1:-frames}" ;;
tree) simbox native snapshot "$dev" --text ;;
parity) shift; exec python3 "$repo/scripts/parity.py" "$@" ;;
*) echo "usage: $0 up|run|launch|relaunch|parity|shot NAME|check NAME|tree|stop" >&2; exit 2 ;;
esac
