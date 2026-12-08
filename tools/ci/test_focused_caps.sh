#!/usr/bin/env bash
# Tests the three limits on tools/focused_test.sh against a fake world (no DM compile, no real DreamDaemon):
#   1. an exhaustive-tier test is refused (exit 3) unless --allow-exhaustive, and the refusal names its /representative;
#   2. the wall-clock cap: FOCUSED_MAX_MIN is clamped to 10 without --allow-exhaustive, and a run that passes the cap has its
#      DreamDaemon killed, its slot freed and "FOCUSED RUN CAPPED" printed;
#   3. no orphans: when the run's shell is killed, the world it started dies and the test-world slot a dead holder showed is freed;
#      when only the run's caller dies (an abandoned run), the guard stops the run the same way.
# The fixture is a scratch git repo holding copies of the tools, a tiny unit-test tree and a fake tools/build/build.sh that starts
# a "dreamdaemon" (a copy of sleep) and holds a test_world slot like the real runner does.
#
#   bash tools/ci/test_focused_caps.sh
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
T="$(mktemp -d)"
fails=0
ok() { echo "ok: $*"; }
fail() { echo "FAIL: $*"; fails=$((fails + 1)); }
cleanup() {
	[ -f "$T/dd.pid" ] && kill -9 "$(cat "$T/dd.pid")" 2>/dev/null
	rm -rf "$T"
}
trap cleanup EXIT

R="$T/repo"
mkdir -p "$R/tools/build" "$R/code" "$R/code/tests/unit_tests" "$T/bin" "$T/slots"
export FOCUSED_NO_TOOL_PREBUILD=1 # the fake tree has a stub build.sh; the prebuild is not what this test measures
for f in focused_test.sh test_tiers.sh run_guard.js machine_slots.sh run_below_normal.sh; do cp "$ROOT/tools/$f" "$R/tools/$f"; done
mkdir -p "$R/tools/lib" && cp "$ROOT/tools/lib/lockfile.sh" "$R/tools/lib/lockfile.sh" && cp "$ROOT/tools/lib/detach_process.sh" "$ROOT/tools/lib/detach_run.sh" "$R/tools/lib/"   # machine_slots.sh sources lockfile.sh (holder liveness, the reap guard, the caller watch); the guard starts through detach_process, whose far side is detach_run.sh
# The fake world: a process whose image name matches the guard's pattern (dreamdaemon), sleeping.
SLEEP="$(command -v sleep)"
case "$SLEEP" in *.exe) cp "$SLEEP" "$T/bin/dreamdaemon.exe" ;; *) cp "$SLEEP" "$T/bin/dreamdaemon" 2>/dev/null || cp "$(readlink -f "$SLEEP")" "$T/bin/dreamdaemon" ;; esac
[ -e "$T/bin/dreamdaemon" ] || [ -e "$T/bin/dreamdaemon.exe" ] || { cp "$(readlink -f "$SLEEP")" "$T/bin/dreamdaemon.exe"; }

cat >"$R/fluffstation.dme" <<'EOF'
#include "code\t.dm"
EOF
: >"$R/code/tests/unit_tests/_unit_tests.dm"
cat >"$R/code/t.dm" <<'EOF'
/datum/unit_test/big_sweep
	tier = TEST_TIER_EXHAUSTIVE

/datum/unit_test/big_sweep/representative
	tier = TEST_TIER_NORMAL

/datum/unit_test/lone_sweep
	tier = TEST_TIER_EXHAUSTIVE

/datum/unit_test/parent_of_sweep

/datum/unit_test/parent_of_sweep/child
	tier = TEST_TIER_EXHAUSTIVE

/datum/unit_test/quick

/datum/unit_test/hang
EOF
cat >"$R/tools/build/build.sh" <<'EOF'
#!/usr/bin/env bash
# fake dm-test: FAKE_MODE=quick finishes at once, FAKE_MODE=hang starts a fake DreamDaemon that never exits.
echo "$*" >>"$FAKE_ROOT/build.calls"
sleep "${FAKE_QUEUE_SEC:-0}" # time spent queued for a slot, before the run holds one
. tools/machine_slots.sh
slots_acquire test_world "fake world" >/dev/null 2>&1
trap 'slots_release' EXIT
if [ "${FAKE_MODE:-quick}" = hang ]; then
	PATH="$FAKE_BIN:$PATH" dreamdaemon 600 &
	echo $! >"$FAKE_ROOT/dd.pid"
	# what runDreamDaemonWithWatchdog() does for a real world
	wp="$(cat /proc/$!/winpid 2>/dev/null || echo $!)"
	mkdir -p "$FOCUSED_WORLD_REGISTRY" && echo dreamdaemon >"$FOCUSED_WORLD_REGISTRY/$wp"
	echo $$ >"$FAKE_ROOT/build.pid"
	wait $!
	exit 1
fi
echo "Unit-test summary: 1 passed, 0 failed, 0 skipped (saved data/test-runs/fake.json)"
EOF
chmod +x "$R/tools/build/build.sh"
git -C "$R" init -q 2>/dev/null
export FAKE_ROOT="$T" FAKE_BIN="$T/bin" MACHINE_SLOTS_DIR="$T/slots" SLOTS_TEST_WORLD=2 SLOTS_POLL_SEC=1 SLOTS_HEARTBEAT_SEC=1 BUILD_PRIORITY=normal FOCUS_SPLIT=0
focused() { (cd "$R" && bash tools/focused_test.sh "$@"); }
slot_dirs() { ls -d "$T"/slots/test_world/slot.* 2>/dev/null | wc -l; }
alive() { kill -0 "$1" 2>/dev/null; }

# ---- 1. the tier refusal ----------------------------------------------------------------------------------------------------
: >"$T/build.calls"
out="$(focused big_sweep 2>&1)"; rc=$?
[ "$rc" -eq 3 ] && ok "an exhaustive test is refused (exit 3)" || fail "big_sweep: expected exit 3, got $rc: $out"
echo "$out" | grep -q "big_sweep/representative" && ok "the refusal names the /representative" || fail "no representative named: $out"
out="$(focused lone_sweep 2>&1)"; rc=$?
[ "$rc" -eq 3 ] && echo "$out" | grep -q "no /representative" && ok "an exhaustive test with no representative is refused and says so" || fail "lone_sweep: $rc $out"
out="$(focused parent_of_sweep 2>&1)"; rc=$?
[ "$rc" -eq 3 ] && echo "$out" | grep -q "parent_of_sweep/child" && ok "a test with an exhaustive subtype is refused" || fail "parent_of_sweep: $rc $out"
[ ! -s "$T/build.calls" ] && ok "a refusal compiles and starts nothing" || fail "the fake build ran: $(cat "$T/build.calls")"
out="$(FAKE_MODE=quick focused big_sweep/representative 2>&1)"; rc=$?
[ "$rc" -eq 0 ] && echo "$out" | grep -q "FOCUSED RESULT: 1 passed" && ok "the /representative itself runs" || fail "representative: $rc $out"
out="$(FAKE_MODE=quick focused --force --allow-exhaustive lone_sweep 2>&1)"; rc=$?
[ "$rc" -eq 0 ] && ok "--allow-exhaustive lets an exhaustive test through" || fail "--allow-exhaustive: $rc $out"
grep -q -- "allow-exhaustive" "$T/build.calls" && fail "--allow-exhaustive leaked into the dm-test arguments" || ok "--allow-exhaustive is not passed to dm-test"
out="$(FAKE_MODE=quick focused quick 2>&1)"; rc=$?
[ "$rc" -eq 0 ] && ok "an ordinary test runs" || fail "quick: $rc $out"

# ---- 2a. the cap setting ----------------------------------------------------------------------------------------------------
eval "$(sed -n '/^focused_cap_minutes() {/,/^}/p' "$ROOT/tools/focused_test.sh")"
[ "$(unset FOCUSED_MAX_MIN; focused_cap_minutes 0 2>/dev/null)" = 10 ] && ok "the default cap is 10 minutes" || fail "default cap"
[ "$(FOCUSED_MAX_MIN=5 focused_cap_minutes 0 2>/dev/null)" = 5 ] && ok "FOCUSED_MAX_MIN lowers the cap" || fail "lowered cap"
[ "$(FOCUSED_MAX_MIN=45 focused_cap_minutes 0 2>/dev/null)" = 10 ] && ok "a cap above 10 is clamped to 10 without --allow-exhaustive" || fail "clamp"
[ "$(FOCUSED_MAX_MIN=45 focused_cap_minutes 1 2>/dev/null)" = 45 ] && ok "--allow-exhaustive lifts the clamp" || fail "unclamped"
[ "$(FOCUSED_MAX_MIN=abc focused_cap_minutes 0 2>/dev/null)" = 10 ] && ok "a bad value falls back to 10" || fail "bad value"


# ---- 2b. the cap kills the world --------------------------------------------------------------------------------------------
rm -f "$T/dd.pid"
start=$(date +%s)
out="$(FAKE_MODE=hang FOCUSED_MAX_SEC=8 FOCUSED_GUARD_POLL_MS=1000 timeout 120 bash -c "cd '$R' && bash tools/focused_test.sh hang" 2>&1)"; rc=$?
took=$(( $(date +%s) - start ))
dd_pid="$(cat "$T/dd.pid" 2>/dev/null)"
if [ "$rc" -ne 124 ] && [ "$rc" -ne 0 ] && [ "$took" -lt 100 ]; then ok "a run past the cap ends by itself (${took}s, exit $rc)"; else fail "the capped run did not end: rc=$rc took=${took}s: $out"; fi
echo "$out" | grep -q "FOCUSED RUN CAPPED" && ok "the cap is reported" || fail "no CAPPED line: $out"
[ -n "$dd_pid" ] && ! alive "$dd_pid" && ok "the cap killed the DreamDaemon" || fail "the fake DreamDaemon ($dd_pid) is still running"
sleep 2
[ "$(slot_dirs)" -eq 0 ] && ok "the cap freed the test_world slot" || fail "a slot is still held: $(ls "$T"/slots/test_world 2>&1)"

# ---- 2c. queue time is not run time --------------------------------------------------------------------------------------
out="$(FAKE_MODE=quick FAKE_QUEUE_SEC=14 FOCUSED_MAX_SEC=8 FOCUSED_GUARD_POLL_MS=1000 timeout 200 bash -c "cd '$R' && bash tools/focused_test.sh --force quick" 2>&1)"; rc=$?
[ "$rc" -eq 0 ] && ok "a run that queued longer than the cap is not capped" || fail "queue time counted against the cap: $rc $out"
echo "$out" | grep -q "FOCUSED RUN TIME: queued" && ok "queue time is reported separately" || fail "no queued line: $out"

# ---- 2d. an edit to an untracked file moves the rerun digest and the compile key -----------------------------------------------
eval "$(sed -n '/^untracked_state() {/,/^}/p;/^tree_digest() {/,/^}/p;/^focused_compile_key() {/,/^}/p' "$ROOT/tools/focused_test.sh")"
args=(quick)
(cd "$R" && git add -A >/dev/null 2>&1 && git -c user.name=t -c user.email=t@t commit -qm fixture >/dev/null 2>&1)
printf 'one\n' >"$R/code/scratch_untracked.dm"
printf 'junk\n' >"$R/code/ignored.out"
printf '*.out\n' >"$R/.gitignore"
d1="$(cd "$R" && tree_digest)"; k1="$(cd "$R" && focused_compile_key)"
[ "$d1" = "$(cd "$R" && tree_digest)" ] && ok "the digest is stable while nothing changes" || fail "digest not stable"
printf 'two\n' >"$R/code/scratch_untracked.dm"
d2="$(cd "$R" && tree_digest)"; k2="$(cd "$R" && focused_compile_key)"
[ "$d1" != "$d2" ] && ok "editing an untracked file changes the tree digest" || fail "untracked edit left the digest at $d1"
[ "$k1" != "$k2" ] && ok "editing an untracked file changes the compile key" || fail "untracked edit left the compile key at $k1"
printf 'changed\n' >"$R/code/ignored.out"
[ "$d2" = "$(cd "$R" && tree_digest)" ] && ok "an ignored file does not move the digest" || fail "an ignored file moved the digest"
rm -f "$R/code/scratch_untracked.dm" "$R/code/ignored.out" "$R/.gitignore"
# a new untracked file in any other compiled input root (interface, maps/common, icons, config, html) moves the digest too, so a rerun is not reported as a pass
for rel in interface/x.dm maps/common/x.dm icons/x.png.toml config/x.txt html/x.html; do
	dd0="$(cd "$R" && tree_digest)"; mkdir -p "$R/$(dirname "$rel")"; printf 'new\n' >"$R/$rel"
	[ "$dd0" != "$(cd "$R" && tree_digest)" ] && ok "a new untracked $rel moves the rerun digest" || fail "a new untracked $rel left the rerun digest unchanged"
	rm -f "$R/$rel"
done

# ---- 3. no orphans when the shell dies --------------------------------------------------------------------------------------
rm -f "$T/dd.pid" "$T/build.pid"
cd "$R" || exit 1
FAKE_MODE=hang FOCUSED_GUARD_POLL_MS=1000 bash tools/focused_test.sh hang >"$T/orphan.out" 2>&1 &
shell_pid=$!
cd "$ROOT" || exit 1
for _ in $(seq 1 60); do [ -s "$T/dd.pid" ] && [ -s "$T/build.pid" ] && break; sleep 1; done
dd_pid="$(cat "$T/dd.pid" 2>/dev/null)"
if [ -z "$dd_pid" ] || ! alive "$dd_pid"; then
	fail "the fake world did not start: $(cat "$T/orphan.out")"
else
	sleep 3 # let the guard record the world
	# What a stopped task does: the shell and the runner die at once, the world (its own process) is left behind.
	kill -9 "$(cat "$T/build.pid")" 2>/dev/null
	kill -9 "$shell_pid" 2>/dev/null
	alive "$dd_pid" && ok "setup: the world outlived its shell" || fail "setup: the world died with the shell, so the test proves nothing"
	for _ in $(seq 1 30); do alive "$dd_pid" || break; sleep 1; done
	alive "$dd_pid" && fail "the orphaned DreamDaemon is still running 30 s after its shell died" || ok "an orphaned DreamDaemon is killed when its shell dies"
	for _ in $(seq 1 15); do [ "$(slot_dirs)" -eq 0 ] && break; sleep 1; done
	[ "$(slot_dirs)" -eq 0 ] && ok "the dead run's test_world slot is freed" || fail "a dead holder's slot is still there: $(cat "$T"/slots/test_world/slot.*/owner 2>&1)"
fi

# ---- 3b. an abandoned run stops: its caller dies while the run's own shell lives ---------------------------------------------
# What a tool call that ends, is stopped or times out leaves behind: the focused script itself keeps running with no console, and the
# compiles and worlds it would start next open visible windows (tools/lib/lockfile.sh "the caller watch"). The guard watches the caller.
rm -f "$T/dd.pid" "$T/build.pid" "$T/run.pid"
# (the caller is this bash -c itself: `cd x && run &` would background a subshell, which would then be the run's parent)
bash -c 'cd "$1" || exit 1; FAKE_MODE=hang FOCUSED_GUARD_POLL_MS=1000 bash tools/focused_test.sh --force hang >"$2/abandoned.out" 2>&1 & echo $! >"$2/run.pid"; wait' _ "$R" "$T" &
caller_pid=$!
for _ in $(seq 1 60); do [ -s "$T/dd.pid" ] && break; sleep 1; done
dd_pid="$(cat "$T/dd.pid" 2>/dev/null)"; run_pid="$(cat "$T/run.pid" 2>/dev/null)"
if [ -z "$dd_pid" ] || ! alive "$dd_pid"; then
	fail "the abandoned run's fake world did not start: $(cat "$T/abandoned.out")"
else
	sleep 3 # let the guard record the world
	kill -9 "$caller_pid" 2>/dev/null
	alive "$run_pid" && ok "setup: the run outlived its caller" || fail "setup: the run died with its caller, so the test proves nothing"
	for _ in $(seq 1 30); do alive "$run_pid" || alive "$dd_pid" || break; sleep 1; done
	alive "$run_pid" && fail "the abandoned run's shell is still running 30 s after its caller died" || ok "an abandoned run's shell is stopped when its caller dies"
	alive "$dd_pid" && fail "the abandoned run's DreamDaemon is still running" || ok "an abandoned run's DreamDaemon is killed"
	for _ in $(seq 1 15); do [ "$(slot_dirs)" -eq 0 ] && break; sleep 1; done
	[ "$(slot_dirs)" -eq 0 ] && ok "the abandoned run's test_world slot is freed" || fail "an abandoned run's slot is still there: $(cat "$T"/slots/test_world/slot.*/owner 2>&1)"
fi

# 4. every compile goes through the one shared dmbc daemon (user order 2026-12-06): no entry point forces a one-shot compile or
#    forbids the daemon; NATIVE_NO_DAEMON=1 stays an opt-out a caller sets on purpose.
for f in tools/focused_test.sh tools/post_push_check.sh tools/test_server.sh tools/land.sh tools/merge_master.sh; do
	if grep -nE '^[[:space:]]*(export[[:space:]]+)?[^#]*(NATIVE_NO_DAEMON=1|DMB_DAEMON_AUTOSTART=0)' "$ROOT/$f" | grep -v '^[0-9]*:[[:space:]]*#' | grep -q .; then
		fail "$f forces a one-shot or daemon-less compile"
	else
		ok "$f leaves the daemon on"
	fi
done

[ "$fails" -eq 0 ] && { echo "test_focused_caps: ok"; exit 0; }
echo "test_focused_caps: $fails FAILED"
exit 1
