#!/usr/bin/env bash
# Leases taken before the cache root was renamed (the old root E:/dq-cache) must stay releasable. This file is the one place the old
# root's name survives, on purpose: it is read, never written or deleted (the user removes the old folder by hand). The lane pool
# sources it right after it names its state directory; the first run copies the old leases over, later runs find the stamp and do nothing.
LEGACY_CACHE_ROOT="${LEGACY_CACHE_ROOT:-E:/dq-cache}"
legacy_cache_migrate_leases() { # <new lane-pool state dir>
	local new="$1" old="$LEGACY_CACHE_ROOT/lane-pool" f
	[ -d "$old" ] || return 0
	[ -f "$new/.legacy-migrated" ] && return 0
	mkdir -p "$new" 2>/dev/null || return 0
	for f in "$old"/*.lease; do
		[ -f "$f" ] || continue
		[ -e "$new/${f##*/}" ] || cp -p "$f" "$new/${f##*/}"
	done
	: >"$new/.legacy-migrated"
	echo "lane_pool: copied the leases of the old cache root ($old) into $new" >&2
}
