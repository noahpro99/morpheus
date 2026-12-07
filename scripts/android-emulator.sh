#!/usr/bin/env bash
# The virtual phone the Android e2e runs use: headless by default (no window, no sound), from a quick-boot
# snapshot so a restart after a crash takes seconds, not a cold boot. Does nothing when it is already up.
#
#   scripts/android-emulator.sh               start headless if none is running, wait until booted
#   scripts/android-emulator.sh --window      with a window (to watch it), no snapshot saved
#   scripts/android-emulator.sh --cold        cold boot (ignore the snapshot) and save a new one
#   scripts/android-emulator.sh --stop        stop it
#   scripts/android-emulator.sh --save        save the quick-boot snapshot from the running (idle) emulator now
#
# Second lane phone (local-run.sh --lane android2): MORPHEUS_AVD=morpheus2 MORPHEUS_EMULATOR_PORT=5556 MORPHEUS_EMULATOR_HS_PORT=8009.
# The AVD is created on first use; the debug app's homeserver 10.0.2.2:8008 is rewritten to the host's :8009 inside the phone.
# Environment: MORPHEUS_EMULATOR_PORT (default 5554, the serial is emulator-<port>),
# MORPHEUS_EMULATOR_GPU (default swiftshader_indirect: software, needs no display and no GPU driver; `host`
# works headless here too but is not faster for these tests, see docs/ANDROID.md), MORPHEUS_AVD (default morpheus).
# Only ever talks to emulator-<port> (adb -s), never to a phone.
#
# The snapshot ("headless") is saved once after the first clean boot and loaded read-only afterwards
# (-no-snapshot-save: every start begins from that clean state, and a crash cannot corrupt it). It is
# dropped and rebuilt by --cold, or when the AVD or emulator changed (the emulator then cold boots by itself).
set -euo pipefail
cd "$(dirname "$0")/.."
case "${ANDROID_SERIAL:-}" in emulator-*) port=${MORPHEUS_EMULATOR_PORT:-${ANDROID_SERIAL#emulator-}} ;; *) port=${MORPHEUS_EMULATOR_PORT:-5554} ;; esac # a plugged-in phone in ANDROID_SERIAL is never touched
serial=emulator-$port
case "${ANDROID_SERIAL:-}" in "" | emulator-*) ;; *) echo "emulator: $ANDROID_SERIAL is a real phone, nothing to start"; exit 0 ;; esac
avd=${MORPHEUS_AVD:-morpheus}
gpu=${MORPHEUS_EMULATOR_GPU:-swiftshader_indirect}
snap=headless
window=0 cold=0 stop=0 save=0
for a in "$@"; do
    case $a in
        --window) window=1 ;;
        --cold) cold=1 ;;
        --stop) stop=1 ;;
        --save) save=1 ;;
        *) echo "unknown option $a" >&2; exit 2 ;;
    esac
done

# Inside the Android shell already? If not, enter it.
if ! command -v emulator >/dev/null 2>&1 || ! command -v adb >/dev/null 2>&1; then
    exec nix develop .#android-emulator -c "$0" "$@"
fi
export LD_LIBRARY_PATH=${LD_LIBRARY_PATH:-}:/run/opengl-driver/lib
adbs() { adb -s "$serial" "$@"; }
listed() { adb devices | awk -v s="$serial" '$1 == s { found = 1 } END { exit !found }'; }
booted() { [ "$(adbs shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; }
snapdir=$HOME/.android/avd/$avd.avd/snapshots/$snap
hsport=${MORPHEUS_EMULATOR_HS_PORT:-8008}

# A second AVD (anything but `morpheus`) is made on first use, like `just android-avd` makes the first.
if [ "$avd" != morpheus ] && [ "$stop" = 0 ] && [ ! -d "$HOME/.android/avd/$avd.avd" ]; then
    echo "emulator: creating the AVD $avd"
    echo no | avdmanager create avd --force -n "$avd" -d pixel_7 -k "system-images;android-35;google_apis;x86_64" >/dev/null
    sed -i 's/^hw.ramSize=.*/hw.ramSize=4G/; s/^hw.cpu.ncore=.*/hw.cpu.ncore=8/; s/^vm.heapSize=.*/vm.heapSize=512M/; s/^hw.gpu.enabled=.*/hw.gpu.enabled=yes/; s/^hw.gpu.mode=.*/hw.gpu.mode=host/; s/^hw.keyboard=.*/hw.keyboard=yes/' "$HOME/.android/avd/$avd.avd/config.ini"
fi

# The debug app signs in at http://10.0.2.2:8008 (BuildConfig). A phone whose lane has its homeserver on another
# host port (:8009, the second Synapse) gets that address rewritten inside the phone: 10.0.2.2:8008 -> 10.0.2.2:<port>.
# (adb root for the iptables call only, then back to the normal adbd; a no-op for :8008.)
point_homeserver() {
    [ "$hsport" != 8008 ] || return 0
    adbs root >/dev/null 2>&1 || true
    adbs wait-for-device
    adbs shell iptables -t nat -C OUTPUT -p tcp -d 10.0.2.2 --dport 8008 -j DNAT --to-destination "10.0.2.2:$hsport" >/dev/null 2>&1 || adbs shell iptables -t nat -A OUTPUT -p tcp -d 10.0.2.2 --dport 8008 -j DNAT --to-destination "10.0.2.2:$hsport"
    adbs unroot >/dev/null 2>&1 || true
    adbs wait-for-device
}

if [ "$stop" = 1 ]; then
    listed && timeout 30 adb -s "$serial" emu kill >/dev/null 2>&1 || true
    for _ in $(seq 1 60); do listed || break; sleep 0.5; done
    echo "emulator: stopped"
    exit 0
fi

started=$(date +%s.%N)
ours=0
if ! listed; then
    ours=1
    mkdir -p target
    args=(${MORPHEUS_EMULATOR_ARGS:-} -avd "$avd" -port "$port" -no-audio -no-boot-anim -netdelay none -netspeed full -gpu "$gpu" -no-snapshot-save)
    [ "$window" = 1 ] || args+=(-no-window)
    if [ "$cold" = 1 ]; then
        rm -rf "$snapdir"
        args+=(-no-snapshot-load)
    elif [ -d "$snapdir" ] && [ "$window" = 0 ]; then
        args+=(-snapshot "$snap")
    else
        args+=(-no-snapshot-load)
    fi
    echo "emulator: starting ${args[*]}"
    # The emulator outlives this job: it must not inherit the job's lane locks (fds 8, 9), or the lane stays locked while it runs.
    TMPDIR=/tmp setsid nohup emulator "${args[@]}" >target/emulator-"$port".log 2>&1 </dev/null 8>&- 9>&- &
    adb start-server >/dev/null 2>&1 || true
fi

for _ in $(seq 1 360); do # up to 3 minutes
    if listed && booted; then break; fi
    sleep 0.5
done
booted || { echo "emulator: not booted after 3 minutes (see target/emulator-$port.log)" >&2; exit 1; }
# Animations run at normal speed: the slide, sheet and fade tests measure them (a snapshot taken with them off would keep that).
adbs shell settings put global window_animation_scale 1 >/dev/null 2>&1 || true
adbs shell settings put global transition_animation_scale 1 >/dev/null 2>&1 || true
adbs shell settings put global animator_duration_scale 1 >/dev/null 2>&1 || true
point_homeserver
echo "emulator: booted in $(awk -v a="$started" -v b="$(date +%s.%N)" 'BEGIN { printf "%.1f", b - a }') s ($serial)"

# First clean boot (one this script started, never somebody else's running phone): save the quick-boot snapshot (not for a windowed run).
if [ "$window" = 0 ] && { [ "$save" = 1 ] || { [ "$ours" = 1 ] && [ ! -d "$snapdir" ]; }; }; then
    sleep 15 # let the first-boot work settle before it is frozen into the snapshot
    adbs emu avd snapshot save "$snap" >target/emulator-snapshot.log 2>&1 && echo "emulator: quick-boot snapshot '$snap' saved" \
        || echo "emulator: could not save the snapshot (continuing without)" >&2
fi

# A second phone (lane android2, MORPHEUS_EMULATOR_HS_PORT=8009) reaches the second Synapse: the app's debug build asks 10.0.2.2:8008 (the host's
# main homeserver), so inside this phone that address and port are rewritten to the other port (a NAT rule in the guest, which does not
# survive a boot: it is set every time this script has the phone up).
hs_port=${MORPHEUS_EMULATOR_HS_PORT:-8008}
if [ "$hs_port" != 8008 ]; then
    adbs root >/dev/null 2>&1 || true
    for _ in $(seq 1 20); do booted && break; sleep 0.5; done
    rule=(-t nat -p tcp -d 10.0.2.2 --dport 8008 -j DNAT --to-destination 10.0.2.2:"$hs_port")
    if adbs shell iptables -t nat -C OUTPUT "${rule[@]:2}" >/dev/null 2>&1; then :; else
        adbs shell iptables -t nat -A OUTPUT "${rule[@]:2}"
    fi
    echo "emulator: $serial reaches 10.0.2.2:8008 as :$hs_port"
fi
