#!/usr/bin/env bash
# The type-inference report (runtime/docs/type_inference.md section 5): the run with list elements followed and the one without, one
# process per run (each capped at 590 s), then the combined report.
#   bash runtime/tools/type_infer_runs.sh <out-dir> [profile-stacks-dir]
# Run from the worktree root after a focused run built fluffstation.test.dmb, with target/lane/type-infer built. Writes
# <out-dir>/<run>.txt (run stats), <out-dir>/today.table (the generator table), <out-dir>/byname.tsv (the by-name write sites)
# and report.md. With the analyze binary built, it first writes <out-dir>/typed-locations.tsv (the store rule's proven declared types,
# doc/rewrite/proposals/typed_fields.md section 7b; test code included, as in the test image) and the `today` run starts from it: every
# proven row caps its location before the solve (`--typed`, typed.rs `seed`), so today.table carries the proven kinds (typed-locations
# lines in today.err). `--typed-check` instead of `--typed` solves unseeded and only compares.
set -uo pipefail
out="$1"; prof="${2:-}"
mkdir -p "$out"
bin=runtime/target/lane/type-infer.exe
[ -x "$bin" ] || bin=runtime/target/lane/type-infer
popt=(); [ -n "$prof" ] && popt=(--profile "$prof")
analyze=tools/analyze/target/dev-fast/analyze.exe
[ -x "$analyze" ] || analyze=tools/analyze/target/dev-fast/analyze
typed=()
if [ -x "$analyze" ] && "$analyze" sem typed-locations --with-tests --out "$out/typed-locations.tsv" 2> "$out/typed-locations.err"; then
  typed=(--typed "$out/typed-locations.tsv")
  echo "typed-locations: $(grep -m1 'proven' "$out/typed-locations.err")"
fi
for run in today,nolists today; do
  name="${run/,/-}"
  extra=()
  [ "$run" = today ] && extra=(--table "$out/today.table" ${typed[@]+"${typed[@]}"})
  MSYS2_ARG_CONV_EXCL='*' TYPE_INFER_BYNAME="$out/$name.byname.tsv" timeout 590 "$bin" fluffstation.test.dmb --run "$run" \
    --stats-out "$out/$name.txt" --source . ${popt[@]+"${popt[@]}"} ${extra[@]+"${extra[@]}"} > "$out/$name.out" 2> "$out/$name.err"
  echo "$run: exit $? $(grep -m1 'fixpoint' "$out/$name.err")"
done
args=()
for name in today-nolists today; do
  [ -s "$out/$name.txt" ] && args+=(--combine "$out/$name.txt")
done
MSYS2_ARG_CONV_EXCL='*' "$bin" ${args[@]} --report "$out/report.md" > "$out/summary.txt"
echo "report: $out/report.md"
