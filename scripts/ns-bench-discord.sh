#!/usr/bin/env bash
# The Discord reference of the noise-suppression benchmark (#1028). Discord's suppression (Krisp) only runs
# inside its own client, so this plays every clip of the corpus into a virtual microphone that Discord's
# Voice & Video "Mic Test" listens to, and records what Discord plays back (its processed output) from the
# default sink's monitor. It never touches your Discord account: you open Discord and press its buttons.
#
# Manual steps (about 8 minutes of playing, once; the recordings are the reference from then on):
#   0. Get the clips: rsync -a envy-15:morpheus-agent-scratch/ns-bench/corpus/ ~/morpheus-agent-scratch/ns-bench/corpus/
#      Mute other audio (music, notifications): the recording takes everything the default output plays.
#   1. scripts/ns-bench-discord.sh setup
#      It creates the PipeWire virtual microphone "Morpheus bench" (a null sink plus a loopback source).
#   2. In Discord: User Settings > Voice & Video.
#        Input Device: "Morpheus bench".   Output Device: "Default" (so it follows the default sink).
#        Noise Suppression: the one to measure (Krisp is what to compare Strong with).
#        Echo Cancellation, Automatic Gain Control, Automatically Determine Input Sensitivity: as you use them
#        (the script asks you to write them down; they go into the report's notes).
#      Press "Let's Check" under Mic Test. Discord now plays the (suppressed) microphone back.
#   3. scripts/ns-bench-discord.sh record
#      It plays each clip in turn into the virtual microphone and records the default sink's monitor, then cuts
#      the recording into systems/discord/<clip>.wav.
#   4. Press Stop in Discord, then: scripts/ns-bench-discord.sh teardown
#   5. rsync -a ~/morpheus-agent-scratch/ns-bench/systems/discord/ envy-15:morpheus-agent-scratch/ns-bench/systems/discord/
#      then `just ns-bench`: the report adds a Discord column.
#
# Needs PipeWire's pw-loopback, pw-cli, pw-play, pw-record, wpctl, and ffmpeg.
set -euo pipefail
NS_BENCH=${NS_BENCH:-$HOME/morpheus-agent-scratch/ns-bench}
CLIPS=$NS_BENCH/corpus/noisy
OUT=$NS_BENCH/systems/discord
STATE=$NS_BENCH/.discord-state
SINK=morpheus_bench
GAP=${GAP:-1.5}

case "${1:-}" in
setup)
  mkdir -p "$OUT"
  [ -s "$STATE" ] && { echo "already set up; '$0 teardown' first"; exit 1; }
  # A null sink the clips are played into...
  pw-cli create-node adapter "{ factory.name=support.null-audio-sink node.name=$SINK node.description=\"Morpheus bench sink\" media.class=Audio/Sink audio.position=[MONO] object.linger=true }" > "$STATE.node" 2>&1 || true
  # ...and a loopback whose capture side listens to the sink's monitor and whose playback side is a
  # microphone ("Audio/Source") Discord can pick.
  pw-loopback -m '[ MONO ]' \
    --capture-props="target.object=$SINK stream.capture.sink=true node.name=morpheus_bench_capture" \
    --playback-props="media.class=Audio/Source node.name=morpheus_bench_mic node.description=\"Morpheus bench\"" &
  echo $! > "$STATE"
  sleep 1
  echo "Virtual microphone ready. In Discord > Voice & Video choose the input \"Morpheus bench\", press Let's Check, then run: $0 record"
  ;;
record)
  [ -s "$STATE" ] || { echo "run '$0 setup' first" >&2; exit 1; }
  [ -d "$CLIPS" ] || { echo "no clips in $CLIPS (step 0)" >&2; exit 1; }
  mkdir -p "$OUT"
  out_sink=$(wpctl inspect @DEFAULT_AUDIO_SINK@ | awk -F'"' '/node.name =/ {print $2; exit}')
  echo "Recording what Discord plays to: $out_sink"
  { echo "recorded $(date -Is)"; echo "default sink: $out_sink"; read -r -p "Discord's settings (noise suppression type, echo, AGC, sensitivity), one line: " s; echo "$s"; } > "$OUT/SETTINGS.txt"
  silence=$(mktemp --suffix=.wav)
  ffmpeg -loglevel error -y -f lavfi -i "anullsrc=r=48000:cl=mono" -t "$GAP" -c:a pcm_s16le "$silence"
  rec=$OUT/_all.wav
  pw-record --target "$out_sink" -P stream.capture.sink=true --rate 48000 --channels 1 --format s16 "$rec" &
  recpid=$!
  sleep 1
  start=$(date +%s.%N)
  : > "$OUT/_index.tsv"
  for clip in "$CLIPS"/*.wav; do
    name=$(basename "$clip" .wav)
    t0=$(awk -v a="$(date +%s.%N)" -v b="$start" 'BEGIN{print a-b}')
    echo "playing $name"
    pw-play --target "$SINK" "$clip"
    pw-play --target "$SINK" "$silence"
    t1=$(awk -v a="$(date +%s.%N)" -v b="$start" 'BEGIN{print a-b}')
    printf '%s\t%s\t%s\n' "$name" "$t0" "$t1" >> "$OUT/_index.tsv"
  done
  sleep 1
  kill -INT $recpid; wait $recpid 2>/dev/null || true
  # Cut the long recording at the logged times (the recording began 1 s before the first clip); a little slack
  # each side for Discord's own delay: the scorer finds each clip's exact lag by cross-correlation.
  while IFS=$'\t' read -r name t0 t1; do
    ffmpeg -loglevel error -y -ss "$(awk -v a="$t0" 'BEGIN{s=a+1-0.2; print (s<0?0:s)}')" -t "$(awk -v a="$t0" -v b="$t1" 'BEGIN{print b-a+1.2}')" -i "$rec" -ac 1 -ar 48000 -c:a pcm_s16le "$OUT/$name.wav"
  done < "$OUT/_index.tsv"
  rm -f "$silence"
  echo "Done: $OUT. Press Stop in Discord, then '$0 teardown'."
  ;;
teardown)
  [ -s "$STATE" ] && kill "$(cat "$STATE")" 2>/dev/null || true
  rm -f "$STATE"
  id=$(pw-dump | awk -v n="$SINK" '/"id":/ {gsub(/[^0-9]/,"",$2); id=$2} index($0, "\"node.name\": \"" n "\"") {print id; exit}')
  [ -n "${id:-}" ] && pw-cli destroy "$id" || true
  rm -f "$STATE.node"
  echo "Virtual microphone removed."
  ;;
*)
  sed -n '2,29p' "$0" | sed 's/^# \{0,1\}//'
  ;;
esac
