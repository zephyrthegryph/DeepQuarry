#!/usr/bin/env bash
# The type-inference report over its six runs (runtime/docs/type_inference.md section 5): today, limited and removed,
# each with list elements followed and not, one process per run (each capped at 590 s), then the combined report.
#   bash runtime/tools/type_infer_runs.sh <out-dir> [profile-stacks-dir]
# Run from the worktree root after a focused run built fluffstation.test.dmb, with target/lane/type-infer built. Writes
# <out-dir>/<run>.txt (run stats), <out-dir>/today.table (the generator table), <out-dir>/removed.md and report.md.
set -uo pipefail
out="$1"; prof="${2:-}"
mkdir -p "$out"
bin=runtime/target/lane/type-infer.exe
[ -x "$bin" ] || bin=runtime/target/lane/type-infer
popt=(); [ -n "$prof" ] && popt=(--profile "$prof")
for run in today,nolists today limited,nolists limited removed,nolists removed; do
  name="${run/,/-}"
  extra=()
  [ "$run" = today ] && extra=(--table "$out/today.table")
  [ "$run" = removed ] && extra=(--removed-out "$out/removed.md")
  MSYS2_ARG_CONV_EXCL='*' timeout 590 "$bin" fluffstation.test.dmb --run "$run" --stats-out "$out/$name.txt" \
    --source . ${popt[@]+"${popt[@]}"} ${extra[@]+"${extra[@]}"} > "$out/$name.out" 2> "$out/$name.err"
  echo "$run: exit $? $(grep -m1 'fixpoint' "$out/$name.err")"
done
args=()
for name in today-nolists today limited-nolists limited removed-nolists removed; do
  [ -s "$out/$name.txt" ] && args+=(--combine "$out/$name.txt")
done
MSYS2_ARG_CONV_EXCL='*' "$bin" ${args[@]} --removed-in "$out/removed.md" --report "$out/report.md" > "$out/summary.txt"
echo "report: $out/report.md"
