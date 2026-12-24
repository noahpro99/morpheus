#!/usr/bin/env bash
# `just ns-bench`: the offline half of the noise-suppression benchmark (#1028). Runs on envy-15 (syncing this checkout
# there first), or on this machine when envy does not answer. Usage: scripts/ns-bench/run.sh [extra ns_bench args,
# e.g. --label x --modes strong --set atten_limit_db=30]; NS_BENCH_LOCAL=1 forces this machine.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
HOST=${NS_BENCH_HOST:-envy-15}
if [ -z "${NS_BENCH_LOCAL:-}" ] && ssh -q -o ConnectTimeout=8 -o BatchMode=yes "$HOST" true 2>/dev/null; then
  scripts/ns-bench/sync-envy.sh
  ssh -q "$HOST" bash -s -- "$@" < scripts/ns-bench/run-body.sh
else
  echo "ns-bench: running here ($HOST is not reachable or NS_BENCH_LOCAL is set)" >&2
  NS_REPO=$PWD bash scripts/ns-bench/run-body.sh "$@"
fi
