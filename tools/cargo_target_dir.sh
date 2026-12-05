#!/usr/bin/env bash
# Prints the cargo target directory a gate, push, prebuild or equivalence run must build into instead of <worktree>/tools/*/target:
#   export CARGO_TARGET_DIR="$(bash tools/cargo_target_dir.sh <name>)"
# It lives under the disposable cache root (E:/fluff-cache/cargo-targets/<worktree>/<name>, else ~/.cache/fluff/cargo-targets), one per worktree and
# name (cargo's fingerprints are path-relative, so two checkouts must not share one), and tools/disk_budget.sh caps it
# (tools/ci/disk_budget.toml [cache.cargo-targets]: 6 GB per worktree directory, 18 GB for all, a leased slot's own target spared). Nothing is created here.
set -u
name="${1:?usage: cargo_target_dir.sh <name>}"
if [ -n "${CARGO_TARGETS:-}" ]; then root="$CARGO_TARGETS"
elif [ -d E:/fluff-cache ]; then root="E:/fluff-cache/cargo-targets"
else root="$HOME/.cache/fluff/cargo-targets"; fi
wt="$(basename "$(git rev-parse --show-toplevel 2>/dev/null || pwd)")"
echo "$root/$wt/$name"
