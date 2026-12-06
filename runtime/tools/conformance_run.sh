#!/usr/bin/env bash
# Build the corpus, run it on real DreamDaemon (golden candidate) and on bvm, print the differences.
#   bash runtime/tools/conformance_run.sh [--write-golden]
# Uses the prebuilt example (cargo build -p rustydream-bvm --example conformance first; conformance_golden.sh does that).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
ex="${CONF_EXAMPLE:-$root/runtime/target/debug/examples/conformance.exe}"
work="$root/data/conf"
export SLOTS_DM_COMPILE=1 SLOTS_TEST_WORLD=1 SLOTS_CARGO=1 BUILD_PRIORITY=idle DMB_PRIORITY=idle
mkdir -p "$work"
"$ex" build "$work" | tail -1
bash "$root/tools/machine_slots.sh" run test_world --label conformance-run -- node "$root/runtime/tools/run_dd.js" "$work/conf.dmb" "$work/conf.log" --cap-s 300 | tail -2
"$ex" extract "$work/conf.log" "$work/dd.txt"
"$ex" run-bvm "$work/conf.dmb" "$work/bvm.txt"
if [ "${1:-}" = "--write-golden" ]; then cp "$work/dd.txt" "$root/runtime/conformance/golden.txt"; fi
"$ex" diff "$work/dd.txt" "$work/bvm.txt"
