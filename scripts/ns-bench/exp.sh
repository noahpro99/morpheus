#!/usr/bin/env bash
# One experiment, on this machine: exp.sh LABEL [ns_bench args...] runs the corpus through the pipeline with those
# args as systems/LABEL, scores it, and prints the summary row. (`just ns-bench` is the full report on envy.)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
export NS_BENCH=${NS_BENCH:-$HOME/morpheus-agent-scratch/ns-bench} PYTHONPATH=$HOME/morpheus-agent-scratch/ns-bench/pylib
label=$1; shift
nice -n 10 target/release/examples/ns_bench --in "$NS_BENCH/corpus/noisy" --out "$NS_BENCH/systems" --modes strong --label "$label" "$@" 2>&1 | tail -1
nice -n 10 "$NS_BENCH/pyenv/bin/python" scripts/ns-bench/score.py --systems "$label" --csv "$NS_BENCH/scores-$label.csv" --report "$NS_BENCH/report-$label" 2>&1 | tail -1
"$NS_BENCH/pyenv/bin/python" scripts/ns-bench/summary.py "$NS_BENCH/scores-$label.csv" input "$label" | sed -n '1,4p;/^clean speech/,$p'
