#!/usr/bin/env bash
# Keep target/ to the builds in use. Cargo never deletes anything itself:
# every change of code, features or flags (tests, clippy, e2e, dx's own
# profiles) leaves another copy behind, and incremental caches alone grew
# past 200 GB. Run by `just sweep` (before the build recipes) and every
# few hours by the dev shell.
#
#   - incremental caches not written in 12 h: gone (rebuilt on demand);
#   - other artifacts no build has used in 1 day: gone (cargo-sweep on the
#     repo root and nested target dirs such as target/android-host and
#     target/host);
#   - any worktree still over MORPHEUS_TARGET_CAP_GB (default 15): drop its
#     incremental caches and deps older than 6 h;
#   - total across all worktrees still over MORPHEUS_TOTAL_TARGET_CAP_GB
#     (default 40): clean the oldest-used inactive worktrees' Cargo build
#     subdirs (always preserving target/dist and logs, and never touching a
#     worktree modified in the last 10 minutes).
#
# Covers this checkout's target/, every other git worktree of it (including
# rel/morpheus), and each one's private e2e checkout (morpheus-e2e*).
set -euo pipefail
cd "$(dirname "$0")/.."

cap_gb=${MORPHEUS_TARGET_CAP_GB:-15}
total_cap_gb=${MORPHEUS_TOTAL_TARGET_CAP_GB:-40}
sweep_days=${MORPHEUS_SWEEP_DAYS:-1}

# Whole GB (rounded down); `du -sk` is the form GNU and macOS du share.
kb() { du -sk "$1" 2>/dev/null | cut -f1 || echo 0; }
gb() { echo $(( $(kb "$1") / 1048576 )); }

# True if any file in $1 was written in the last 10 minutes (likely an active build).
is_active() {
  [ -n "$(find "$1" -type f -mmin -10 -print -quit 2>/dev/null)" ]
}

# Run cargo-sweep against a Cargo project root ($1) for a specific target dir ($2).
# Passing $2 directly to `cargo-sweep --recursive` is a no-op because target/ has no Cargo.toml.
sweep_project() {
  local project=$1 target_dir=$2
  [ -f "$project/Cargo.toml" ] && [ -d "$target_dir" ] || return 0
  command -v cargo >/dev/null 2>&1 || return 0
  if command -v cargo-sweep >/dev/null 2>&1; then
    CARGO_TARGET_DIR="$target_dir" cargo-sweep sweep --time "$sweep_days" "$project" >/dev/null 2>&1 || true
  fi
}

prune_one() {
  local project=$1 target=$2 label=$3 before size sub
  [ -d "$target" ] || return 0
  if is_active "$target"; then
    return 0
  fi
  before=$(gb "$target")

  # Drop incremental caches untouched for 12 hours.
  find "$target" -maxdepth 4 -type d -name incremental -print0 2>/dev/null |
    while IFS= read -r -d '' dir; do
      find "$dir" -mindepth 1 -maxdepth 1 -type d -mmin +720 -exec rm -rf {} + 2>/dev/null || true
    done

  # Sweep the main target dir plus nested target trees (android-host, host).
  sweep_project "$project" "$target"
  for sub in "$target/android-host" "$target/host"; do
    [ -d "$sub" ] && sweep_project "$project" "$sub"
  done

  # Fallback age prune for stale hashed deps when cargo-sweep is unavailable or skipped custom profiles.
  find "$target" -path '*/deps/*' -type f -mmin +$(( sweep_days * 1440 )) -delete 2>/dev/null || true

  size=$(gb "$target")
  if [ "$size" -gt "$cap_gb" ]; then
    find "$target" -maxdepth 4 -type d -name incremental -prune -exec rm -rf {} + 2>/dev/null || true
    find "$target" -path '*/deps/*' -type f -mmin +360 -delete 2>/dev/null || true
    size=$(gb "$target")
  fi

  if [ "$before" -ne "$size" ] || [ "$before" -gt 0 ]; then
    echo "$label: ${before} GB -> ${size} GB"
  fi
}

# Remove Cargo build subdirs of an inactive target/ while preserving dist/ and logs.
clean_build_subdirs() {
  local target=$1 sub
  for sub in debug release android-dev android-host host aarch64-linux-android x86_64-linux-android android-checks wasm-dev phone-apk phone-apk-bench tmp; do
    [ -e "$target/$sub" ] && rm -rf "$target/$sub"
  done
}

# Collect this checkout and all git worktrees (including rel/morpheus, etc.).
trees=("$PWD")
while IFS= read -r wt; do
  [ -d "$wt" ] || continue
  [ "$wt" = "$PWD" ] && continue
  trees+=("$wt")
done < <(git worktree list --porcelain 2>/dev/null | sed -n 's/^worktree //p')

declare -a all_targets=()
for wt in "${trees[@]}"; do
  [ -d "$wt/target" ] && all_targets+=("$wt/target")
  prune_one "$wt" "$wt/target" "$(basename "$wt")/target"

  # Its sibling e2e checkout: morpheus -> morpheus-e2e, morpheus-android -> morpheus-e2e-android.
  name=$(basename "$wt")
  e2e="$(dirname "$wt")/morpheus-e2e${name#morpheus}"
  [ -n "${MORPHEUS_E2E_DIR:-}" ] && [ "$wt" = "$PWD" ] && e2e=$MORPHEUS_E2E_DIR
  if [ -d "$e2e" ]; then
    [ -d "$e2e/target" ] && all_targets+=("$e2e/target")
    prune_one "$e2e" "$e2e/target" "$(basename "$e2e")/target"
  fi
done

# Enforce total budget across all worktrees by cleaning oldest-used inactive targets first.
total_kb=0
for t in "${all_targets[@]}"; do
  [ -d "$t" ] || continue
  total_kb=$(( total_kb + $(kb "$t") ))
done
total_gb=$(( total_kb / 1048576 ))

if [ "$total_gb" -gt "$total_cap_gb" ]; then
  echo "total target size ${total_gb} GB > cap ${total_cap_gb} GB; cleaning oldest inactive worktrees..."
  # Sort targets by newest file mtime ascending (oldest-used first).
  while IFS=$'\t' read -r _mtime t; do
    [ "$total_gb" -le "$total_cap_gb" ] && break
    [ -d "$t" ] || continue
    is_active "$t" && continue
    before_kb=$(kb "$t")
    clean_build_subdirs "$t"
    after_kb=$(kb "$t")
    if [ "$before_kb" -gt "$after_kb" ]; then
      total_kb=$(( total_kb - before_kb + after_kb ))
      total_gb=$(( total_kb / 1048576 ))
      echo "  evicted $(basename "$(dirname "$t")")/target: $(( before_kb / 1048576 )) GB -> $(( after_kb / 1048576 )) GB (total now ${total_gb} GB)"
    fi
  done < <(
    for t in "${all_targets[@]}"; do
      [ -d "$t" ] || continue
      if find "$t" -maxdepth 0 -printf '' >/dev/null 2>&1; then
        newest=$(find "$t" -type f -printf '%T@\n' 2>/dev/null | sort -nr | head -n 1 || echo 0)
      else
        newest=$(stat -f '%m' "$t" 2>/dev/null || echo 0)
      fi
      printf '%s\t%s\n' "${newest:-0}" "$t"
    done | sort -n
  )
fi

# Every `nix develop` leaves a /tmp/nix-shell.* dir of its own; thousands (23 GB) piled up.
# Remove the user's that are over 6 hours old (a running job's is younger, or in use by a long one: -mmin is
# on the dir itself, so a job over 6 hours old could lose it; none runs that long).
find /tmp -maxdepth 1 -type d -name 'nix-shell.*' -user "$(id -un)" -mmin +360 -exec rm -rf {} + 2>/dev/null || true
# And the per-job TMPDIRs of local-run.sh / envy-run.sh that a killed job left behind.
find /tmp -maxdepth 1 -type d -name 'morpheus-job.*' -user "$(id -un)" -mmin +360 -exec rm -rf {} + 2>/dev/null || true
