#!/usr/bin/env bash
# Generate native bodies for DM procs and build the server binaries with them (runtime/docs/aot.md).
#   bash runtime/tools/aot_build.sh <image>... [--procs all|list:<file>] [--infer <table>] [--examples "explore hostconf"] [--no-build]
# `--infer`: the type inference table written for the one image (`type-infer <image> --table <file>`): field sites whose
# receiver it proves read and write their slot directly, and those bodies install only on that program (aot.md, aot-5).
# Runs aot-gen (lane profile) over the images into runtime/crates/game-aot/src/gen (build output), then builds the bworld
# examples with the `aot` feature. Relative paths (images, `list:` files) are taken from the calling directory. Prints cargo's time for the build. Target: runtime/target-lane (CARGO_TARGET_DIR).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
rt="$root/runtime"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$rt/target-lane}"
# An absolute path the generator (a native program on Windows) can open.
abs() { if command -v cygpath >/dev/null 2>&1; then cygpath -m "$(realpath "$1")"; else realpath "$1"; fi; }
images=()
gen_args=()
examples="explore hostconf"
build=1
while [ $# -gt 0 ]; do
	case "$1" in
		--procs) spec="$2"; case "$spec" in list:*) spec="list:$(abs "${spec#list:}")" ;; esac; gen_args+=(--procs "$spec"); shift 2 ;;
		--infer) gen_args+=(--infer "$(abs "$2")"); shift 2 ;;
		--examples) examples="$2"; shift 2 ;;
		--no-build) build=0; shift ;;
		*) images+=("$(abs "$1")"); shift ;;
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
