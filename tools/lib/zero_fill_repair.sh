# shellcheck shell=bash
# zero_fill_repair <worktree> <who>: puts the index's bytes back into tracked files that were found ZERO-FILLED (all of the file, or runs of
# it, read back as 0 bytes at an unchanged size) while git's stat cache calls them clean. Sourced by tools/post_push_check.sh (before every
# switch of its worktree) and tools/lane_pool.sh (at lease and at release), the one implementation of the repair.
#
# Why: tracked files keep turning up zero-filled at their recorded size and mtime (24 in the health worktree in November 2026; markers.dm in
# pool-c1, limbs.dm in pool-3, look_cache_key.txt in pool-5, decor.dmi.toml in pool-7 in December). Some are zeroed only in part: in
# December southern_cross-6.dmm (pool-2) read 69632 zero bytes at 49152, and three icons in pool-c2 had runs of 12288, 262144 and 8290
# bytes, every run starting on a 4096-byte boundary. Git trusts its stat cache, so `git status` calls them clean and no switch rewrites them,
# and a build reads zeros. The cause is not known; every repair is appended to a durable log so it can be looked for.
#
# Never touches a file with any other change: a file whose size differs from the index's blob, or that differs from it anywhere in a byte
# that is not 0 (somebody's work, or a different corruption), is named and left alone. Symlinks and submodules are skipped.
#
# The log (ZERO_FILL_LOG, default <cache>/lane-pool/zero-fill.tsv, a state table of tools/ci/disk_budget.toml) has one line per repaired
# file: time (UTC), who (the slot or checker), worktree, path, size in bytes, size modulo 4096 (the NTFS cluster), the file's mtime and the
# differing zero runs as offset+length (comma separated), so a pattern (slots, dates, sizes, clusters) can be looked for.
zero_fill_log_path() { printf '%s' "${ZERO_FILL_LOG:-${TOOLS_CACHE_ROOT:-E:/fluff-cache}/lane-pool/zero-fill.tsv}"; }
# zero_fill_runs <file> <blob file>: when the sizes match and every byte where <file> differs from <blob file> is 0, prints the zero runs of
# <file> that hold the differences as offset+length,offset+length and succeeds; prints nothing and fails otherwise. cmp -l lists only the
# differing bytes (1-based offset, then both bytes in octal; its exit 1 for "differ" is ignored, callers may run under pipefail), and a blob byte that happens to be 0 splits a zeroed range into many; so runs
# less than 4096 bytes apart are merged when one cmp against /dev/zero shows the merged span all zero (the span is kept split otherwise).
zero_fill_runs() {
	local runs span o l out="" r
	[ "$(stat -c %s "$1")" = "$(stat -c %s "$2")" ] || return 1
	runs="$({ LC_ALL=C cmp -l "$1" "$2" 2>/dev/null || :; } | awk '
		$2 != 0 { bad = 1; exit }
		{ o = $1 - 1; if (n && o == s + l) l++; else { if (n) print s, l; s = o; l = 1; n = 1 } }
		END { if (bad || !n) exit 1; print s, l }')" || return 1
	# Merge into spans (gaps under 4096); each span lists its own runs so a span that is not all zero can be printed split.
	while IFS= read -r span; do
		read -r o l r <<<"$span"
		if [ -z "$r" ] || cmp -s -i "$o:0" -n "$l" "$1" /dev/zero; then out="$out${out:+,}$o+$l"; else out="$out${out:+,}$r"; fi
	done < <(awk '
		{ if (n && $1 - (s + l) < 4096) { l = $1 + $2 - s; parts = parts "," $1 "+" $2; k++ } else { if (n) print s, l, (k > 1 ? parts : ""); s = $1; l = $2; parts = $1 "+" $2; k = 1; n = 1 } }
		END { if (n) print s, l, (k > 1 ? parts : "") }' <<<"$runs")
	printf '%s\n' "$out"
}
zero_fill_repair() { # <worktree> <who>
	local wt="$1" who="${2:-?}" list sums bad f size mt log n=0 runs blob
	list="$(git -C "$wt" -c core.quotePath=false ls-files -s 2>/dev/null | awk -F'\t' '{split($1, a, " "); if (a[1] != "120000" && a[1] != "160000") print a[2] "\t" $2}')" || return 0
	[ -n "$list" ] || return 0
	sums="$(cut -f2- <<<"$list" | (cd "$wt" && git hash-object --stdin-paths 2>/dev/null))" || { echo "zero_fill_repair: could not hash $wt (a tracked file missing?); not checked"; return 0; }
	bad="$(paste <(printf '%s\n' "$list") <(printf '%s\n' "$sums") | awk -F'\t' '$1 != $3 {print $2}')"
	[ -n "$bad" ] || return 0
	log="$(zero_fill_log_path)"
	blob="$(mktemp)" || return 0
	while IFS= read -r f; do
		[ -f "$wt/$f" ] || continue
		git -C "$wt" cat-file blob ":$f" >"$blob" || continue
		if ! runs="$(zero_fill_runs "$wt/$f" "$blob")"; then
			echo "zero_fill_repair: $f differs from the index but is not zero-filled; left alone"
			continue
		fi
		size="$(stat -c %s "$wt/$f")"; mt="$(stat -c %y "$wt/$f" 2>/dev/null)"
		echo "zero_fill_repair: repairing $f ($size bytes; zero runs at offset+length $runs; git's stat cache calls it clean)"
		cat "$blob" >"$wt/$f" || { rm -f "$blob"; return 1; }
		n=$((n + 1))
		mkdir -p "${log%/*}" 2>/dev/null
		printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$who" "$wt" "$f" "$size" "$((size % 4096))" "$mt" "$runs" >>"$log" 2>/dev/null ||
			echo "zero_fill_repair: could not append to $log"
	done <<<"$bad"
	rm -f "$blob"
	[ "$n" -eq 0 ] || git -C "$wt" update-index -q --refresh >/dev/null 2>&1
	return 0
}
