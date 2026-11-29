#!/bin/sh
set -e
cd "$(dirname "$0")"
# Build exactly this checkout: pin the root from the script's own location and
# disable Bun's shared transpiler cache (it can cross worktrees; see build.ts).
# DQ_BUILD_ROOT_FROM_GIT: the root is git's toplevel of this script's own checkout, so build.ts need not ask git again (it still
# compares the roots).
if DQ_BUILD_ROOT="$(git -C ../.. rev-parse --show-toplevel 2>/dev/null)"; then
	DQ_BUILD_ROOT_FROM_GIT="$DQ_BUILD_ROOT"
	export DQ_BUILD_ROOT_FROM_GIT
else
	DQ_BUILD_ROOT="$(cd ../.. && pwd)"
fi
export DQ_BUILD_ROOT
export BUN_RUNTIME_TRANSPILER_CACHE_PATH=0
exec ../bootstrap/javascript.sh build.ts "$@"
