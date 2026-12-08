#!/usr/bin/env bash
# Proof 1 of runtime/docs/aot.md: generate a body for every proc of the conformance corpora (interpreter corpus, host corpus,
# sight corpus) and of the micro-benchmark, then run each corpus with the generated bodies off and on: the transcripts must be
# identical. Leaves the generated set in game-aot/src/gen and the corpus builds under data/aot/.
#   bash runtime/tools/aot_corpus_proof.sh [--skip-build]
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
rt="$root/runtime"
work="$root/data/aot"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$rt/target-lane}"
ex="$CARGO_TARGET_DIR/lane/examples"
mkdir -p "$work"
cd "$rt"
slot() { bash "$root/tools/machine_slots.sh" run cargo --label "$1" -- "${@:2}"; }
if [ "${1:-}" != "--skip-build" ]; then
	# The corpus builds need hostconf (any build of it: the dmbs do not depend on the generated set).
	slot aot-hostconf cargo build --profile lane -q -p rustydream-bworld --example hostconf
	"$ex/hostconf.exe" build "$work/host" host | tail -1
	"$ex/hostconf.exe" build "$work/sight" sight | tail -1
	"$ex/hostconf.exe" build "$work/snippets" snippets | tail -1
	"$ex/hostconf.exe" build "$work/bench" "$rt/bench/micro" | tail -1
fi
bash "$rt/tools/aot_build.sh" "$work/snippets/conf.dmb" "$work/host/conf.dmb" "$work/sight/conf.dmb" "$work/bench/conf.dmb" --examples hostconf
fail=0
for c in host sight; do
	BWORLD_AOT=0 "$ex/hostconf.exe" run "$work/$c/conf.dmb" "$work/$c/off.txt"
	BWORLD_AOT=1 "$ex/hostconf.exe" run "$work/$c/conf.dmb" "$work/$c/on.txt"
	if cmp -s "$work/$c/off.txt" "$work/$c/on.txt"; then
		echo "aot proof: $c corpus identical ($(grep -c '^=== ' "$work/$c/off.txt") snippets)"
	else
		echo "aot proof: $c corpus DIFFERS:"; diff "$work/$c/off.txt" "$work/$c/on.txt" | head -40; fail=1
	fi
done
AOT_CORPUS_DMB="$work/snippets/conf.dmb" slot aot-corpus-test cargo test --profile lane -q -p rustydream-game-aot --test corpus -- --nocapture 2>&1 | grep -E "aot:|corpus:|test result|panicked|differs" || fail=1
exit $fail
