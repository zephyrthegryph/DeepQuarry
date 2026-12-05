#!/usr/bin/env bash
# The gate/prebuild cargo targets live under the cache root, per worktree and name, never inside the checkout.
set -u
cd "$(git rev-parse --show-toplevel)"
t="$(CARGO_TARGETS=/cache-root bash tools/cargo_target_dir.sh analyze)"
[ "$t" = "/cache-root/$(basename "$PWD")/analyze" ] || { echo "FAIL: $t"; exit 1; }
case "$(bash tools/cargo_target_dir.sh x)" in "$PWD"/*) echo "FAIL: target inside the worktree"; exit 1 ;; esac
for f in tools/ci/dm_equiv.sh tools/ci/move_equiv.sh; do
	grep -q cargo_target_dir.sh "$f" || { echo "FAIL: $f builds into the worktree's target"; exit 1; }
done
echo "ok"
