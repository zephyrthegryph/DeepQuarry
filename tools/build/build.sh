#!/bin/sh
set -e
export BUILD_SHELL_START="${EPOCHREALTIME:-}"
case "$0" in
    */*) cd "${0%/*}" ;;
esac
# Build exactly this checkout: pin the root from the script's own location and
# disable Bun's shared transpiler cache (it can cross worktrees; see build.ts).
# CHECKOUT_BUILD_ROOT_FROM_GIT: the root is git's toplevel of this script's own checkout, so build.ts need not ask git again (it still
# compares the roots).
if CHECKOUT_BUILD_ROOT="$(git -C ../.. rev-parse --show-toplevel 2>/dev/null)"; then
	CHECKOUT_BUILD_ROOT_FROM_GIT="$CHECKOUT_BUILD_ROOT"
	export CHECKOUT_BUILD_ROOT_FROM_GIT
else
	CHECKOUT_BUILD_ROOT="$(cd ../.. && pwd)"
fi
export CHECKOUT_BUILD_ROOT
export BUN_RUNTIME_TRANSPILER_CACHE_PATH=0
export BUILD_ROOT_READY="${EPOCHREALTIME:-}"
set -- build.ts "$@"
BuildBootstrapDir=../bootstrap
. ../bootstrap/javascript.sh
