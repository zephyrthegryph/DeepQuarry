#!/usr/bin/env bash
# One bworld boot of the test world with pair_boot.sh's image and params, plain or with the boot profile.
#   bash runtime/tools/boot_profile_run.sh <tag> <examples-dir> [profile]
# `profile` sets BVM_PROFILE=1 and BVM_PROFILE_STACKS=data/boot-profile/<tag>/stacks (bworld stackdump.rs) and passes the world param
# boot_profile=1: bworld honours world.Profile() since 6bbebd1517b, and without the param the game's profiler system stops the profile at
# its init (code/world/systems/profiler.dm), cutting the boot profile short; with it the profile runs until the unit-test suite starts. Logs in
# data/boot-profile/<tag>/ (run.out: world.log lines, run.log: stderr). Tables: runtime/tools/boot_profile.py. Run from the
# worktree root after a focused run built fluffstation.test.dmb. Capped at 580 s like pair_boot.sh.
set -euo pipefail
tag="$1"; ex="$2"; mode="${3:-plain}"
list=data/runtime-boot/focus11.txt
out="data/boot-profile/$tag"; mkdir -p "$out"
rsc="$(pwd -W 2>/dev/null || pwd)/fluffstation.test.rsc"
BWORLD_RSC="$rsc" "$ex/mkimg.exe" fluffstation.test.dmb "$out/game.img" > /dev/null
envs=(); params="test-focus=$list&unit-tests-file=$out/unit_tests.json&staleness=bounded"
if [ "$mode" = profile ]; then envs=(BVM_PROFILE=1 "BVM_PROFILE_STACKS=$out/stacks"); params="$params&boot_profile=1"; fi
t0=$(date +%s)
env ${envs[@]+"${envs[@]}"} BWORLD_RSC="$rsc" BWORLD_TIMEOUT=540 BWORLD_MAX_TICK=60000 \
  BWORLD_PARAMS="$params" \
  bash tools/machine_slots.sh run test_world --label "boot-profile $tag" -- \
  timeout 580 "$ex/explore.exe" "$out/game.img" > "$out/run.out" 2> "$out/run.log" || true
echo "wall $(( $(date +%s) - t0 )) s" | tee "$out/wall.txt"
grep -h -E "System (Static entries|Atoms) initialized|Initializations complete" "$out/run.out" "$out/run.log" | head -5
rm -f "$out/game.img"
