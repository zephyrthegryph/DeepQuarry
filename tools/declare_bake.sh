#!/usr/bin/env bash
# Prints the declaration bake of a compiled world (code/engine/declare/baked_tables.dm), making it first when the image has none:
#
#   tables="$(bash tools/declare_bake.sh fluffstation.test.dmb)" || exit 1
#   params="...&declare-tables=$tables"
#
# Every world reads its declaration tables from this file (world param declare-tables) and builds none; a world started without it
# crashes at its first table. Launchers in tools/build/build.ts call ensureDeclareBake() themselves; this is for the scripts that start
# a world directly (runtime/tools: the pair and RustyDream boots). Run from the worktree root.
set -euo pipefail
dmb="${1:-fluffstation.test.dmb}"
out="$(bash tools/build/build.sh declare-bake --dmb="$dmb" 2>&1)" || { printf '%s\n' "$out" >&2; exit 1; }
file="$(printf '%s\n' "$out" | sed -n 's/^DECLARE_TABLES=//p' | tail -n 1)"
if [ -z "$file" ]; then
	printf '%s\n' "$out" >&2
	echo "declare_bake.sh: the build printed no DECLARE_TABLES line" >&2
	exit 1
fi
printf '%s\n' "$file"
