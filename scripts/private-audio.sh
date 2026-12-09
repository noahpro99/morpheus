#!/usr/bin/env bash
# A private audio server for test runs (#845).
#
# Test runs must never touch the developer's own PipeWire/PulseAudio: call
# tests open a real microphone and speakers, the screen-share sound tests
# capture every app's playback, and a leaked module-null-sink or an app's
# automatic gain leaves the session wrecked (wrong volumes, stray nodes) long
# after the run. This starts a server of the run's own -- pipewire,
# wireplumber and pipewire-pulse in a throwaway runtime dir, with its own
# D-Bus, its own homes, no access to the real sound cards, a null sink as the
# speakers and a virtual source as the microphone -- and points the test
# process (and every app it launches) at it:
#
#   PIPEWIRE_REMOTE=<dir>/pipewire-0  PULSE_SERVER=unix:<dir>/pulse/native
#
# Nothing about the session is changed for the run. XDG_RUNTIME_DIR is left
# alone (the screen-share portal and everything else still work), so a test
# can still ask the session's server anything it likes by dropping the two
# variables above (`env -u PIPEWIRE_REMOTE -u PULSE_SERVER pw-dump`).
#
# As a safety net (the user's ask), every run -- also on Ctrl-C, kill or a
# crashed test --
#   * compares the session's nodes and modules with the snapshot taken before
#     it started, and reports what changed,
#   * unloads any test null sink/module left behind by name,
#   * puts the session's default sink and source volumes (and mute) back as
#     they were before the run (WebRTC's gain and the app's volume handling
#     can change them),
#   * kills the run's own private server.
# Leftovers of earlier runs (killed before their cleanup) are killed at the
# start; a private server whose run is still alive (another lane) is left
# alone.
#
# Usage:
#   scripts/private-audio.sh run -- <command...>   # run inside a private server
#   scripts/private-audio.sh self-test             # start one, play and record
#                                                  # on it, check the session is
#                                                  # untouched, tear it down
#
# Linux only: elsewhere (macOS, Windows) the command runs unchanged.
set -euo pipefail

linux=1
[ "$(uname -s)" = "Linux" ] || linux=0

# A short base in /tmp, never $TMPDIR: nested nix shells make $TMPDIR long, and the server's socket path (this dir +
# /pipewire-0) must fit a Unix socket's 108 bytes ("File name too long" otherwise).
run_user=/tmp/morpheus-pa-$(id -u)
sink=morpheus-test-sink
source_name=morpheus-test-source

say() { printf 'private-audio: %s\n' "$*" >&2; }

# Anything that talks to the developer's own server must not inherit ours.
session() { env -u PIPEWIRE_REMOTE -u PULSE_SERVER -u PULSE_RUNTIME_PATH "$@"; }

# The nodes and modules a server has, by name: a stable description to compare
# two moments by (ids change, names do not).
objects() { # objects <command that runs pw-dump>
    "$@" pw-dump 2>/dev/null | jq -r '
        .[] | select(.type == "PipeWire:Interface:Node" or .type == "PipeWire:Interface:Module")
        | "\(.type | split(":") | last) \(.info.props["node.name"] // .info.props["module.name"] // "?")"
    ' 2>/dev/null | sort
}
session_objects() { objects session; }
private_objects() { objects env "PIPEWIRE_REMOTE=$dir/pipewire-0"; }

private_dump() { env "PIPEWIRE_REMOTE=$dir/pipewire-0" pw-dump 2>/dev/null; }

has() { # has <command>: is that command on PATH?
    command -v "$1" >/dev/null 2>&1
}

# The session-bus config that goes with the dbus on PATH. dbus-run-session from
# a nix profile looks in /etc/dbus-1/session.conf, which a nix sandbox, WSL2 or
# a CI container need not have -- there it exits before running anything, which
# is why the server never came up on Gwen's laptop (#845). The config shipped
# next to the daemon always matches it.
bus_config() {
    local daemon conf
    daemon=$(command -v dbus-daemon 2>/dev/null || true)
    [ -n "$daemon" ] || return 1
    conf=$(dirname "$daemon")/../share/dbus-1/session.conf
    [ -r "$conf" ] || return 1
    printf '%s\n' "$conf"
}

# The session's default sink/source volumes, one "<device> Volume: x [MUTED]"
# line each ("wpctl get-volume"'s own output), for the safety net.
volumes() {
    has wpctl || return 0
    for what in @DEFAULT_AUDIO_SINK@ @DEFAULT_AUDIO_SOURCE@; do
        local line=""
        line=$(session wpctl get-volume "$what" 2>/dev/null | tr -s ' ' || true)
        [ -n "$line" ] && printf '%s %s\n' "$what" "$line"
    done
    return 0
}

# --- leftovers of runs that were killed before they could clean up ---------

# Every process carrying our marker: "<pid> <dir>".
marked() {
    local environ pid d
    for environ in /proc/[0-9]*/environ; do
        pid=${environ#/proc/}
        pid=${pid%/environ}
        [ -r "$environ" ] || continue
        d=$(cat "$environ" 2>/dev/null | tr '\0' '\n' | sed -n 's/^MORPHEUS_PRIVATE_AUDIO=//p')
        [ -n "$d" ] && printf '%s %s\n' "$pid" "$d"
    done
    return 0
}

# The run that made a private dir is the pid its name ends in.
owner_alive() { [ -d "/proc/${1##*.}" ]; }

kill_leftovers() {
    local pid d
    while read -r pid d; do
        [ -n "${pid:-}" ] || continue
        owner_alive "$d" && continue # another lane's run: leave it be
        say "killing a private audio process left by an earlier run (pid $pid)"
        kill -TERM "$pid" 2>/dev/null || true
    done < <(marked)
    for d in "$run_user".*; do
        [ -d "$d" ] || continue
        owner_alive "$d" && continue
        rm -rf "$d"
    done
    # One last pass for what ignored SIGTERM.
    while read -r pid d; do
        [ -n "${pid:-}" ] || continue
        owner_alive "$d" && continue
        kill -KILL "$pid" 2>/dev/null || true
    done < <(marked)
    return 0
}

# --- the private server ---------------------------------------------------

start() {
    server=
    mkdir -p "$dir" \
        "$dir/config/wireplumber/wireplumber.conf.d" \
        "$dir/config/pipewire/pipewire-pulse.conf.d" \
        "$dir/data" "$dir/state" "$dir/cache"
    chmod 700 "$dir"

    # WirePlumber would otherwise open the real sound cards (and take their
    # D-Bus names on the session bus): the private graph gets no hardware.
    cat >"$dir/config/wireplumber/wireplumber.conf.d/99-private.conf" <<'CONF'
wireplumber.profiles = {
  main = {
    monitor.alsa = disabled
    monitor.alsa-seq = disabled
    monitor.bluetooth = disabled
    monitor.libcamera = disabled
  }
}
CONF

    # The speakers: a null sink. The microphone: a virtual source of it (the
    # null sink's own monitor is no use here: it is not a node a client can
    # open as a microphone).
    cat >"$dir/config/pipewire/pipewire-pulse.conf.d/10-morpheus-test.conf" <<CONF
pulse.cmd = [
  { cmd = "load-module" args = "module-null-sink sink_name=$sink rate=48000 channels=2 sink_properties=device.description=Morpheus-test-sink" }
  { cmd = "load-module" args = "module-virtual-source source_name=$source_name master=$sink.monitor" }
]
CONF

    # Its own bus: pipewire-pulse owns "org.pulseaudio.Server" and wireplumber
    # the device reservations there, never on the session's bus.
    local start_servers='
        set -e
        export XDG_RUNTIME_DIR="$1" XDG_CONFIG_HOME="$1/config" XDG_DATA_HOME="$1/data" \
            XDG_STATE_HOME="$1/state" XDG_CACHE_HOME="$1/cache" \
            MORPHEUS_PRIVATE_AUDIO="$1"
        pipewire >>"$1/server.log" 2>&1 &
        for _ in $(seq 200); do [ -S "$1/pipewire-0" ] && break; sleep 0.05; done
        [ -S "$1/pipewire-0" ] || exit 1
        wireplumber >>"$1/server.log" 2>&1 &
        pipewire-pulse >>"$1/server.log" 2>&1 &
        wait
    '

    # Starts the servers with a bus of the run's own, or (bus=no) with no bus
    # at all rather than the session's; returns once both sockets are up.
    launch() { # launch <yes|no: a bus of the run's own>
        local prefix=() conf
        has setsid && prefix=(setsid)
        if [ "$1" = yes ] && conf=$(bus_config); then
            prefix+=(dbus-run-session "--config-file=$conf" --)
        elif [ "$1" = yes ] && has dbus-run-session; then
            prefix+=(dbus-run-session --)
        else
            # Not on the developer's bus either.
            [ "$1" = yes ] && say "no dbus-run-session to give the server a bus of its own"
            prefix+=(env -u DBUS_SESSION_BUS_ADDRESS)
        fi
        printf -- '--- private-audio: starting the servers (%s) ---\n' \
            "$([ "$1" = yes ] && echo "bus of its own" || echo "no bus")" >>"$dir/server.log"
        "${prefix[@]}" bash -c "$start_servers" private-audio "$dir" >>"$dir/server.log" 2>&1 &
        server=$!
        for _ in $(seq 400); do
            [ -S "$dir/pipewire-0" ] && [ -S "$dir/pulse/native" ] && return 0
            kill -0 "$server" 2>/dev/null || return 1
            sleep 0.05
        done
        return 1
    }

    # The log exists from the start, so a failed launch always says why.
    : >"$dir/server.log"
    if ! launch yes; then
        stop
        # A machine without a session bus of its own (nix sandbox, WSL2, CI)
        # still gets its private server, just without the bus (#845).
        if [ -s "$dir/server.log" ] && grep -qi "dbus\|message bus" "$dir/server.log"; then
            say "the private server's own D-Bus could not start; starting it without one"
            launch no || true
        fi
    fi
    if [ ! -S "$dir/pipewire-0" ] || [ ! -S "$dir/pulse/native" ]; then
        say "the private audio server did not start (a test run must have a server of its own: #845). $dir/server.log:"
        if [ -s "$dir/server.log" ]; then
            tail -30 "$dir/server.log" >&2
        else
            say "  empty: the servers never ran (is pipewire/setsid on PATH?)"
        fi
        return 1
    fi

    export PIPEWIRE_REMOTE="$dir/pipewire-0"
    export PULSE_SERVER="unix:$dir/pulse/native"
    export PULSE_RUNTIME_PATH="$dir/pulse"
    export MORPHEUS_PRIVATE_AUDIO="$dir"
    export MORPHEUS_PRIVATE_AUDIO_SNAPSHOT="$dir/session-before.json"
    export MORPHEUS_PRIVATE_AUDIO_VOLUMES="$dir/volumes-before"

    for _ in $(seq 300); do
        private_objects | grep -qx "Node $sink" &&
            private_objects | grep -q "^Node output\.$source_name$" && break
        sleep 0.05
    done
    if ! private_objects | grep -qx "Node $sink"; then
        say "the private server has no null sink:"
        tail -20 "$dir/server.log" >&2 || true
        return 1
    fi

    # Both are the run's defaults, whatever WirePlumber would pick.
    local id
    id=$(private_dump | jq -r --arg n "$sink" '.[] | select(.info.props["node.name"] == $n) | .id' | head -n1)
    [ -n "$id" ] && wpctl set-default "$id" >/dev/null 2>&1 || true
    id=$(private_dump | jq -r --arg n "output.$source_name" '.[] | select(.info.props["node.name"] == $n) | .id' | head -n1)
    [ -n "$id" ] && wpctl set-default "$id" >/dev/null 2>&1 || true
    say "a private server is up: $dir (speakers $sink, microphone $source_name)"
}

stop() {
    [ -n "${server:-}" ] || return 0
    kill -TERM -- "-$server" 2>/dev/null || true
    for _ in $(seq 40); do
        kill -0 "$server" 2>/dev/null || break
        sleep 0.05
    done
    kill -KILL -- "-$server" 2>/dev/null || true
    wait "$server" 2>/dev/null || true
    server=
    return 0
}

# --- the safety net: the session back as it was ---------------------------

# Test sinks/modules of ours found on the session's server (a run that leaked
# one, or a panicking test): destroyed by name.
unload_test_modules() {
    local id
    has pw-cli || return 0
    for id in $(session pw-dump 2>/dev/null | jq -r '
        .[] | select(.type == "PipeWire:Interface:Node")
        | select((.info.props["node.name"] // "") | test("^morpheus[-_]test"))
        | .id
    ' 2>/dev/null); do
        say "unloading a test node left on the session (id $id)"
        session pw-cli destroy "$id" >/dev/null 2>&1 || true
    done
    for id in $(session pw-dump 2>/dev/null | jq -r '
        .[] | select(.type == "PipeWire:Interface:Module")
        | select((.info.props["module.arguments"] // .info.props["module.args"] // "") | test("morpheus[-_]test"))
        | .id
    ' 2>/dev/null); do
        say "unloading a test module left on the session (id $id)"
        session pw-cli destroy "$id" >/dev/null 2>&1 || true
    done
    return 0
}

restore_volumes() {
    [ -s "${dir:-}/volumes-before" ] || return 0
    has wpctl || return 0
    local what line value mute current wanted
    while read -r what line value mute; do
        [ -n "${what:-}" ] || continue
        [ -n "${value:-}" ] || continue
        wanted="$line $value"
        [ -n "${mute:-}" ] && wanted="$wanted $mute"
        current=$(session wpctl get-volume "$what" 2>/dev/null | tr -s ' ' || true)
        [ "$current" = "$wanted" ] && continue # a run must not touch what it did not change
        say "putting $what back to $value${mute:+ $mute}"
        if [ "${mute:-}" = "[MUTED]" ]; then
            session wpctl set-mute "$what" 1 >/dev/null 2>&1 || true
        else
            session wpctl set-mute "$what" 0 >/dev/null 2>&1 || true
        fi
        session wpctl set-volume "$what" "$value" >/dev/null 2>&1 || true
    done <"$dir/volumes-before"
    return 0
}

# Reports (does not fail: the run's own result is what matters) a session that
# differs from the snapshot before the run.
check_session() {
    [ -s "${dir:-}/session-before.txt" ] || return 0
    local before after
    before=$(cat "$dir/session-before.txt")
    after=$(session_objects)
    [ "$before" = "$after" ] && return 0
    say "the session's PipeWire is not as it was before this run:"
    diff <(printf '%s\n' "$before") <(printf '%s\n' "$after") | sed 's/^/  /' >&2 || true
    return 0
}

# --- the run --------------------------------------------------------------

cleaned=0
cleanup() {
    [ "$cleaned" = 1 ] && return 0
    cleaned=1
    stop
    if [ -n "${dir:-}" ]; then
        restore_volumes
        unload_test_modules
        check_session
        rm -rf "$dir"
        dir=
    fi
    return 0
}

# Start one, play and record on it, check the session is untouched.
self_test() {
    local rec="$dir/self-test.raw" bytes status=0
    head -c $((48000 * 2 * 4)) /dev/zero >"$dir/silence.raw"
    pw-play --raw --rate 48000 --channels 2 --format f32 "$dir/silence.raw" >"$dir/play.log" 2>&1 &
    local play=$!
    for _ in $(seq 60); do
        pw-dump 2>/dev/null | jq -e 'any(.[]; .info.props["media.class"] == "Stream/Output/Audio")' >/dev/null && break
        sleep 0.05
    done
    if ! pw-dump 2>/dev/null | jq -e 'any(.[]; .info.props["media.class"] == "Stream/Output/Audio")' >/dev/null; then
        say "self-test: no playback stream on the private server:"
        tail -5 "$dir/play.log" >&2 || true
        status=1
    else
        say "self-test: a playback stream is running on the private server"
    fi
    pw-record --raw --rate 48000 --channels 1 --format f32 "$rec" >/dev/null 2>&1 &
    local record=$!
    sleep 1.5
    kill "$play" "$record" 2>/dev/null || true
    wait "$play" "$record" 2>/dev/null || true
    bytes=$(stat -c%s "$rec" 2>/dev/null || echo 0)
    say "self-test: recorded $bytes bytes from the private microphone"
    if [ "$bytes" -le 0 ]; then
        say "self-test: the private microphone gave nothing"
        status=1
    fi
    return "$status"
}

main() {
    local status=0
    case "${1:-}" in
    self-test) ;;
    run)
        shift
        [ "${1:-}" = "--" ] && shift
        [ "$#" -gt 0 ] || { say "run -- <command...>"; exit 2; }
        ;;
    *)
        say "usage: $0 run -- <command...> | $0 self-test"
        exit 2
        ;;
    esac

    if [ "$linux" = 0 ]; then
        # macOS, Windows: no pipewire packaging to rely on; nothing to isolate.
        [ "${1:-}" = "self-test" ] && return 0
        exec "$@"
    fi

    # Nested (an e2e run started from another one): use the server there is.
    if [ -n "${MORPHEUS_PRIVATE_AUDIO:-}" ] && [ -d "${MORPHEUS_PRIVATE_AUDIO:-}" ]; then
        [ "${1:-}" = "self-test" ] || exec "$@"
        say "already inside a private server ($MORPHEUS_PRIVATE_AUDIO)"
        return 0
    fi
    if ! has pipewire; then
        if session pw-dump >/dev/null 2>&1; then
            say "no pipewire on PATH to give the run a server of its own, but the session has one: refusing to run against the developer's PipeWire (#845). Run it in the dev shell (\`nix develop -c ...\`)."
            exit 1
        fi
        say "no audio server here: running without a private one"
        [ "${1:-}" = "self-test" ] && return 0
        exec "$@"
    fi

    trap cleanup EXIT
    trap 'cleanup; exit 130' INT
    trap 'cleanup; exit 143' TERM
    trap 'cleanup; exit 129' HUP

    kill_leftovers
    dir=$run_user.$$
    mkdir -p "$dir"
    # The files exist even without a session server (empty: nothing to
    # protect), so a test can tell "no session server" from "not isolated".
    : >"$dir/session-before.json"
    : >"$dir/session-before.txt"
    : >"$dir/volumes-before"
    if session pw-dump >/dev/null 2>&1; then
        session pw-dump >"$dir/session-before.json" 2>/dev/null || true
        session_objects >"$dir/session-before.txt"
        volumes >"$dir/volumes-before"
    else
        say "no session audio server to protect: starting a private one anyway"
    fi
    start

    case "${1:-}" in
    self-test)
        self_test
        status=$?
        ;;
    *)
        set +e
        "$@"
        status=$?
        set -e
        ;;
    esac
    cleanup
    exit "$status"
}

main "$@"
