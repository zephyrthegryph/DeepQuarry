#!/usr/bin/env bash
# Regenerate runtime/conformance/golden.txt from real DreamDaemon (headless, one world, hard cap 5 minutes).
#   bash runtime/tools/conformance_golden.sh [--keep] [--host|--sight]
# --host: the host corpus (runtime/conformance/host, with its map and icon) into runtime/conformance/host_golden.txt.
# --sight: the sight corpus (runtime/conformance/sight: view(), oview(), viewers(), hearers() on its own map) into sight_golden.txt.
# CONF_EXAMPLE=<path to a built `conformance` example> skips the cargo build (a lane that already built it in its own target).
# Needs dmbc (DMBC_BIN or E:/fluff-cache/dmb-bin/v/*), BYOND's dd.exe (DD_EXE, default D:/Program Files (x86)/BYOND516/bin/dd.exe),
# and holds one machine test-world slot while the world runs. The world is killed by its exact pid if it does not exit.
set -euo pipefail
keep=0; corpus=snippets; golden=golden.txt
for arg in "$@"; do
  case "$arg" in
    --keep) keep=1 ;;
    --host) corpus=host; golden=host_golden.txt ;;
    --sight) corpus=sight; golden=sight_golden.txt ;;
  esac
done
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root/runtime"
work="$root/data/conformance-run"
rm -rf "$work"; mkdir -p "$work"
export BUILD_PRIORITY=idle DMB_PRIORITY=idle SLOTS_DM_COMPILE=1 SLOTS_TEST_WORLD=1 SLOTS_CARGO=1
if [ -n "${CONF_EXAMPLE:-}" ]; then
  ex="$CONF_EXAMPLE"
else
  bash "$root/tools/machine_slots.sh" run cargo --label conf-golden-build -- cargo build -j 4 -p rustydream-bvm --example conformance
  ex="$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')/debug/examples/conformance"
fi
bash "$root/tools/machine_slots.sh" run dm_compile --label conf-golden-dmbc -- "$ex" build "$work" "$corpus"
bash "$root/tools/machine_slots.sh" run test_world --label conformance-golden -- node "$root/runtime/tools/run_dd.js" "$work/conf.dmb" "$work/conf.log" --cap-s 300
"$ex" extract "$work/conf.log" "$root/runtime/conformance/$golden"
head -1 "$root/runtime/conformance/$golden"
[ "$keep" = 1 ] || rm -rf "$work"
