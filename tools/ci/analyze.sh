#!/usr/bin/env bash
# Prints the path of the `analyze` lint engine binary (tools/analyze), building it first when stale
# (the shared binary cache, else cargo's own up-to-date check: a no-op, about a second, when nothing changed).
#
#   bin=$(bash tools/ci/analyze.sh) && "$bin" check --ci
#
# ANALYZE_BUILD_PROFILE picks the cargo profile: release (the default in CI and the push gate) or dev-fast (the local default). ANALYZE_NO_BUILD=1 reuses an
# existing binary without asking cargo (a CI step that already built it). CARGO_TARGET_DIR is honoured.
set -euo pipefail
# Below normal priority, for this script and everything it starts (cargo and rustc, the analyzer, git): the machine is also the user's desktop.
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../run_below_normal.sh"
root="$(cd "$(dirname "$0")/../.." && pwd)"
manifest="$root/tools/analyze/Cargo.toml"
# Default profile matches tools/build/build.ts: release in CI, else dev-fast (incremental, no LTO).
if [ -n "${ANALYZE_BUILD_PROFILE:-}" ]; then
	profile="$ANALYZE_BUILD_PROFILE"
elif [ -n "${CI:-}" ]; then
	profile="release"
else
	profile="dev-fast"
fi
exe="analyze"
case "$(uname -s 2>/dev/null || echo unknown)" in
	MINGW* | MSYS* | CYGWIN*) exe="analyze.exe" ;;
esac
target_dir="${CARGO_TARGET_DIR:-$root/tools/analyze/target}"
bin="$target_dir/$profile/$exe"
if [ -n "${ANALYZE_NO_BUILD:-}" ] && [ -x "$bin" ]; then
	# The same path holds either this tree's own analyzer (ANALYZE_STANDALONE=1 builds it) or a link to the published compiler (any other build
	# writes `<bin>.target`). Reusing it unchecked once linted a lane's own analyzer changes with the published compiler: refuse that mix-up.
	if [ "${ANALYZE_STANDALONE:-}" = 1 ] && [ -e "$bin.target" ]; then
		echo "analyze: ANALYZE_NO_BUILD=1 with ANALYZE_STANDALONE=1, but $bin is a link to the compiler $(cat "$bin.target" 2>/dev/null), not this tree's analyzer; build it (drop ANALYZE_NO_BUILD)" >&2
		exit 1
	fi
	echo "$bin"
	exit 0
fi
# The release binary goes through the build tool's analyze-build target: it restores the binary from the
# shared content-addressed cache (ANALYZE_BIN_CACHE, E:/fluff-cache/analyze-bin) when another worktree already
# built these sources, and builds and stores it otherwise. A fresh worktree then needs no cargo build.
if [ "$profile" != "debug" ] && [ -z "${ANALYZE_DIRECT_CARGO:-}" ]; then
	"$root/tools/build/build.sh" analyze-build >&2 || {
		echo "analyze: tools/build/build.sh analyze-build failed" >&2
		exit 1
	}
	if [ -x "$bin" ]; then
		echo "$bin"
		exit 0
	fi
fi
if ! command -v cargo >/dev/null 2>&1; then
	if [ -x "$bin" ]; then
		echo "$bin"
		exit 0
	fi
	echo "analyze: cargo not found and $bin is missing; install rustup (see verdigris/README.md)" >&2
	exit 1
fi
args=(build --quiet --manifest-path "$manifest")
if [ "$profile" != "debug" ]; then
	args+=(--profile "$profile")
fi
# One-shot builds are not incremental (a corrupt incremental cache is what makes rustc panic); CARGO_INCREMENTAL_MODE=1 opts a dev build back in.
# A rustc panic deletes the target's incremental directories and retries once.
if [ "${CARGO_INCREMENTAL_MODE:-0}" != "1" ]; then export CARGO_INCREMENTAL=0; fi
cargo_log="$(mktemp)"
if ! cargo "${args[@]}" 2> >(tee "$cargo_log" >&2); then
	if grep -qiE 'the compiler unexpectedly panicked|internal compiler error' "$cargo_log"; then
		echo "analyze: rustc panicked; removing the incremental directories of $target_dir and retrying once" >&2
		rm -rf "$target_dir"/*/incremental "$target_dir"/*/*/incremental
		RUSTC_WRAPPER="" CARGO_BUILD_RUSTC_WRAPPER="" cargo "${args[@]}" >&2 || { rm -f "$cargo_log"; exit 1; }
	else
		rm -f "$cargo_log"
		exit 1
	fi
fi
rm -f "$cargo_log"
echo "$bin"
