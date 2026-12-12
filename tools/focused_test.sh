#!/usr/bin/env bash
# Run only the named unit tests. Works on Linux and in Git Bash on Windows.
#
#   bash tools/focused_test.sh expedition_generates_site [...]      # bare name
#   bash tools/focused_test.sh /datum/unit_test/expedition_generates_site
#   bash tools/focused_test.sh 'expedition_*'                        # glob over the test types (quote it)
#   bash tools/focused_test.sh --repeat=5 belly_damage                  # run it 5 times, report each
#   bash tools/focused_test.sh --full-map /datum/unit_test/...          # boot Southern Cross instead of the test map
#   bash tools/focused_test.sh --some-flag=x name                       # any other --flag goes to dm-test
#   bash tools/focused_test.sh --profile-tests name                     # per-test proc profile (data/logs/runN/profile/)
#   bash tools/focused_test.sh --boot                                   # boot only: fails on any boot runtime or warning
#   bash tools/focused_test.sh --bless xform_pin                      # snapshot tests rewrite their recorded rows (doc/rewrite/snapshot_pins.md)
#   bash tools/focused_test.sh --split-slow <slow-test> boot_gate    # SLOW_TESTS in a second world, at the same time
#   bash tools/focused_test.sh --detach <tests>                         # start in the background; prints a run id
#   bash tools/focused_test.sh --status <runid>                         # poll a detached run (exit 0 passed, 1 failed, 3 running)
#   bash tools/focused_test.sh --rerun-failed [data/test-runs/X.json]   # run only what failed in the last run (or in that record)
#   bash tools/focused_test.sh --force <tests>                          # run a list again that the guard below refuses
#
# The rerun guard ("diagnose before re-running"): the same list of arguments on the same tree (HEAD, tracked changes and untracked
# sources identical) is not run twice within FOCUS_RERUN_WINDOW_MIN (default 120) minutes. A list that passed is not rerun and
# reports the earlier result (exit 0); a list that failed is refused (exit 4) with a pointer to the log, because the same tests on
# the same code fail the same way: read the log and the code first. --rerun-failed runs only the failures of the last run (the
# way to check a flake), --force runs the list anyway, and any edit to the tree lets a run through by itself. --bless, --repeat=N and
# --list are never guarded. The record is data/focused-runs/ledger.tsv.
#
# A name that would run no test is refused before anything compiles: an abstract parent (its `abstract_type` is itself; the runner skips it, so
# naming it ran none of its children, silently) is named with its children, and a glob that matches only abstract parents is refused. After
# the run every asked test must be in the record as passed, failed or skipped: one that is not is named and the run exits 5.
#
# Every run ends with one line: "FOCUSED RESULT: N passed, M failed (json: path)". A merge agent keeps that line and the
# exit code; it must not hand back while a run is going: start with --detach and poll --status (agent_workflow.md section 9).
#
# --split-slow runs the slow tests (SLOW_TESTS, default none) in a second world beside
# the rest, from the same compiled .dmb (second dm-test = run2: its own run slot, port, log dir, spritesheet dir). The
# summaries merge into one data/test-runs/<id>_focused.json and one exit code. It is on by default when the selection holds
# both a slow test and some other test; --no-split-slow (or FOCUS_SPLIT=0) turns it off. It is never used with --bless or
# --repeat.
#
# The look pins are deleted (2026-10-17). --full, --look-shards=N, --look-order=, --look-dump= are accepted and ignored with a note.
#
# Every run fails when the world logged a runtime or a warning before its first test (the boot gate,
# doc/rewrite/boot_gate.md); the build prints "BOOT GATE" with the first warnings when it trips.
#
# An exhaustive-tier test (tier = TEST_TIER_EXHAUSTIVE, normally only in CI via dm-test --tier=all) is refused here unless
# --allow-exhaustive is passed (see "Caps" above).
#
# Caps (the user's ruling: a lane never starts a long run). A test whose tier is exhaustive, or that has exhaustive subtypes, is
# REFUSED unless --allow-exhaustive is passed; the message names its /representative when there is one. The whole run has a hard
# wall-clock cap: FOCUSED_MAX_MIN minutes of RUN time (the clock starts when the run first holds a machine slot; queueing behind other
# lanes' compiles is reported as "queued N min" and not counted; a run that gets no slot in FOCUSED_QUEUE_MAX_SEC, default 5400, is
# stopped. Do not wrap this tool in `timeout`: the built-in cap replaces it) (default 10; above 10 it is clamped to 10 unless --allow-exhaustive). tools/run_guard.js
# watches the run: at the cap it kills the run's DreamDaemon worlds (and the runner that would start more; worlds register in
# $FOCUSED_WORLD_REGISTRY) and reaps their machine slots, and it does the same the moment this shell dies or is killed, so a stopped task leaves no orphaned worlds.
#
# A name without a leading slash gets /datum/unit_test/ prepended. A name
# containing * ? or [ is matched against every /datum/unit_test type defined
# under code/ and expands to all matches (it fails if nothing matches).
#
# --list prints the expansion (one /datum/unit_test name per line) and exits
# without compiling or running; use it to check a glob.
#
# The test names go to the unit-test world as `dm-test --focus=...` (the
# test-focus world param); no source file is edited, so concurrent runs and
# other agents can't clear or add to this run's focus, and every focus set
# reuses the same compiled .dmb. Each run gets its own .dmb copy, port, log
# directory and results file (data/runs/runN), and is killed after
# FOCUS_TIMEOUT_MINUTES (default 15; 45 for a sweep or slow group) with the last log lines printed. The hard wall-clock cap
# (FOCUSED_MAX_MIN, 10 without --allow-exhaustive) still wins over it.
set -euo pipefail
# A focused run compiles through the shared dmbc daemon (user order 2026-12-06, reversing the 2026-10-28 daemon-less order): a retained
# session answers a body edit in seconds where a one-shot compile rebuilds the front end in a new process. Nothing here sets
# NATIVE_NO_DAEMON; a caller that wants a one-shot compile (a benchmark) sets NATIVE_NO_DAEMON=1 on purpose.

cd "$(dirname "$0")/.."
. tools/run_below_normal.sh
. tools/lib/detach_process.sh # detached runs and the run guard get a hidden console of their own (no window per child)

RUN_DIR="data/focused-runs"

# --status <runid> prints a detached run's status file and exits 0 (passed), 1 (failed), 3 (still running), 2 (unknown).
# With no id it lists the newest runs. The status file is plain key=value text (state, started, finished, json, ...).
status_cmd() {
	local id="${1:-}" f state
	if [ -z "$id" ]; then
		for f in $(ls -t "$RUN_DIR"/*.status 2>/dev/null | head -10 || true); do
			echo "$(basename "$f" .status): $(sed -n 's/^state=//p' "$f") $(sed -n 's/^result=//p' "$f")"
		done
		exit 0
	fi
	f="$RUN_DIR/$id.status"
	[ -f "$f" ] || { echo "no such focused run: $id (looked for $f)" >&2; exit 2; }
	cat "$f"
	state="$(sed -n 's/^state=//p' "$f")"
	if [ "$state" = "running" ]; then
		echo "elapsed_s=$(( $(date +%s) - $(sed -n 's/^started_epoch=//p' "$f") ))"
		echo "--- last log lines ($RUN_DIR/$id.log)"
		tail -n 8 "$RUN_DIR/$id.log" 2>/dev/null || true
	fi
	case "$state" in passed) exit 0 ;; failed) exit 1 ;; running) exit 3 ;; *) exit 2 ;; esac
}

prev=""
detach=0
passthrough=()
for arg in "$@"; do
	if [ "$prev" = "--status" ]; then status_cmd "$arg"; fi
	case "$arg" in
		--status) prev="--status"; continue ;;
		--status=*) status_cmd "${arg#--status=}" ;;
		--detach) detach=1; continue ;;
	esac
	prev=""
	passthrough+=("$arg")
done
[ "$prev" = "--status" ] && status_cmd ""

# ---- The rerun guard ---------------------------------------------------------------------------------------------------------
LEDGER="$RUN_DIR/ledger.tsv"

# The untracked, not-ignored files under the given paths (all of them with none): their names, then their content hashes, so an
# edit to an untracked file moves whatever hashes this. One `git hash-object` for the whole list, so it stays fast.
untracked_state() {
	local names
	names="$(git -c core.quotepath=off ls-files -o --exclude-standard -- "$@" 2>/dev/null)" || return 0
	[ -n "$names" ] || return 0
	printf '%s\n' "$names"
	printf '%s\n' "$names" | git hash-object --stdin-paths 2>/dev/null
}

# A digest of the tree a run tests: HEAD, the tracked changes and every untracked file. Any edit moves it.
tree_digest() {
	# every untracked non-ignored file, as focused_compile_key does: the compiled inputs span interface/, maps/, icons/, config/ and html/ too
	{ git rev-parse HEAD; git diff HEAD; untracked_state; } 2>/dev/null | sha1sum | cut -c1-16
}

# One ledger row per finished run: epoch, key, exit code, failed count, result json, head, the arguments.
ledger_add() { # rc failed json
	[ -n "${FOCUS_KEY:-}" ] || return 0
	mkdir -p "$RUN_DIR"
	printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$(date +%s)" "$FOCUS_KEY" "$1" "$2" "${3:-}" "$(git rev-parse --short=10 HEAD 2>/dev/null)" "${FOCUS_ARGS_TEXT:-}" >>"$LEDGER" 2>/dev/null || true
}

# The failed test names (short, without /datum/unit_test/) of a result json, one per line.
failed_names_of() {
	node -e '
		const r = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
		for (const t of r.failed || []) console.log(t.replace(/^\/datum\/unit_test\//, ""));' "$1"
}

if [ -z "${FOCUS_GUARD_DONE:-}" ]; then
	force=0
	rerun=0
	rerun_json=""
	exempt=0
	clean=()
	for arg in ${passthrough[@]+"${passthrough[@]}"}; do
		case "$arg" in
			--force) force=1 ;;
			--rerun-failed) rerun=1 ;;
			--rerun-failed=*) rerun=1; rerun_json="${arg#--rerun-failed=}" ;;
			--bless|--list|--repeat=*|-h|--help) exempt=1; clean+=("$arg") ;;
			*) clean+=("$arg") ;;
		esac
	done
	passthrough=(${clean[@]+"${clean[@]}"})
	if [ "$rerun" -eq 1 ]; then
		# Only what failed in the last recorded run (or in the named record), plus this call's own flags.
		if [ -z "$rerun_json" ] && [ -f "$LEDGER" ]; then rerun_json="$(awk -F'\t' '$4 > 0 && $5 != "" { j = $5 } END { print j }' "$LEDGER")"; fi
		if [ -z "$rerun_json" ] || [ ! -f "$rerun_json" ]; then
			echo "focused_test: --rerun-failed: no failed focused run on record in this worktree ($LEDGER); name the tests, or pass the record: --rerun-failed=data/test-runs/X.json" >&2
			exit 2
		fi
		mapfile -t failed_list < <(failed_names_of "$rerun_json")
		if [ ${#failed_list[@]} -eq 0 ]; then
			echo "focused_test: --rerun-failed: $rerun_json lists no failed test" >&2
			exit 2
		fi
		echo "== rerunning the ${#failed_list[@]} test(s) that failed in $rerun_json: ${failed_list[*]:0:8}$([ ${#failed_list[@]} -gt 8 ] && echo ' ...')"
		keep=()
		for arg in ${passthrough[@]+"${passthrough[@]}"}; do
			case "$arg" in -*) keep+=("$arg") ;; esac
		done
		passthrough=(${keep[@]+"${keep[@]}"} "${failed_list[@]}")
	fi
	FOCUS_ARGS_TEXT="$(printf '%s ' ${passthrough[@]+"${passthrough[@]}"} | cut -c1-300)"
	FOCUS_KEY="$({ tree_digest; printf '%s\n' ${passthrough[@]+"${passthrough[@]}"} | sort; } | sha1sum | cut -c1-16)"
	export FOCUS_KEY FOCUS_ARGS_TEXT
	if [ "$force" -eq 0 ] && [ "$rerun" -eq 0 ] && [ "$exempt" -eq 0 ] && [ -f "$LEDGER" ]; then
		window=$(( ${FOCUS_RERUN_WINDOW_MIN:-120} * 60 ))
		prior="$(awk -F'\t' -v k="$FOCUS_KEY" -v now="$(date +%s)" -v win="$window" '$2 == k && now - $1 <= win { line = $0 } END { print line }' "$LEDGER")"
		if [ -n "$prior" ]; then
			IFS=$'\t' read -r p_epoch _ p_rc p_failed p_json p_head _ <<<"$prior"
			p_age=$(( ($(date +%s) - p_epoch) / 60 ))
			if [ "$p_rc" -eq 0 ]; then
				echo "FOCUSED RESULT: (not rerun) this exact list already passed on this exact tree $p_age min ago (json: ${p_json:-none}); --force runs it again"
				if [ "$detach" -eq 1 ]; then
					FOCUSED_RUN_ID="$(date +%Y%m%dT%H%M%S)-$$"
					mkdir -p "$RUN_DIR"
					{ echo state=passed; echo "run_id=$FOCUSED_RUN_ID"; echo "finished=$(date -u +%Y-%m-%dT%H:%M:%SZ)"; echo "result=not rerun: passed $p_age min ago"; echo "json=${p_json:-}"; echo "exit_code=0"; } >"$RUN_DIR/$FOCUSED_RUN_ID.status"
					echo "FOCUSED RUN STARTED: $FOCUSED_RUN_ID (already passed; nothing to wait for)"
				fi
				exit 0
			fi
			{
				if [ "${p_failed:-0}" -gt 0 ]; then
					echo "focused_test: REFUSED: this exact list already ran on this exact tree $p_age min ago (HEAD $p_head) and FAILED ($p_failed failed; result ${p_json:-none})."
					echo "  Read the log and the code first: the same tests on the same code fail the same way, unless the failure is order- or seed-dependent (the log says so:"
					echo "  'rng seed ... reruns this test alone', STATE LEAK lines). The failures are in $p_json (\"tests\"), the world log is data/logs/runN/tests.log, and"
					echo "  the last runs' output is under data/focused-runs/."
					echo "  - run only what failed (a flake check):   bash tools/focused_test.sh --rerun-failed"
				else
					echo "focused_test: REFUSED: this exact list already ran on this exact tree $p_age min ago (HEAD $p_head) and ended unclean (exit $p_rc) with no failed test (result ${p_json:-none})."
					echo "  Read the log and the code first: a world that died, was killed by the watchdog, tripped the boot gate or logged a runtime ends this way; the reason is in"
					echo "  data/logs/runN/tests.log and runtime-errors.log and in the last output under data/focused-runs/. If it was a machine hiccup (a daemon that did not exit, a"
					echo "  loaded machine), say so and run it again with --force."
				fi
				echo "  - run this list again regardless:          bash tools/focused_test.sh --force <the same arguments>"
				echo "  - after any edit to the tree the guard lets the run through by itself."
			} >&2
			exit 4
		fi
	fi
	export FOCUS_GUARD_DONE=1
fi

# --detach: rerun this script in the background with the same arguments, return at once with a run id. The child writes
# data/focused-runs/<id>.status (state=running, then passed/failed) and .log. A caller polls --status instead of holding
# a monitor open or handing back mid-run.
if [ "$detach" -eq 1 ] && [ -z "${FOCUSED_RUN_ID:-}" ]; then
	mkdir -p "$RUN_DIR"
	FOCUSED_RUN_ID="$(date +%Y%m%dT%H%M%S)-$$"
	export FOCUSED_RUN_ID
	: >"$RUN_DIR/$FOCUSED_RUN_ID.log"
	detach_process "$RUN_DIR/$FOCUSED_RUN_ID.log" bash "$0" ${passthrough[@]+"${passthrough[@]}"}
	child=$DETACH_PID
	# Written here so --status works at once; the child rewrites it as it goes.
	{ echo state=running; echo run_id=$FOCUSED_RUN_ID; echo "started=$(date -u +%Y-%m-%dT%H:%M:%SZ)"; echo "started_epoch=$(date +%s)"; echo "log=$RUN_DIR/$FOCUSED_RUN_ID.log"; } >"$RUN_DIR/$FOCUSED_RUN_ID.status"
	echo "FOCUSED RUN STARTED: $FOCUSED_RUN_ID (pid $child)"
	echo "poll with: bash tools/focused_test.sh --status $FOCUSED_RUN_ID   (exit 0 passed, 1 failed, 3 running)"
	echo "log: $RUN_DIR/$FOCUSED_RUN_ID.log"
	exit 0
fi
set -- ${passthrough[@]+"${passthrough[@]}"}

# A detached child records its state; a foreground run (no FOCUSED_RUN_ID) writes nothing.
status_write() { # state [key=value ...]
	[ -n "${FOCUSED_RUN_ID:-}" ] || return 0
	mkdir -p "$RUN_DIR"
	local state="$1"
	shift
	{
		echo "state=$state"
		echo "run_id=$FOCUSED_RUN_ID"
		echo "started=$FOCUS_STARTED"
		echo "started_epoch=$FOCUS_STARTED_EPOCH"
		[ "$state" = "running" ] || echo "finished=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
		echo "log=$RUN_DIR/$FOCUSED_RUN_ID.log"
		printf '%s\n' "$@"
	} >"$RUN_DIR/$FOCUSED_RUN_ID.status.tmp"
	mv -f "$RUN_DIR/$FOCUSED_RUN_ID.status.tmp" "$RUN_DIR/$FOCUSED_RUN_ID.status"
}
FOCUS_STARTED="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
FOCUS_STARTED_EPOCH="$(date +%s)"

# The one EXIT trap. It releases what the run holds (the temp focus lists) and, for a detached child, makes the
# status file say how the run ended when nothing else did: a script that exits before it reaches print_result (a bad test name, a
# usage error, a signal) must not leave `state=running` behind for --status to report forever.
focus_on_exit() {
	local rc=$?
	trap - EXIT
	if [ "$(type -t slots_group_release)" = "function" ]; then slots_group_release; fi
	if [ "$(type -t cleanup_files)" = "function" ]; then cleanup_files; fi
	if [ -n "${FOCUSED_RUN_ID:-}" ] && [ "$(sed -n 's/^state=//p' "$RUN_DIR/$FOCUSED_RUN_ID.status" 2>/dev/null)" = "running" ]; then
		local why
		why="$(grep -v '^[[:space:]]*$' "$RUN_DIR/$FOCUSED_RUN_ID.log" 2>/dev/null | tail -n 1 | cut -c1-300)"
		status_write failed "result=exited before a result (exit $rc)" "exit_code=$rc" "reason=${why:-no output}"
	fi
	exit "$rc"
}
trap focus_on_exit EXIT
find data/focused-runs -maxdepth 1 \( -name 'cap.*.marker' -o -name 'guard.*.log' \) -mtime +2 -delete 2>/dev/null || true
trap 'exit 130' INT TERM

usage() {
	echo "usage: $0 [--full-map] [--boot] [--list] [--repeat=N] [--allow-exhaustive] [--split-slow|--no-split-slow] [--sweep-shards=N] [--bless] [--force] [--rerun-failed] [--profile-tests|--tier=|--define=...] <test name | /datum/unit_test/path | 'glob*'> [...]" >&2
	exit 2
}

# The .dm files the unit-test build compiles: fluffstation.dme's includes plus code/tests/unit_tests/_unit_tests.dm's (relative to that
# folder), as repo paths, one per line. A test type in a file nothing includes is not in the .dmb: focusing it names a test the world
# doesn't have, which fails the run (and the boot gate) for no reason.
included_files() {
	{
		awk -F'"' '/^#include "code.*\.dm"/ { print $2 }' fluffstation.dme
		awk -F'"' '/^#include ".*\.dm"/ { print "code/tests/unit_tests/" $2 }' code/tests/unit_tests/_unit_tests.dm
	} | tr -d '\015' | tr '\134' '/' |
		awk '{ n = split($0, a, "/"); k = 0; for (i = 1; i <= n; i++) { if (a[i] == "..") k--; else if (a[i] != ".") b[++k] = a[i] } o = b[1]; for (i = 2; i <= k; i++) o = o "/" b[i]; print o }'
}

# Every /datum/unit_test type defined in a compiled file, without the prefix (one per line).
test_types() {
	# git grep reads the worktree in-process (about 0.5 s); a recursive grep over
	# code/ takes minutes on Windows. --untracked picks up new files. One awk
	# pass keeps the compiled files' types, strips the prefix and dedupes.
	{
		included_files | sed 's/^/INCLUDED /'
		git grep -H -o -E --untracked '^/datum/unit_test/[A-Za-z0-9_/]+(/(Run|run_[A-Za-z0-9_]+)\([^)]*\))?[[:space:]]*$' -- 'code/*.dm' 2>/dev/null \
			|| grep -rHoE '^/datum/unit_test/[A-Za-z0-9_/]+(/(Run|run_[A-Za-z0-9_]+)\([^)]*\))?[[:space:]]*$' code --include='*.dm'
	} | awk '
		/^INCLUDED / { inc[substr($0, 10)] = 1; next }
		{
			i = index($0, ":"); file = substr($0, 1, i - 1); name = substr($0, i + 1)
			if (!(file in inc)) next
			if (name ~ /\/proc\/[A-Za-z0-9_]+\(/) next # a helper proc on a parent (eg2/proc/run_gate()), not a test type
			sub(/^\/datum\/unit_test\//, "", name); sub(/[[:space:]]+$/, "", name); sub(/\/(Run|run_[A-Za-z0-9_]+)\([^)]*\)$/, "", name) # a type may be declared only by its Run() or, under /datum/unit_test/engine, its run_engine(list/made)
			if (!seen[name]++) print name
		}'
}

# Every abstract /datum/unit_test type (`abstract_type = <itself>`) in a compiled file, without the prefix (one per line). The runner runs no
# abstract type: naming one runs nothing.
abstract_test_types() {
	{
		included_files | sed 's/^/INCLUDED /'
		git grep -H -o -E --untracked 'abstract_type[[:space:]]*=[[:space:]]*/datum/unit_test/[A-Za-z0-9_/]+' -- 'code/*.dm' 2>/dev/null
	} | awk '
		/^INCLUDED / { inc[substr($0, 10)] = 1; next }
		{
			i = index($0, ":"); file = substr($0, 1, i - 1); name = substr($0, i + 1)
			if (!(file in inc)) next
			sub(/^abstract_type[[:space:]]*=[[:space:]]*\/datum\/unit_test\//, "", name)
			if (!seen[name]++) print name
		}'
}

# resolve_test_name <arg>: adds the tests `arg` (a name, a /datum/unit_test path or a glob) selects to `tests`, or reports why it selects none
# and sets bad_names=1. Reads (and fills) all_types and abstract_types.
resolve_test_name() {
	local arg="$1" name type matched=0 children
	name="${arg#/datum/unit_test/}"
	if [[ "$name" == /* ]]; then
		echo "not a unit test path: $arg" >&2
		exit 2
	fi
	[ -n "$all_types" ] || all_types="$(test_types)"
	[ -n "$abstract_types" ] || abstract_types="$(abstract_test_types)"
	if [[ "$name" == *[*?[]* ]]; then
		local only_abstract=0
		while IFS= read -r type; do
			# shellcheck disable=SC2053  # $name is deliberately a glob
			if [[ -n "$type" && "$type" == $name ]]; then
				if grep -qxF -- "$type" <<<"$abstract_types"; then
					only_abstract=1
					continue
				fi
				tests+=("$type")
				matched=1
			fi
		done <<<"$all_types"
		if [ "$matched" -eq 0 ]; then
			if [ "$only_abstract" -eq 1 ]; then
				echo "'$arg' matches only abstract parents, which run no test; name their children (a glob such as '${name%/}/*')" >&2
			else
				report_unknown "$arg" "no /datum/unit_test type matches '$arg'"
			fi
			bad_names=1
		fi
		return 0
	fi
	# A name the build does not compile would reach the world as an unknown type and fail the run at boot: refuse it here.
	if ! grep -qxF -- "$name" <<<"$all_types"; then
		report_unknown "$arg" "no compiled /datum/unit_test type named '$name' (is its file included in _unit_tests.dm?)"
		bad_names=1
		return 0
	fi
	# An abstract parent runs nothing itself; its children are what to name.
	if grep -qxF -- "$name" <<<"$abstract_types"; then
		children="$(awk -v p="$name/" 'index($0, p) == 1' <<<"$all_types" | grep -vxF -f <(printf '%s\n' "$abstract_types") || true)"
		echo "'$arg' is an abstract parent (abstract_type): it runs no test, and naming it runs none of its children. Its $(grep -c . <<<"$children" || true) children:" >&2
		sed 's/^/    /' <<<"$children" >&2
		echo "  name them, or the glob '$name/*'" >&2
		bad_names=1
		return 0
	fi
	tests+=("$name")
}

# unrun_tests <record json> <name>...: the asked names (bare or /datum/unit_test/ paths) that are not in the record's tests as passed,
# failed or skipped, one per line.
unrun_tests() {
	local json="$1"
	shift
	# The names go on stdin: Git Bash would rewrite a /datum/unit_test/... argument into a Windows path.
	printf '%s\n' "$@" | node -e '
		const fs = require("fs");
		const r = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
		const seen = new Set(Object.keys(r.tests || {}));
		for (const n of fs.readFileSync(0, "utf8").split("\n").filter(Boolean)) {
			const full = n.startsWith("/datum/unit_test/") ? n : "/datum/unit_test/" + n;
			if (!seen.has(full)) console.log(n);
		}' "$json"
}

# close_matches <name-or-glob>: up to 8 declared test types that look like what was typed (a missing dir prefix such as eg2/, a typo
# in one word, a glob whose literal parts match something else), one per line, best first.
close_matches() {
	local want="${1,,}" lit
	lit="${want//[*?[\]]/ }"
	awk -v want="$want" -v lit="$lit" '
		BEGIN { n = split(lit, frag, " ") }
		NF {
			t = tolower($0); base = t; sub(/.*\//, "", base); score = 0
			if (index(t, want) || (length(t) >= 5 && index(want, t))) score += 100
			if (base == want) score += 90
			for (i = 1; i <= n; i++) if (length(frag[i]) >= 3 && index(t, frag[i])) score += 20 + length(frag[i])
			for (k = 1; k <= length(want) && k <= length(t) && substr(want, k, 1) == substr(t, k, 1); k++) ;
			if (k > 6) score += k
			wb = want; sub(/.*\//, "", wb)
			for (k = 1; k <= length(wb) && k <= length(base) && substr(wb, k, 1) == substr(base, k, 1); k++) ;
			if (k > 6) score += k
			if (score > 0) print score " " $0
		}' <<<"$all_types" | sort -k1,1nr -k2 | head -n 8 | cut -d' ' -f2
}
report_unknown() { # arg what
	local m
	echo "$2" >&2
	m="$(close_matches "${1#/datum/unit_test/}")"
	if [ -n "$m" ]; then
		echo "  close matches:" >&2
		sed 's/^/    /' <<<"$m" >&2
	else
		echo "  (no declared test type looks like it; use --list with a *word* glob to search the declared types)" >&2
	fi
}

bad_names=0
abstract_types=""
unran=0
allow_exhaustive=0
args=()
tests=()
repeat=1
bless=0
list_only=0
all_types=""
split_mode=auto
sweep_shards="${SWEEP_SHARDS:-4}"
for arg in "$@"; do
	case "$arg" in
		--full-map) args+=("-DCITESTING_FULL_MAP") ;;
		--repeat=*)
			repeat="${arg#--repeat=}"
			[[ "$repeat" =~ ^[1-9][0-9]*$ ]] || { echo "--repeat needs a positive integer, got '$repeat'" >&2; exit 2; }
			;;
		--list) list_only=1 ;;
		--allow-exhaustive) allow_exhaustive=1 ;;
		--split-slow) split_mode=on ;;
		--sweep-shards=*)
			sweep_shards="${arg#--sweep-shards=}"
			[[ "$sweep_shards" =~ ^[1-9][0-9]*$ ]] || { echo "--sweep-shards needs a positive integer, got '$sweep_shards'" >&2; exit 2; }
			;;
		--look-shards=*|--full|--look-order=*|--look-dump=*) echo "focused_test: $arg is deprecated and ignored: the look pins are deleted" >&2 ;;
		--no-split-slow) split_mode=off ;;
		--boot) tests+=("boot_gate") ;;
		--bless) export SNAPSHOT_BLESS=1; bless=1 ;;
		-h|--help) usage ;;
		# The dm-test flags a focused run forwards; any other --flag is a typo (--fullmap, --allow-exhaustve) and would run the wrong thing.
		--profile-tests|--ci|--exhaustive|--tier=*|--dm-version=*|--warning=*|--no-warning=*|--define=*|--label=*|--port=*) args+=("$arg") ;;
		--*) echo "unknown flag: $arg (see usage; dm-test flags forwarded: --profile-tests --tier= --dm-version= --warning= --no-warning= --define= --label= --port= --ci --exhaustive)" >&2; usage ;;
		-*) echo "unknown argument: $arg" >&2; usage ;;
		*) resolve_test_name "$arg" ;;
	esac
done
# Every unknown name is reported before anything compiles (a typo or a missing dir prefix used to cost a whole run).
[ "$bad_names" -eq 0 ] || { echo "focused_test: unknown test name(s) above; nothing was compiled" >&2; exit 2; }
[ ${#tests[@]} -gt 0 ] || usage
if [ "$list_only" -eq 1 ]; then
	printf '%s
' "${tests[@]}"
	exit 0
fi

# ---- exhaustive tests are refused ---------------------------------------------------------------------------------------------
# tier_refusals: for every selected test whose effective tier is exhaustive (or that has an exhaustive subtype), one line naming it and
# its /representative when one exists. Reads the tiers from the compiled files (tools/test_tiers.sh).
tier_refusals() {
	local table t line anc rep
	table="$(included_files | tr '\n' '\0' | xargs -0 cat 2>/dev/null | bash tools/test_tiers.sh)"
	for t in "${tests[@]}"; do
		line="$(awk -F'	' -v t="$t" '$2 == "EXHAUSTIVE" && ($1 == t || index($1, t "/") == 1) { print $1; exit }' <<<"$table")"
		[ -n "$line" ] || continue
		rep=""
		anc="$t"
		while [ -n "$anc" ]; do
			if grep -qxF -- "$anc/representative" <<<"$all_types"; then rep="$anc/representative"; break; fi
			case "$anc" in */*) anc="${anc%/*}" ;; *) anc="" ;; esac
		done
		if [ -n "$rep" ]; then
			echo "  $t is an exhaustive-tier sweep ($([ "$line" = "$t" ] && echo "TEST_TIER_EXHAUSTIVE" || echo "its subtype $line is TEST_TIER_EXHAUSTIVE")); its normal-tier version is: bash tools/focused_test.sh $rep"
		else
			echo "  $t is an exhaustive-tier sweep ($([ "$line" = "$t" ] && echo "TEST_TIER_EXHAUSTIVE" || echo "its subtype $line is TEST_TIER_EXHAUSTIVE")) and has no /representative"
		fi
	done
}
if [ "$allow_exhaustive" -eq 0 ]; then
	[ -n "$all_types" ] || all_types="$(test_types)"
	refused="$(tier_refusals)"
	if [ -n "$refused" ]; then
		{
			echo "focused_test: REFUSED: exhaustive-tier tests are whole-type sweeps that run for hours; a lane never starts one."
			echo "$refused"
			echo "  Nothing was compiled or started. A person who really wants the sweep passes --allow-exhaustive (and FOCUSED_MAX_MIN above 10 for a longer cap, up to the 30-minute shell limit)."
		} >&2
		exit 3
	fi
fi

# ---- the wall-clock cap -------------------------------------------------------------------------------------------------------
# focused_cap_minutes <allow_exhaustive>: prints the cap in minutes (FOCUSED_MAX_MIN, default 10; clamped to 10 without --allow-exhaustive).
focused_cap_minutes() {
	local cap="${FOCUSED_MAX_MIN:-10}"
	case "$cap" in '' | *[!0-9]* | 0) echo "focused_test: FOCUSED_MAX_MIN='$cap' is not a positive integer; using 10" >&2; cap=10 ;; esac
	if [ "$cap" -gt 10 ] && [ "${1:-0}" -eq 0 ]; then
		echo "focused_test: FOCUSED_MAX_MIN=$cap is above 10 and --allow-exhaustive was not passed; using 10" >&2
		cap=10
	fi
	echo "$cap"
}
# Tools are prep, not test time: a compiler missing from the shared cache (a push changed tools/dmb and nothing published it yet) is
# built here, before the wall-clock guard starts, so a 10+ minute cargo build can never eat the run's cap. A cache hit costs about 2 s.
case "${DM_COMPILER:-}" in dreammaker | byond) ;; *)
	if [ "${FOCUSED_NO_TOOL_PREBUILD:-0}" != "1" ] && [ -f tools/build/build.sh ]; then
		echo "focused_test: preparing the compiler (shared cache; not counted against the cap)"
		bash tools/build/build.sh dmbc || echo "focused_test: compiler prebuild failed; the run builds it itself" >&2
	fi ;;
esac
CAP_MIN="$(focused_cap_minutes "$allow_exhaustive")"
CAP_MARKER="data/focused-runs/cap.$$.marker"
GUARD_LOG="data/focused-runs/guard.$$.log"
mkdir -p data/focused-runs
rm -f "$CAP_MARKER"
# The guard outlives this shell by a poll or two on purpose: if this shell dies or is killed it kills the run's worlds and reaps their slots.
start_run_guard() {
	local root caller=()
	root="$$"
	[ -r "/proc/$$/winpid" ] && root="$(cat "/proc/$$/winpid")"
	# the shell that started this run: when it is gone the guard stops the run (an abandoned run would start compiles and worlds with no
	# console, and Git's bash opens a visible window: tools/lib/lockfile.sh "the caller watch"). PPID 1 is a native parent (a --detach
	# run, started by tools/lib/detach_process.sh): no caller.
	if [ "${PPID:-1}" -gt 1 ] 2>/dev/null; then
		local cw="$PPID"
		[ -r "/proc/$PPID/winpid" ] && cw="$(cat "/proc/$PPID/winpid")"
		caller=(--caller "$cw")
	fi
	command -v node >/dev/null 2>&1 || { echo "focused_test: node not found; the wall-clock cap and orphan guard are off" >&2; return 0; }
	local cap_sec=$(( CAP_MIN * 60 ))
	# FOCUSED_MAX_SEC is for tools/ci/test_focused_caps.sh: it can only lower the cap, never raise it.
	case "${FOCUSED_MAX_SEC:-}" in '' | *[!0-9]* | 0) ;; *) [ "$FOCUSED_MAX_SEC" -lt "$cap_sec" ] && cap_sec="$FOCUSED_MAX_SEC" ;; esac
	WORLD_REGISTRY="$PWD/data/focused-runs/worlds.$$"
	command -v cygpath >/dev/null 2>&1 && WORLD_REGISTRY="$(cygpath -m "$WORLD_REGISTRY")"
	mkdir -p "$WORLD_REGISTRY"
	export FOCUSED_WORLD_REGISTRY="$WORLD_REGISTRY"
	# compile + boot get their own cap (FOCUSED_BOOT_CAP_MIN, default 15); an explicit FOCUSED_MAX_SEC (the self-tests) caps both
	local boot_cap_s=$(( ${FOCUSED_BOOT_CAP_MIN:-15} * 60 ))
	case "${FOCUSED_MAX_SEC:-}" in '' | *[!0-9]* | 0) ;; *) boot_cap_s="$cap_sec" ;; esac
	: >"$GUARD_LOG"
	detach_process "$GUARD_LOG" node tools/run_guard.js --root "$root" --cap-s "$cap_sec" --queue-max-s "${FOCUSED_QUEUE_MAX_SEC:-5400}" --registry "$WORLD_REGISTRY" --marker "$CAP_MARKER" --poll-ms "${FOCUSED_GUARD_POLL_MS:-3000}" --boot-dir "${FOCUSED_BOOT_DIR:-data/logs}" --boot-cap-s "$boot_cap_s" --on-kill "bash tools/machine_slots.sh reap" ${caller[@]+"${caller[@]}"}
	echo "focused_test: hard cap $CAP_MIN min for the tests, counted from the boot gate (FOCUSED_MAX_MIN); compile + boot may take $(( boot_cap_s / 60 )) min (FOCUSED_BOOT_CAP_MIN); worlds die with this shell (guard log $GUARD_LOG)"
}
start_run_guard


# Slow tests that go to a second world under --split-slow (and by default when the selection also holds other tests).
# Exact short names, space separated; SLOW_TESTS replaces the list.
slow_tests=" ${SLOW_TESTS:-} "

# focus_arg <label> <tests...>: the --focus= value for a group; a long list goes through a file (--focus=@file): a
# Windows command line stops at 8191 characters. Sets FOCUS_ARG.
focus_files=()
focus_arg() {
	local label="$1" f joined
	shift
	joined="$(IFS=,; echo "$*")"
	FOCUS_ARG="$joined"
	if [ ${#joined} -gt 1500 ]; then
		mkdir -p data/focus-lists
		f="data/focus-lists/focus.$$.$label.txt"
		printf '%s\n' "$@" >"$f"
		focus_files+=("$f")
		FOCUS_ARG="@$f"
	fi
}
cleanup_files() {
	if [ ${#focus_files[@]} -gt 0 ]; then rm -f "${focus_files[@]}"; fi
}

# Short names (no leading slash): Git Bash would rewrite "/datum/..." into a
# Windows path on its way to cmd.exe. dm-test adds the /datum/unit_test/ prefix back.
focus="$(IFS=,; echo "${tests[*]}")"
if [ ${#tests[@]} -gt 20 ]; then
	echo "Focused on (${#tests[@]}): ${tests[*]:0:20} ..."
else
	echo "Focused on (${#tests[@]}): $focus"
fi
focus_arg all "${tests[@]}"
focus="$FOCUS_ARG"

# ---- worlds ----
# The selection becomes up to four kinds of world, all from one compiled .dmb (each a dm-test of its own: run slot, port, log dir,
# spritesheet dir, results file):
#   main   the tests that are not slow
#   slow   slow tests (SLOW_TESTS names them), together in one world
#   sweep  whole-type sweep pins, sharded (below)
# Whole-type sweep pins too long for one world (fresh_look_default: two fresh instances of every creatable obj and mob type; a sweep test past
# the 15 minute focused timeout): they run as SWEEP_SHARDS (default 4; --sweep-shards=N) worlds, each rolling its slice of the declarations
# (FOCUS_SHARD=i/N; the test slices through sweep_types()) and comparing the rows it made. Not used with --bless or --repeat (a record is
# whole), nor with --no-split-slow or FOCUS_SPLIT=0 (one world, as before).
# sweep_notice <pins> <requested shards> <actual shards> <world cap> <timeout minutes>: the one line that says what a sweep run costs. A sweep pin
# is a long test (a sweep can take tens of minutes in one world), not a hang: a cap below the requested shard count makes each slice longer, and
# a loaded machine longer still; the world prints nothing while a slice runs, and only the watchdog ends it.
sweep_notice() {
	local note="== sweep: $1 runs as $3 shard world(s), one slice each, silent until it ends (watchdog $5 min)"
	if [ "$3" -lt "$2" ]; then note+="; $2 were asked for but the machine has $4 test-world slot(s), so each slice is $2/$3 times longer"; fi
	echo "$note"
}
sweep_pins=" fresh_look_default stat_index_oracle change_reader_plan_oracle "
sweep_on=0
if [ "$bless" -eq 0 ] && [ "$repeat" -eq 1 ] && [ "$split_mode" != "off" ] && [ "${FOCUS_SPLIT:-}" != "0" ] && [ "$sweep_shards" -gt 1 ]; then sweep_on=1; fi
main_group=()
slow_group=()
sweep_group=()
for t in "${tests[@]}"; do
	if [ "$sweep_on" -eq 1 ] && [[ "$sweep_pins" == *" $t "* ]]; then sweep_group+=("$t")
	elif [[ "$slow_tests" == *" $t "* ]]; then slow_group+=("$t")
	else main_group+=("$t"); fi
done
do_split=0
case "$split_mode" in
	on) do_split=1 ;;
	auto) if [ ${#main_group[@]} -gt 0 ] && [ ${#slow_group[@]} -gt 0 ]; then do_split=1; fi ;;
esac
if [ ${#sweep_group[@]} -gt 0 ]; then do_split=1; fi
# A long main list runs as several worlds from the one .dmb: each world costs a boot (about 30 s), and one world ran the 251-test
# batch gate in 640 s (2026-10-18). MAIN_WORLD_TESTS selectors per world (default 60), at most MAIN_WORLDS worlds (default 4).
main_worlds=1
main_per="${MAIN_WORLD_TESTS:-60}"
main_max="${MAIN_WORLDS:-4}"
# No run asks for more worlds than the machine's test_world slots (tools/machine_slots.sh, 2 by default): sweep shards
# and main worlds beyond it would only queue, each one a booted DreamDaemon held in memory while it waits.
world_cap="$(bash -c '. tools/machine_slots.sh; slots_capacity test_world' 2>/dev/null || true)"
sweep_requested="$sweep_shards"
if [[ "$world_cap" =~ ^[1-9][0-9]*$ ]]; then
	[ "$sweep_shards" -gt "$world_cap" ] && sweep_shards="$world_cap"
	[ "$main_max" -gt "$world_cap" ] && main_max="$world_cap"
fi
if [ "$split_mode" != "off" ] && [ "${FOCUS_SPLIT:-}" != "0" ] && [[ "$main_per" =~ ^[1-9][0-9]*$ ]] && [[ "$main_max" =~ ^[1-9][0-9]*$ ]] 	&& [ ${#main_group[@]} -gt "$main_per" ]; then
	main_worlds=$(( (${#main_group[@]} + main_per - 1) / main_per ))
	[ "$main_worlds" -gt "$main_max" ] && main_worlds="$main_max"
	[ "$main_worlds" -gt 1 ] && do_split=1
fi
if [ "${FOCUS_SPLIT:-}" = "0" ] && [ "$split_mode" = "auto" ]; then do_split=0; main_worlds=1; fi
if [ "$bless" -eq 1 ] || [ "$repeat" -gt 1 ]; then
	if [ "$split_mode" = "on" ]; then echo "--split-slow ignored: it is not used with --bless or --repeat" >&2; fi
	do_split=0
fi
if [ ${#sweep_group[@]} -gt 0 ]; then do_split=1; fi
status_write running "tests=${#tests[@]}" "split=$do_split"

# The one-line verdict every run ends with, parsed from dm-test's "Unit-test summary: N passed, M failed, K skipped ...
# (saved data/test-runs/X.json)" line(s). $1 = the combined log; $2 = exit code; $3 = json (split runs pass their merged one).
print_result() {
	if [ -f "${WORLD_REGISTRY:-/nonexistent}/.running" ]; then
		local ran_at
		ran_at="$(tr -cd '0-9' <"$WORLD_REGISTRY/.running")"
		[ -n "$ran_at" ] && echo "FOCUSED RUN TIME: queued $(( (ran_at - FOCUS_STARTED_EPOCH) / 60 )) min ($(( (ran_at - FOCUS_STARTED_EPOCH) )) s) for its compile/test slots (the 'Held by' lines above name the holders), then ran $(( ($(date +%s) - ran_at) / 60 )) min of the $CAP_MIN min cap"
	fi
	if [ -f "$CAP_MARKER" ]; then
		local kind paused ran=0
		kind="$(head -n 1 "$CAP_MARKER")"; paused="$(sed -n 's/^paused_s=//p' "$CAP_MARKER")"
		[ -f "${WORLD_REGISTRY:-/nonexistent}/.running" ] && ran=$(( ($(date +%s) - $(tr -cd '0-9' <"$WORLD_REGISTRY/.running")) / 60 ))
		echo "FOCUSED RUN CAPPED: the $CAP_MIN minute wall-clock cap was hit ($kind; queueing is not counted: ${paused:-0}s queued after the run started); the run's worlds were killed (guard log $GUARD_LOG). Name fewer or shorter tests."
		echo "FOCUSED RESULT: CAPPED ($kind) after ${ran} min of the $CAP_MIN min cap, ${paused:-0}s queued and not counted; the tests did not finish, so there is no pass/fail (not a test failure)"
		status_write failed "result=capped ($kind)" "passed=0" "failed=0" "exit_code=${2:-1}" "capped=1"
		return 0
	fi
	local log="$1" rc="$2" json="${3:-}" line passed failed skipped note="" tail_note="" st=passed
	line="$(grep -h 'Unit-test summary: [0-9]* passed' "$log" 2>/dev/null | tail -n 1 || true)"
	if [ -z "$json" ]; then
		json="$(sed -n 's/.*(saved \(data\/test-runs\/[^)]*\.json\)).*/\1/p' "$log" 2>/dev/null | tail -n 1)"
	fi
	# The counts come from the record (tools/lib/test_run_counts.js); a record that does not parse (one was found holding raw control bytes,
	# which JSON.stringify never writes) is named with the reason and the counts come from the log's summary line instead.
	local counts="" why=""
	if [ -n "$json" ] && [ -f "$json" ]; then
		counts="$(node tools/lib/test_run_counts.js "$json" 2>&1)" || { why="${counts:-node failed}"; counts=""; }
		[ -z "$why" ] || echo "focused_test: WARNING: ${why#test_run_counts: }; counts are taken from the log's summary line"
	fi
	if [ -n "$counts" ]; then
		read -r passed failed skipped <<<"$counts"
	elif [ -n "$line" ]; then
		passed="$(sed -n 's/.*summary: \([0-9]*\) passed.*/\1/p' <<<"$line")"
		failed="$(sed -n 's/.*passed, \([0-9]*\) failed.*/\1/p' <<<"$line")"
		skipped="$(sed -n 's/.*failed, \([0-9]*\) skipped.*/\1/p' <<<"$line")"
	else
		echo "FOCUSED RESULT: no results (exit code $rc; the world died or the build failed)"
		# Not recorded: a run with no result says nothing about the tests, so a rerun is not a repeat of it.
		status_write failed "result=no results" "exit_code=$rc"
		return 0
	fi
	if [ "${skipped:-0}" -gt 0 ]; then note=", $skipped skipped"; fi
	# Every asked test must have run (or been skipped): one missing from the record ran nowhere, and the run says so and fails.
	local missing=""
	if [ -n "$json" ] && [ -f "$json" ]; then
		missing="$(unrun_tests "$json" "${tests[@]}")"
	fi
	if [ -n "$missing" ]; then
		unran=1
		echo "FOCUSED UNRUN: $(grep -c . <<<"$missing") of the ${#tests[@]} asked tests are not in the record (not run, not skipped):"
		sed 's/^/    /' <<<"$missing"
		note="$note, $(grep -c . <<<"$missing") NOT RUN"
		if [ "$rc" -eq 0 ]; then rc=5; fi
	fi
	if [ "$rc" -ne 0 ] && [ "${failed:-0}" -eq 0 ] && [ -z "$missing" ]; then tail_note=" [exit $rc: the world was not clean: boot gate, watchdog or crash]"; fi
	echo "FOCUSED RESULT: $passed passed, $failed failed$note (json: ${json:-none})$tail_note"
	ledger_add "$rc" "${failed:-0}" "${json:-}"
	if [ "$rc" -ne 0 ]; then st=failed; fi
	status_write "$st" "result=$passed passed, $failed failed$note" "passed=$passed" "failed=$failed" "json=${json:-}" "exit_code=$rc"
	if [ "${failed:-0}" -gt 0 ] && [ -n "$json" ] && [ -f "$json" ] && [ -f tools/known_failures.sh ]; then
		bash tools/known_failures.sh --check "$json" || true
	fi
	return 0
}

mkdir -p data/focused-runs
combined_log="data/focused-runs/last.$$.log"

# The end-of-test staleness sweep is bounded in an ordinary focused run; TEST_STALENESS=full (by hand) keeps it full.
# Call inside the subshell that starts a world: it adds the world param there. tests.log names the mode at suite start and at every test end.
staleness_world_param() {
	if [ "${TEST_STALENESS:-bounded}" = "full" ]; then
		echo "focused_test: staleness sweep mode full (TEST_STALENESS=full)"
	else
		export WORLD_PARAMS="${WORLD_PARAMS:+$WORLD_PARAMS&}staleness=bounded"
		echo "focused_test: staleness sweep mode bounded (TEST_STALENESS=full for the full sweep)"
	fi
}

run_once() {
	# Git Bash can use the same worktree-pinned entry point and system Bun as
	# the POSIX runner; avoid the batch bootstrap's separate tool download.
	(
		staleness_world_param
		tools/build/build.sh dm-test "--focus=$focus" ${args[@]+"${args[@]}"}
	)
}

# Several worlds from one compiled .dmb. The first world compiles; once it has launched its world ("Test world runN"), the rest start,
# hit the compile-hash cache (same defines, same tree) and boot as run2, run3, ...: own run slot, port, log dir, spritesheet dir and
# results file. KEEP_DERIVED_DME=1 keeps the derived .dme the first world would delete at its end. Shared mutable files: none beyond
# what a sharded dm-test already shares (data/ is per worktree; tests write only under their run slot); snapshot rewrites (--bless)
# are why --bless never splits.
W_LABEL=()
W_FOCUS=()
W_SHARD=()
W_PARAMS=()
W_LOG=()
W_PID=()
W_RC=()
add_world() { # label shard params tests...
	local label="$1" shard="$2" params="$3"
	shift 3
	focus_arg "w${#W_LABEL[@]}" "$@"
	W_LABEL+=("$label")
	W_FOCUS+=("$FOCUS_ARG")
	W_SHARD+=("$shard")
	W_PARAMS+=("$params")
}
start_world() { # index
	local i="$1" log="data/focused-runs/split.$$.$1.log"
	W_LOG[$i]="$log"
	rm -f "$log.rc"
	# The world's own exit status is written to $log.rc by the subshell that ran it. A run's verdict must not depend on bash still holding
	# the child's status for `wait` (it returned 127, "no such child", for a world that had printed every test and exited 0); `wait` only
	# reaps, and a disagreement with the record is printed as evidence.
	(
		(
			if [ -n "${W_SHARD[$i]}" ]; then export FOCUS_SHARD="${W_SHARD[$i]}"; fi
			if [ -n "${W_PARAMS[$i]}" ]; then export WORLD_PARAMS="${W_PARAMS[$i]}"; fi
			staleness_world_param
			# compile once per run: world 0 writes an explicit capture of the pair it compiled (build.ts runIsolatedTestWorld), the later
			# worlds replay it (--focused-compiled-output) while the tree is unchanged (checked before each start, run_worlds)
			local replay=()
			if [ -n "${RUN_COMPILE_KEY:-}" ]; then
				if [ "$i" = 0 ]; then export FOCUSED_CAPTURE_OUT="$RUN_CAPTURE"
				elif [ -s "$RUN_CAPTURE" ] && [ -s "$RUN_CAPTURE.sha256" ]; then
					replay=("--focused-compiled-output=$RUN_CAPTURE" "--focused-compiled-output-sha256=$(tr -d '[:space:]' <"$RUN_CAPTURE.sha256")")
					echo "== world ${W_LABEL[$i]}: replays world 0's compile ($RUN_CAPTURE)"
				fi
			fi
			exec tools/build/build.sh dm-test "--focus=${W_FOCUS[$i]}" "--label=focused-${W_LABEL[$i]}" ${args[@]+"${args[@]}"} ${replay[@]+"${replay[@]}"}
		)
		echo $? >"$log.rc.tmp" && mv -f "$log.rc.tmp" "$log.rc"
	) >"$log" 2>&1 &
	W_PID[$i]=$!
}
# world_status <index>: the world's exit status. The record file wins; wait is the fallback (a world killed outright leaves no record).
world_status() {
	local i="$1" wrc rec=""
	wait "${W_PID[$i]}" 2>/dev/null
	wrc=$?
	[ -f "${W_LOG[$i]}.rc" ] && rec="$(tr -cd '0-9' <"${W_LOG[$i]}.rc")"
	case "$rec" in
		'' | *[!0-9]*)
			if [ "$wrc" -eq 127 ]; then
				echo "== worlds: world ${W_LABEL[$i]} (pid ${W_PID[$i]}) left no exit record and wait found no such child (127): counted as failed; log ${W_LOG[$i]}" >&2
				return 125
			fi
			return "$wrc" ;;
	esac
	if [ "$wrc" -ne "$rec" ]; then
		echo "== worlds: world ${W_LABEL[$i]} (pid ${W_PID[$i]}): wait returned $wrc but the world recorded exit $rec; using $rec (log ${W_LOG[$i]})" >&2
	fi
	return "$rec"
}
focused_compile_key() { # what the test .dmb depends on in this run: HEAD's tree, the uncommitted diff, untracked files, the run's arguments
	{ git rev-parse 'HEAD^{tree}'; git diff HEAD 2>/dev/null; untracked_state; printf '%s\n' "${args[@]-}" "${FOCUSED_TEST_DEFINES:-}"; } | git hash-object --stdin
}
run_worlds() {
	local began n i waited=0 running jsons=() rc=0 j shard W_DONE
	began="$(date +%s)"
	W_LABEL=(); W_FOCUS=(); W_SHARD=(); W_PARAMS=()
	if [ ${#main_group[@]} -gt 0 ] && [ "${main_worlds:-1}" -gt 1 ]; then
		# Round-robin, so the slow tests of one lane (listed together) spread over the worlds.
		local m k chunk
		for ((m = 0; m < main_worlds; m++)); do
			chunk=()
			for ((k = m; k < ${#main_group[@]}; k += main_worlds)); do chunk+=("${main_group[$k]}"); done
			add_world "main$m" "" "" "${chunk[@]}"
		done
	elif [ ${#main_group[@]} -gt 0 ]; then add_world main "" "" "${main_group[@]}"; fi
	if [ ${#slow_group[@]} -gt 0 ]; then add_world slow "" "" "${slow_group[@]}"; fi
	if [ ${#sweep_group[@]} -gt 0 ]; then
		for ((i = 0; i < sweep_shards; i++)); do add_world "sweep$i" "$i/$sweep_shards" "" "${sweep_group[@]}"; done
	fi
	for ((i = 0; i < ${#W_LABEL[@]}; i++)); do echo "== worlds: ${W_LABEL[$i]}${W_SHARD[$i]:+ (slice ${W_SHARD[$i]})}"; done
	export KEEP_DERIVED_DME=1
	if [ ${#slow_group[@]} -gt 0 ] || [ ${#sweep_group[@]} -gt 0 ]; then
		if [ -z "${FOCUS_TIMEOUT_MINUTES:-}" ]; then export FOCUS_TIMEOUT_MINUTES=45; fi
		if [ ${#sweep_group[@]} -gt 0 ]; then sweep_notice "${sweep_group[*]}" "$sweep_requested" "$sweep_shards" "${world_cap:-?}" "$FOCUS_TIMEOUT_MINUTES"; fi
	fi
	# The compile key of this run: the tree, its uncommitted changes and the run's arguments. Later worlds reuse world 0's compile
	# only while the key still holds when they start (checked again below). FOCUS_COMPILE_ONCE=0 compiles in every world.
	RUN_COMPILE_KEY=""; RUN_CAPTURE="$(pwd -W 2>/dev/null || pwd)/data/focused-runs/capture.$$.json"; rm -f "$RUN_CAPTURE" "$RUN_CAPTURE.sha256" "$RUN_CAPTURE.receipt.json"
	# a replay is a pinned single-world run of the same backend and defines: not with compiler-policy arguments (--dm-version, --warning, -D)
	if [ "${FOCUS_COMPILE_ONCE:-1}" = 1 ] && [ ${#W_LABEL[@]} -gt 1 ] && ! printf '%s\n' "${args[@]-}" | grep -qE '^--(dm-version|warning|no-warning|define)|^-D'; then RUN_COMPILE_KEY="$(focused_compile_key)"; fi
	[ -z "$RUN_COMPILE_KEY" ] || echo "== worlds: compile once (key ${RUN_COMPILE_KEY:0:12}): world 0 compiles, the other worlds replay its pair while the tree is unchanged"
	start_world 0
	# Wait for world 0 to finish compiling (it logs "Test world runN" when it launches), or to die.
	while ! grep -q 'Test world run' "${W_LOG[0]}" 2>/dev/null; do
		if [ -f "${W_LOG[0]}.rc" ] || ! kill -0 "${W_PID[0]}" 2>/dev/null; then break; fi
		sleep 2
	done
	if ! grep -q 'Test world run' "${W_LOG[0]}" 2>/dev/null; then
		world_status 0
		rc=$?
		echo "== worlds: world 0 ended before launching its world (exit $rc); the others were not started"
		cat "${W_LOG[0]}"
		cat "${W_LOG[0]}" >"$combined_log"
		unset KEEP_DERIVED_DME
		return "$rc"
	fi
	# The other worlds' test_world slots are taken together, in one queue entry (slots_group_acquire): a world never waits for a slot
	# while a sibling holds one, and two sharded runs cannot each hold part of the budget. The group is clamped to the machine's
	# capacity; the worlds beyond it start as earlier ones end, each handing its slot back the moment its world exits. World 0 took
	# its own slot (it queues alone, after its compile) and waits for nothing else.
	local rest=$(( ${#W_LABEL[@]} - 1 )) next=1 gsize=0 limited=0 started_n=0 reaped=0
	if [ "$rest" -gt 0 ]; then
		. tools/machine_slots.sh
		gsize="$(slots_group_size test_world "$rest")"
		if [ "$(slots_capacity test_world)" -gt 0 ]; then
			limited=1
			[ "$gsize" -lt "$rest" ] && echo "== worlds: $rest more worlds, but at most $gsize test worlds run at once on this machine: the rest start as slots come back"
			slots_group_acquire test_world "$gsize" "focused ${#W_LABEL[@]} worlds"
		fi
	fi
	echo "== worlds: ${#W_LABEL[@]} total"
	W_DONE=()
	for ((i = 0; i < ${#W_LABEL[@]}; i++)); do W_DONE[$i]=0; done
	while true; do
		running=0
		for ((i = 0; i < next; i++)); do
			[ "${W_DONE[$i]}" -eq 1 ] && continue
			if [ ! -f "${W_LOG[$i]}.rc" ] && kill -0 "${W_PID[$i]}" 2>/dev/null; then
				running=$((running + 1))
			else
				W_DONE[$i]=1
				# World 0 holds its own slot; every other world used one of the group's.
				if [ "$i" -gt 0 ] && [ "$limited" -eq 1 ]; then slots_group_release_one; fi
			fi
		done
		# Start the worlds still waiting for a hand-off slot: one per slot the group holds that no running world uses.
		while [ "$next" -lt "${#W_LABEL[@]}" ]; do
			if [ "$limited" -eq 1 ]; then
				local in_use=0 k
				for ((k = 1; k < next; k++)); do [ "${W_DONE[$k]}" -eq 0 ] && in_use=$((in_use + 1)); done
				[ "$in_use" -ge "$gsize" ] && break
			fi
			if [ "$limited" -eq 1 ]; then export SLOTS_PREHELD=test_world; fi
			if [ -n "$RUN_COMPILE_KEY" ] && [ "$(focused_compile_key)" != "$RUN_COMPILE_KEY" ]; then
				echo "== worlds: the tree changed since world 0 compiled; world ${W_LABEL[$next]} compiles its own"
				RUN_COMPILE_KEY=""
			fi
			start_world "$next"
			unset SLOTS_PREHELD
			next=$((next + 1))
			running=$((running + 1))
		done
		[ "$running" -eq 0 ] && [ "$next" -ge "${#W_LABEL[@]}" ] && break
		sleep 5
		waited=$((waited + 5))
		if [ $((waited % 120)) -eq 0 ]; then echo "== worlds: $(( $(date +%s) - began ))s elapsed, $running of ${#W_LABEL[@]} still running"; fi
	done
	slots_group_release 2>/dev/null || true
	unset KEEP_DERIVED_DME
	[ -z "${RUN_CAPTURE:-}" ] || rm -f "$RUN_CAPTURE" "$RUN_CAPTURE.sha256" "$RUN_CAPTURE.receipt.json"
	: >"$combined_log"
	for ((i = 0; i < ${#W_LABEL[@]}; i++)); do
		world_status "$i"
		W_RC[$i]=$?
		echo "================ world ${W_LABEL[$i]}, exit ${W_RC[$i]}"
		if [ "${W_RC[$i]}" -eq 0 ]; then tail -n 6 "${W_LOG[$i]}"; else cat "${W_LOG[$i]}"; rc=1; fi
		cat "${W_LOG[$i]}" >>"$combined_log"
		j="$(sed -n 's/.*(saved \(data\/test-runs\/[^)]*\.json\)).*/\1/p' "${W_LOG[$i]}" | tail -n 1)"
		jsons+=("$j")
	done
	SPLIT_JSON="$(node tools/merge_test_runs.js "${jsons[@]}")" || echo "== worlds: could not merge the records (${jsons[*]})" >&2
	echo "== worlds: all done in $(( $(date +%s) - began ))s"
	return "$rc"
}

SPLIT_JSON=""
set +e
if [ "$do_split" -eq 1 ]; then
	run_worlds
	rc=$?
	print_result "$combined_log" "$rc" "$SPLIT_JSON"
	if [ "$rc" -eq 0 ] && [ "$unran" -eq 1 ]; then rc=5; fi
	rm -f "$combined_log"
	if [ "$rc" -eq 0 ]; then
		rm -f data/focused-runs/split."$$".*.log data/focused-runs/split."$$".*.log.rc
	else
		echo "== worlds: unclean run; the per-world logs and exit records are kept: data/focused-runs/split.$$.N.log (and .log.rc)" >&2
	fi
	# Kept evidence is pruned after two days.
	find data/focused-runs -maxdepth 1 -name 'split.*' -mtime +2 -delete 2>/dev/null
	exit "$rc"
fi

if [ "$repeat" -eq 1 ]; then
	run_once 2>&1 | tee "$combined_log"
	rc=${PIPESTATUS[0]}
	print_result "$combined_log" "$rc"
	rm -f "$combined_log"
	if [ "$rc" -eq 0 ] && [ "$unran" -eq 1 ]; then rc=5; fi
	exit "$rc"
fi

failures=0
results=()
for ((i = 1; i <= repeat; i++)); do
	echo "=== focused run $i/$repeat ==="
	run_once 2>&1 | tee "$combined_log"
	rc=${PIPESTATUS[0]}
	unran=0
	print_result "$combined_log" "$rc"
	if [ "$rc" -eq 0 ] && [ "$unran" -eq 1 ]; then rc=5; fi
	if [ "$rc" -eq 0 ]; then
		results+=("run $i: pass")
	else
		results+=("run $i: FAIL")
		failures=$((failures + 1))
	fi
done
rm -f "$combined_log"
echo "=== focused repeat summary: $((repeat - failures))/$repeat passed ==="
printf '  %s\n' "${results[@]}"
[ "$failures" -eq 0 ]
