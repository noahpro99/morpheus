#!/usr/bin/env bash
# `just ns-gate`: Strong's quality gate (#1028). Runs the six gate clips (checksummed in gate.json; they live in the private e2e repo,
# fixtures/ns-gate, or NS_GATE_CLIPS) through the capture pipeline in Strong (AGC off) and fails when the mean DNSMOS OVRL or BAK (or SIG)
# is more than 0.05 under the baseline. Run it after any change to crates/call's denoise.rs, noise.rs or mic.rs, and on envy/CI.
# `scripts/ns-bench/gate.sh --update` accepts the current numbers as the new baseline (only with a before/after table in the commit).
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
export NS_BENCH=${NS_BENCH:-$HOME/morpheus-agent-scratch/ns-bench} PYTHONPATH=${NS_BENCH:-$HOME/morpheus-agent-scratch/ns-bench}/pylib
name=$(basename "$PWD")
clips=${NS_GATE_CLIPS:-${MORPHEUS_E2E_DIR:-../morpheus-e2e${name#morpheus}}/fixtures/ns-gate}
[ -d "$clips" ] || { echo "gate clips not found: $clips (the private e2e repo's fixtures/ns-gate, or set NS_GATE_CLIPS)" >&2; exit 1; }
python=$NS_BENCH/pyenv/bin/python
[ -x "$python" ] || { nix build --impure -f scripts/ns-bench/python.nix -o "$NS_BENCH/pyenv"; "$python" -m pip install --target "$NS_BENCH/pylib" --no-deps pystoi; }
mkdir -p "$NS_BENCH/models"
if [ ! -s "$NS_BENCH/models/sig_bak_ovr.onnx" ]; then
  curl -fsSL -o "$NS_BENCH/models/sig_bak_ovr.onnx" https://github.com/microsoft/DNS-Challenge/raw/master/DNSMOS/DNSMOS/sig_bak_ovr.onnx
fi
# the clips are what the baseline was made from
"$python" - "$clips" <<'PY'
import hashlib, json, os, sys
gate = json.load(open("scripts/ns-bench/gate.json"))
for name, want in gate["clips"].items() if isinstance(gate["clips"], dict) else []:
    got = hashlib.sha256(open(os.path.join(sys.argv[1], name + ".wav"), "rb").read()).hexdigest()
    assert got == want, f"{name}: {got} is not the gate clip ({want})"
PY
nix develop -c cargo build --release -p morpheus-call --example ns_bench
out=$(mktemp -d)
target/release/examples/ns_bench --in "$clips" --out "$out" --modes strong --switch auto_gain=off
"$python" scripts/ns-bench/gate.py "$out/strong" "$@"
rm -rf "$out"
