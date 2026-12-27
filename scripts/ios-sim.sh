#!/usr/bin/env bash
# The iOS app in Apple's simulator on this Linux PC, through Simbox + x86sim (docs/IOS.md, "iOS simulator on this PC"). Usage:
#   scripts/ios-sim.sh up                 boot the iPhone simulator (a minute or two; no-op when it runs)
#   scripts/ios-sim.sh run                build (scripts/ios-xtool.sh sim), install, launch against the dev homeserver on :8008, signed out
#   scripts/ios-sim.sh launch             launch the installed app again (-reset: a fresh sign-in)
#   scripts/ios-sim.sh relaunch           restart it with its data kept (a picked theme, a signed-in session)
#   scripts/ios-sim.sh shot NAME          screenshot to $IOS_SIM_SHOTS/NAME.png (default ~/morpheus-agent-scratch/simbox/shots)
#   scripts/ios-sim.sh check NAME         the driver scripts/ios-sim-check.py (frames | lists | settings | signin)
#   scripts/ios-sim.sh tree               the accessibility tree as text
#   scripts/ios-sim.sh fresh [built|installed]   exit 1 unless the app was built from this tree's code now (#1040; IOS_SIM_STALE_OK=1 skips)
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

app=$repo/apps/ios/xtool/Morpheus.app
built_stamp=$repo/apps/ios/xtool/Morpheus.stamp
installed_stamp=$home/installed-$dev.stamp
now() { "$repo/scripts/ios-stamp.sh"; }
# #1040: an app built or installed from other code than this tree's tracked apps/ios + crates files (a commit or a dirty edit) is stale.
fresh() {
    [ -z "${IOS_SIM_STALE_OK:-}" ] || return 0
    local want have what f
    want=$(now)
    for what in ${*:-built installed}; do
        if [ "$what" = built ]; then f=$built_stamp; else f=$installed_stamp; fi
        have=$(head -n1 "$f" 2>/dev/null | cut -d' ' -f1 || true)
        if [ "$have" != "$want" ]; then
            echo "STALE: the $what iOS app is not built from this tree (app ${have:-has no stamp}, tree $want; $f). Run scripts/ios-sim.sh run (IOS_SIM_STALE_OK=1 skips this check)." >&2
            return 1
        fi
    done
}

phone() { "$SIMBOX_X86SIM_BIN" --phone "$dev" "$@"; }
up() { simbox status 2>/dev/null | grep -q "$dev.*running" || simbox start "$dev"; }

case "${1:-}" in
up) up ;;
stop) simbox stop "$dev" ;;
run)
    t0=$(date +%s)
    # #1040: a failed build must never leave the previous app to install: drop it and its stamps first, and stop with the build's exit code.
    stamp=$(now)
    rm -rf "$app" "$built_stamp" "$installed_stamp"
    rc=0
    (cd "$repo" && nix develop .#ios -c scripts/ios-xtool.sh sim) || rc=$?
    if [ "$rc" -ne 0 ]; then
        echo "BUILD FAILED (exit $rc): nothing installed; the Swift errors are printed above" >&2
        exit "$rc"
    fi
    [ -d "$app" ] || { echo "BUILD FAILED: the build exited 0 but left no $app; nothing installed" >&2; exit 1; }
    echo "$stamp" > "$built_stamp"
    echo "built in $(($(date +%s) - t0)) s"
    up
    simbox native install "$dev" "$app"
    echo "$stamp $repo" > "$installed_stamp"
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
fresh) shift; fresh "$@" ;;
check) shift; fresh installed; exec python3 "$repo/scripts/ios-sim-check.py" -d "$dev" "${1:-frames}" ;;
tree) simbox native snapshot "$dev" --text ;;
parity) shift; exec python3 "$repo/scripts/parity.py" "$@" ;;
*) echo "usage: $0 up|run|fresh|launch|relaunch|parity|shot NAME|check NAME|tree|stop" >&2; exit 2 ;;
esac
