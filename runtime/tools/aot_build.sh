#!/usr/bin/env bash
# Generate native bodies for DM procs and build the server binaries with them (runtime/docs/aot.md).
#   bash runtime/tools/aot_build.sh <image>... [--procs all|list:<file>] [--examples "explore hostconf"] [--no-build]
# Runs aot-gen (lane profile) over the images into runtime/crates/game-aot/src/gen (build output), then builds the bworld
# examples with the `aot` feature. Prints cargo's time for the build. Target: runtime/target-lane (CARGO_TARGET_DIR).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
rt="$root/runtime"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$rt/target-lane}"
images=()
gen_args=()
examples="explore hostconf"
build=1
while [ $# -gt 0 ]; do
	case "$1" in
		--procs) gen_args+=(--procs "$2"); shift 2 ;;
		--examples) examples="$2"; shift 2 ;;
		--no-build) build=0; shift ;;
		*) images+=("$1"); shift ;;
	esac
done
[ ${#images[@]} -gt 0 ] || { echo "usage: aot_build.sh <image>... [--procs all|list:<file>] [--examples \"...\"] [--no-build]" >&2; exit 2; }
cd "$rt"
slot() { bash "$root/tools/machine_slots.sh" run cargo --label "$1" -- "${@:2}"; }
slot aot-gen-build cargo build --profile lane -q -p rustydream-aot-gen --bin aot-gen
gen="$CARGO_TARGET_DIR/lane/aot-gen"
[ -x "$gen" ] || gen="$gen.exe"
"$gen" "${images[@]}" "${gen_args[@]}" --sleep
if [ "$build" = 1 ]; then
	ex_args=()
	for e in $examples; do ex_args+=(--example "$e"); done
	t0=$(date +%s)
	slot aot-server-build cargo build --profile lane -q -p rustydream-bworld --features aot "${ex_args[@]}"
	t1=$(date +%s)
	echo "aot_build: cargo built ${examples} with the generated bodies in $((t1 - t0)) s"
	for e in $examples; do
		f="$CARGO_TARGET_DIR/lane/examples/$e.exe"
		[ -f "$f" ] || f="$CARGO_TARGET_DIR/lane/examples/$e"
		[ -f "$f" ] && echo "aot_build: $(basename "$f") $(stat -c %s "$f") bytes"
	done
fi
