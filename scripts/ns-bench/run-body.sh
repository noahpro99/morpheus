#!/usr/bin/env bash
# The body of `just ns-bench` (run.sh runs it on envy-15, or here when envy is unreachable): builds the runner, makes the
# corpus if it is missing, runs the modes, scores, prints the report's path. Arguments go to ns_bench in place of the
# default runs. NS_REPO is the checkout to build in.
set -euo pipefail
export NS_BENCH=${NS_BENCH:-$HOME/morpheus-agent-scratch/ns-bench}
export PYTHONPATH=$NS_BENCH/pylib
cd "${NS_REPO:-$HOME/ns-bench-work/morpheus}"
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
RUN="nice -n 19 target/release/examples/ns_bench --in $NS_BENCH/corpus/noisy --out $NS_BENCH/systems"
if [ "$#" -eq 0 ]; then
  rm -rf "$NS_BENCH/systems/timing.csv" "$NS_BENCH/systems/_ref"
  # The clean clips through the same pipeline without suppression: the reference of the intrusive metrics.
  nice -n 19 target/release/examples/ns_bench --in "$NS_BENCH/corpus/clean" --out "$NS_BENCH/systems" --modes off --label _ref --switch auto_gain=off --switch gate_auto=off
  # Suppression alone (AGC pumps the level and swamps SI-SDR and PESQ), the untuned DeepFilterNet, and Strong as the apps run it, with AGC.
  $RUN --modes off,standard,strong --switch auto_gain=off
  $RUN --modes strong --label dfn-untuned --untuned --switch auto_gain=off
  $RUN --modes strong --label strong-agc
else
  $RUN "$@"
fi
nice -n 19 "$PY" scripts/ns-bench/score.py
echo "report: $NS_BENCH/report/index.html (on $HOSTNAME)"
