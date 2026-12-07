#!/usr/bin/env bash
# One paired boot: DreamDaemon (tools/focused_test.sh on the focus list, normal priority) and one bworld boot started when the
# DreamDaemon world spawns, so both boot under the same machine load.
#   bash runtime/tools/boot_pair_dd.sh <tag> <examples-dir>
# Logs: data/boot-profile/<tag>/ (dd/runtime.log, ours: run.out/run.log via boot_profile_run.sh). Run from the worktree root.
set -euo pipefail
tag="$1"; ex="$2"
out="data/boot-profile/$tag"; mkdir -p "$out/dd"
list=data/runtime-boot/focus11.txt
BUILD_PRIORITY=normal bash tools/focused_test.sh --force $(cat "$list") > "$out/dd.txt" 2>&1 &
dd=$!
until grep -qE "^world priority:|for DLL use" "$out/dd.txt" 2>/dev/null || ! kill -0 "$dd" 2>/dev/null; do sleep 1; done
bash runtime/tools/boot_profile_run.sh "$tag" "$ex" plain
wait "$dd" || true
cp data/logs/run1/runtime.log "$out/dd/"
grep -h -E "System (Static entries|Atoms) initialized|Initializations complete" "$out/dd/runtime.log" | sed 's/.*RUNTIME: /dd: /'
