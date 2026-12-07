#!/usr/bin/env bash
# dmb-equiv --all --ignore-debug --ignore-order of two output pairs (doc incremental_core.md, the equivalence standard).
#
#   bash tools/dmb/scripts/incremental_bench/equiv.sh <daemon-dir> <cold-dir> [out.txt]
#
# Each directory holds one <name>.dmb and <name>.rsc. dmb-equiv is built (release) into this worktree's cargo target for it
# (tools/cargo_target_dir.sh dmb-equiv) through the machine's cargo slot. Prints the verdict line; exit 0 when EQUIVALENT.
set -uo pipefail
a="${1:?usage: equiv.sh <daemon-dir> <cold-dir> [out.txt]}"
b="${2:?usage: equiv.sh <daemon-dir> <cold-dir> [out.txt]}"
report="${3:-$a/../equiv.txt}"
here="$(cd "$(dirname "$0")" && pwd)"
root="$(git -C "$here" rev-parse --show-toplevel)"
cd "$root" || exit 1
target="$(bash tools/cargo_target_dir.sh dmb-equiv)"
CARGO_TARGET_DIR="$target" bash tools/machine_slots.sh run cargo --label dmb-equiv -- \
	cargo build --release -p dmb-equiv --manifest-path tools/dmb/Cargo.toml >/dev/null 2>&1 || {
	echo "equiv: dmb-equiv build failed" >&2
	exit 2
}
dmb_a=$(ls "$a"/*.dmb) rsc_a=$(ls "$a"/*.rsc) dmb_b=$(ls "$b"/*.dmb) rsc_b=$(ls "$b"/*.rsc)
"$target/release/dmb-equiv" "$dmb_a" "$dmb_b" --rsc "$rsc_a" "$rsc_b" --all --ignore-debug --ignore-order >"$report" 2>&1
code=$?
grep -E "EQUIVALENT|DIFFERENT|differ" "$report" | tail -3
exit $code
