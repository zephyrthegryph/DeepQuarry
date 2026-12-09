# shellcheck shell=bash
# zero_fill_repair <worktree> <who>: puts the index's bytes back into tracked files that were found ZERO-FILLED (every byte 0) while git's
# stat cache calls them clean. Sourced by tools/post_push_check.sh (before every switch of its worktree) and tools/lane_pool.sh (at lease and
# at release), the one implementation of the repair.
#
# Why: tracked files keep turning up zero-filled at their recorded size and mtime (24 in the health worktree in November 2026; markers.dm in
# pool-c1 and limbs.dm in pool-3 in December). Git trusts its stat cache, so `git status` calls them clean and no switch rewrites them, and a
# build reads zeros. The cause is not known; every repair is appended to a durable log so it can be looked for.
#
# Never touches a file with any other change: a file whose content differs from the index but is not all zeros (somebody's work, or a
# different corruption) is named and left alone. Symlinks and submodules are skipped.
#
# The log (ZERO_FILL_LOG, default <cache>/lane-pool/zero-fill.tsv, a state table of tools/ci/disk_budget.toml) has one line per repaired
# file: time (UTC), who (the slot or checker), worktree, path, size in bytes, size modulo 4096 (the NTFS cluster) and the file's mtime,
# so a pattern (slots, dates, sizes, clusters) can be looked for.
zero_fill_log_path() { printf '%s' "${ZERO_FILL_LOG:-${TOOLS_CACHE_ROOT:-E:/fluff-cache}/lane-pool/zero-fill.tsv}"; }
zero_fill_repair() { # <worktree> <who>
	local wt="$1" who="${2:-?}" list sums bad f size mt log n=0 nz
	list="$(git -C "$wt" -c core.quotePath=false ls-files -s 2>/dev/null | awk -F'\t' '{split($1, a, " "); if (a[1] != "120000" && a[1] != "160000") print a[2] "\t" $2}')" || return 0
	[ -n "$list" ] || return 0
	sums="$(cut -f2- <<<"$list" | (cd "$wt" && git hash-object --stdin-paths 2>/dev/null))" || { echo "zero_fill_repair: could not hash $wt (a tracked file missing?); not checked"; return 0; }
	bad="$(paste <(printf '%s\n' "$list") <(printf '%s\n' "$sums") | awk -F'\t' '$1 != $3 {print $2}')"
	[ -n "$bad" ] || return 0
	log="$(zero_fill_log_path)"
	while IFS= read -r f; do
		[ -f "$wt/$f" ] || continue
		size="$(stat -c %s "$wt/$f" 2>/dev/null || echo 0)"
		nz="$(tr -d '\000' <"$wt/$f" | head -c 1 | wc -c)"
		if [ "$size" -eq 0 ] || [ "$nz" -ne 0 ]; then
			echo "zero_fill_repair: $f differs from the index but is not zero-filled; left alone"
			continue
		fi
		mt="$(stat -c %y "$wt/$f" 2>/dev/null)"
		echo "zero_fill_repair: repairing $f ($size bytes, all zero, git's stat cache calls it clean)"
		git -C "$wt" cat-file blob ":$f" >"$wt/$f" || return 1
		n=$((n + 1))
		mkdir -p "${log%/*}" 2>/dev/null
		printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$who" "$wt" "$f" "$size" "$((size % 4096))" "$mt" >>"$log" 2>/dev/null ||
			echo "zero_fill_repair: could not append to $log"
	done <<<"$bad"
	[ "$n" -eq 0 ] || git -C "$wt" update-index -q --refresh >/dev/null 2>&1
	return 0
}
