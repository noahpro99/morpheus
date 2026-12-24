#!/usr/bin/env bash
# `just ns-bench`: the offline half of the noise-suppression benchmark (#1028), on envy-15 (never the gaming PC):
# syncs this checkout there, builds the runner, builds the corpus if it is not there, runs every clip through
# Off / Standard / Strong, scores them (and Discord's recordings if systems/discord/ is there) and prints the
# report's path. Usage: scripts/ns-bench/run.sh [extra ns_bench args, e.g. --label x --modes strong --set atten_limit_db=30]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
HOST=${NS_BENCH_HOST:-envy-15}
here=scripts/ns-bench
scripts/ns-bench/sync-envy.sh
ssh -q "$HOST" bash -s -- "$@" <<'REMOTE'
set -euo pipefail
export NS_BENCH=$HOME/morpheus-agent-scratch/ns-bench
export PYTHONPATH=$NS_BENCH/pylib
cd ~/ns-bench-work/morpheus
mkdir -p "$NS_BENCH/models" "$NS_BENCH/systems"
if [ ! -x "$NS_BENCH/pyenv/bin/python" ]; then
  nice -n 19 nix build --impure -f scripts/ns-bench/python.nix -o "$NS_BENCH/pyenv"
  "$NS_BENCH/pyenv/bin/python" -m pip install --target "$NS_BENCH/pylib" --no-deps pystoi
fi
PY=$NS_BENCH/pyenv/bin/python
if [ ! -s "$NS_BENCH/models/sig_bak_ovr.onnx" ]; then
  # Microsoft's DNSMOS P.835 model (MIT, https://github.com/microsoft/DNS-Challenge/tree/master/DNSMOS)
  curl -fsSL -o "$NS_BENCH/models/sig_bak_ovr.onnx" https://github.com/microsoft/DNS-Challenge/raw/master/DNSMOS/DNSMOS/sig_bak_ovr.onnx
  sha256sum "$NS_BENCH/models/sig_bak_ovr.onnx" | tee "$NS_BENCH/models/sig_bak_ovr.onnx.sha256"
fi
[ -d "$NS_BENCH/corpus/noisy" ] || nice -n 19 "$PY" scripts/ns-bench/corpus.py
flock /tmp/morpheus-envy-build.lock nice -n 19 nix develop -c cargo build --release -p morpheus-call --example ns_bench
# one run per call: Off, Standard, Strong with the apps' own tuning, unless the caller names its own run
RUN="nice -n 19 target/release/examples/ns_bench --in $NS_BENCH/corpus/noisy --out $NS_BENCH/systems"
if [ "$#" -eq 0 ]; then
  rm -f "$NS_BENCH/systems/timing.csv"
  # Suppression alone (AGC pumps the level and swamps SI-SDR and PESQ), and Strong as the apps run it, with AGC.
  # The clean clips through the same pipeline without suppression: the reference of the intrusive metrics.
  nice -n 19 target/release/examples/ns_bench --in "$NS_BENCH/corpus/clean" --out "$NS_BENCH/systems" --modes off --label _ref --switch auto_gain=off --switch gate_auto=off
  $RUN --modes off,standard,strong --switch auto_gain=off
  $RUN --modes strong --label strong-agc
else
  $RUN "$@"
fi
nice -n 19 "$PY" scripts/ns-bench/score.py
echo "report: $NS_BENCH/report/index.html (on $HOSTNAME)"
REMOTE
