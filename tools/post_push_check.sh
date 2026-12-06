#!/usr/bin/env bash
# Report-only health of master: boots the newest origin/master after a landing (about 3 minutes, one test-world slot). It never blocks or delays a landing.
#
#   bash tools/post_push_check.sh start     # returns at once; tools/land.sh calls it after every push
#   bash tools/post_push_check.sh status    # the verdict
#
# A burst of pushes checks only the newest master: one runner at a time, which looks again when it finishes. No check starts under HEALTH_MIN_FREE_GB (16) free RAM.
# State under E:/fluff-cache/health (HEALTH_STATE): verdict.txt (status=pass|FAIL|unknown, sha, last_good, range, log, time), history.tsv, and MASTER_BROKEN.txt, present
# only while master fails, naming the first bad range. land.sh prints it on every landing. An infrastructure failure (no result) is status=unknown, never MASTER_BROKEN.
set -uo pipefail
# Below normal priority, for this script and everything it starts (cargo and rustc, the analyzer, git): the machine is also the user's desktop.
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/run_below_normal.sh"
# Everything is in functions and main runs on the last line: bash has read the whole file before the checkout may change under it.
# The boot check compiles through the shared dmbc daemon like every other build (user order 2026-12-06); a caller sets NATIVE_NO_DAEMON=1
# on purpose for a one-shot compile.
STATE="${HEALTH_STATE:-E:/fluff-cache/health}"
WT="${HEALTH_WT:-E:/projects/dq-wt/health}"
MIN_GB="${HEALTH_MIN_FREE_GB:-16}"
LOCK="$STATE/run.lock"

now() { date -u +%Y-%m-%dT%H:%M:%SZ; }
free_gb() { awk '/^MemAvailable:/ {a=$2} /^MemFree:/ {f=$2} END {print int((a ? a : f) / 1048576)}' /proc/meminfo 2>/dev/null || echo 999; }
field() { sed -n "s/^$2=//p" "$1" 2>/dev/null | head -n 1; }

. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/lockfile.sh"
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/detach_process.sh" # the runner outlives the landing shell: a hidden console of its own (no window per git)
# One runner at a time (tools/lib/lockfile.sh: broken only when its holder is dead; an unrecorded lock after a minute). An older copy of this
# script recorded its pid inside the lock (run.lock/pid): that record is honoured too.
take_lock() {
	mkdir -p "$STATE"
	if [ -f "$LOCK/pid" ] && [ ! -f "$LOCK.owner" ]; then
		local p=""; read -r p <"$LOCK/pid" 2>/dev/null
		if [ -n "$p" ] && kill -0 "$p" 2>/dev/null; then return 1; fi
		rm -f "$LOCK/pid"; rmdir "$LOCK" 2>/dev/null
	fi
	take_lockfile "$LOCK" 0 60 || return 1
	trap 'drop_lockfile "$LOCK"' EXIT
}

ensure_wt() {
	[ -e "$WT/.git" ] && return 0
	git -C "$REPO" worktree add -q --detach "$WT" origin/master
}

# Tracked files a build regenerates (gen_dme.py, gen_mapping_dme.py). A boot that rewrites one (a master whose committed manifest is stale)
# leaves the private worktree dirty and the next `git switch --detach` would abort ("local changes would be overwritten"), wedging the
# checker at status=unknown. Before every switch, settle() puts HEAD's content back in these files and in the index (a hand-staged copy
# too). They are build output in the checker's own worktree, never anyone's work. Any other local change is left alone; the switch reports it.
GENERATED="fluffstation.dme fluffstation.mapping.dme maps/~mapping/variant_stubs.dm"
settle() { # <worktree>
	local f blob
	for f in $GENERATED; do
		blob="$(git -C "$1" rev-parse -q --verify "HEAD:$f" 2>/dev/null)" || continue
		git -C "$1" diff --quiet HEAD -- "$f" 2>/dev/null && continue
		echo "post_push_check: settling regenerated $f to HEAD's content before switching"
		git -C "$1" cat-file blob "$blob" >"$1/$f" || return 1
		git -C "$1" update-index -q --cacheinfo "100644,$blob,$f" || return 1
		git -C "$1" update-index -q --refresh >/dev/null 2>&1
	done
	return 0
}

# A tracked file whose bytes no longer match its blob while its size and mtime still do is invisible to git (the stat cache says clean),
# so no switch ever rewrites it. In November 2026 24 files of this worktree (Rust, DM, icons) were found zero-filled at their recorded size
# and the checker reported status=unknown (a dmbc build failure) from 13 November to 30 November. Before every switch, repair() hashes
# every tracked file against the index (seconds) and writes the index's content back into any that differ, naming each. Like settle(),
# it touches only the checker's own worktree, never anyone's work.
repair() { # <worktree>
	local list sums bad f
	list="$(git -C "$1" -c core.quotePath=false ls-files -s | awk -F'\t' '{split($1, a, " "); if (a[1] != "120000" && a[1] != "160000") print a[2] "\t" $2}')" || return 0
	sums="$(cut -f2- <<<"$list" | (cd "$1" && git hash-object --stdin-paths))" || { echo "post_push_check: could not hash $1 (a tracked file missing?); not repaired"; return 0; }
	bad="$(paste <(printf '%s\n' "$list") <(printf '%s\n' "$sums") | awk -F'\t' '$1 != $3 {print $2}')"
	[ -n "$bad" ] || return 0
	while IFS= read -r f; do
		echo "post_push_check: repairing $f: its content differs from the index while git's stat cache calls it clean"
		git -C "$1" cat-file blob ":$f" >"$1/$f" || return 1
	done <<<"$bad"
	git -C "$1" update-index -q --refresh >/dev/null 2>&1
	return 0
}

# One boot of <sha>. Prints pass, FAIL or unknown; the log is $STATE/last.log.
boot() {
	local sha="$1" out
	if [ -n "${HEALTH_CMD:-}" ]; then
		$HEALTH_CMD "$sha" >"$STATE/last.log" 2>&1
	else
		( cd "$WT" && settle "$WT" && repair "$WT" && git switch -q --detach "$sha" && bash tools/focused_test.sh --force --boot ) >"$STATE/last.log" 2>&1
	fi
	out="$(sed -n 's/^FOCUSED RESULT: //p' "$STATE/last.log" | tail -n 1)"
	case "$out" in
		*"[exit "*|*"not clean"*) echo FAIL ;; # rc != 0 with 0 failed: the boot gate, watchdog or a crash
		*" passed, 0 failed"*) echo pass ;;
		*" failed"*) case "$out" in *"no results"*) echo unknown ;; *) echo FAIL ;; esac ;;
		*) echo unknown ;;
	esac
}

record() { # <status> <sha>
	local status="$1" sha="$2" good range log
	good="$(field "$STATE/verdict.txt" last_good)"
	log="$STATE/log-${sha:0:12}.log"; cp -f "$STATE/last.log" "$log" 2>/dev/null
	range=""
	[ "$status" = pass ] && good="$sha"
	if [ "$status" = FAIL ]; then range="${good:-unknown}..$sha"; fi
	printf 'status=%s\nsha=%s\nlast_good=%s\nrange=%s\nlog=%s\ntime=%s\n' "$status" "$sha" "$good" "$range" "$log" "$(now)" >"$STATE/verdict.tmp" && mv -f "$STATE/verdict.tmp" "$STATE/verdict.txt"
	printf '%s\t%s\t%s\t%s\n' "$(now)" "$status" "$sha" "$range" >>"$STATE/history.tsv"
	case "$status" in
		FAIL) printf 'MASTER DOES NOT BOOT at %s (first bad range %s), checked %s.\nLog: %s\n%s\n' "$sha" "$range" "$(now)" "$log" "$(grep -m3 -E 'FAILED|error|Boot was not clean' "$log" | cut -c1-200)" >"$STATE/MASTER_BROKEN.txt" ;;
		pass) rm -f "$STATE/MASTER_BROKEN.txt" ;;
	esac
}

run() {
	take_lock || exit 0
	while :; do
		git -C "$REPO" fetch -q origin || exit 0
		local sha; sha="$(git -C "$REPO" rev-parse origin/master)"
		[ "$sha" != "$(field "$STATE/verdict.txt" sha)" ] || exit 0
		local waited=0
		while [ "$(free_gb)" -lt "$MIN_GB" ]; do
			waited=$((waited + 1)); [ "$waited" -le "${HEALTH_RAM_WAITS:-60}" ] || exit 0 # the next landing starts it again
			sleep "${HEALTH_POLL:-60}"
		done
		sha="$(git -C "$REPO" fetch -q origin; git -C "$REPO" rev-parse origin/master)" # the newest, after any wait
		[ -n "${HEALTH_CMD:-}" ] || ensure_wt || exit 0
		record "$(boot "$sha")" "$sha"
	done
}

main() {
	REPO="${HEALTH_REPO:-$(git rev-parse --show-toplevel 2>/dev/null)}"
	# the health worktree outlives the lane that started the runner: a released or removed lane must not end its loop
	[ -n "${HEALTH_REPO:-}" ] || [ ! -e "$WT/.git" ] || REPO="$WT"
	case "${1:-status}" in
		start)
			mkdir -p "$STATE"
			detach_process "$STATE/runner.log" bash "$0" run
			;;
		run) run ;;
		settle) settle "${2:?settle <worktree>}" ;; # the self-test calls it
		repair) repair "${2:?repair <worktree>}" ;; # the self-test calls it
		status)
			[ ! -f "$STATE/MASTER_BROKEN.txt" ] || cat "$STATE/MASTER_BROKEN.txt"
			cat "$STATE/verdict.txt" 2>/dev/null || echo "no check has run yet"
			;;
		*) sed -n '2,10p' "$0"; exit 2 ;;
	esac
}
main "$@"
