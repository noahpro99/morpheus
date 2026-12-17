#!/usr/bin/env bash
# The pinned Rust toolchain on a CI runner, with a working cargo (#953): macOS runners sometimes install rustc without the cargo component
# ("the 'cargo' binary ... is not applicable to the toolchain"), so check cargo runs, and reinstall the toolchain when it does not.
# Usage: scripts/ci-rust.sh [target ...]
set -euo pipefail
v=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
for i in 1 2 3 4 5; do
  rustup toolchain install "$v" --profile minimal --no-self-update && RUSTUP_TOOLCHAIN="$v" cargo --version && break
  [ "$i" = 5 ] && exit 1
  rustup toolchain uninstall "$v" || true
  sleep 10
done
rustup default "$v" || true
echo "RUSTUP_TOOLCHAIN=$v" >> "${GITHUB_ENV:-/dev/null}"
for t in "$@"; do RUSTUP_TOOLCHAIN="$v" rustup target add "$t"; done
