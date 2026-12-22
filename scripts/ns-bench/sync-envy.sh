#!/usr/bin/env bash
# Copies this worktree's tracked and new files to envy's own scratch checkout (never its ~/repos/morpheus).
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
ssh -q envy-15 'mkdir -p ~/ns-bench-work/morpheus'
{ git ls-files; git ls-files --others --exclude-standard; } | sort -u | rsync -a --files-from=- ./ envy-15:ns-bench-work/morpheus/
