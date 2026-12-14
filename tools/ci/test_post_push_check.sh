#!/usr/bin/env bash
# Self-test of tools/post_push_check.sh with a stub boot on a scratch repository.
set -uo pipefail
for _v in $(compgen -e | grep -E "^GIT_CONFIG_|^($(paste -sd'|' "$(dirname "${BASH_SOURCE[0]}")/env_names.txt"))\$"); do unset "$_v"; done; unset _v
unset MSYS_NO_PATHCONV
here="$(cd "$(dirname "$0")/../.." && pwd)"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { echo "PASS: $1"; }; bad() { echo "FAIL: $1"; fail=1; }
git init -q --bare "$tmp/o.git"; git -C "$tmp/o.git" symbolic-ref HEAD refs/heads/master
git init -q "$tmp/r"; cd "$tmp/r" || exit 1; git config user.email t@t; git config user.name t; git remote add origin "$tmp/o.git"
c() { git commit -q --allow-empty -m "$1"; git push -q origin HEAD:refs/heads/master; git rev-parse HEAD; }
git branch -M master 2>/dev/null
export HEALTH_STATE="$tmp/s" HEALTH_REPO="$tmp/r" HEALTH_MIN_FREE_GB=0 HEALTH_POLL=0 ZERO_FILL_LOG="$tmp/zero-fill.tsv"
cat >"$tmp/boot.sh" <<E
#!/usr/bin/env bash
echo "\$1" >>"$tmp/booted"
cat "$tmp/result"
E
export HEALTH_CMD="bash $tmp/boot.sh"
t="$here/tools/post_push_check.sh"
v() { sed -n "s/^$1=//p" "$tmp/s/verdict.txt"; }
a="$(c one)"; echo 'FOCUSED RESULT: 1 passed, 0 failed (json: x)' >"$tmp/result"; bash "$t" run
[ "$(v status)" = pass ] && [ "$(v last_good)" = "$a" ] && [ ! -f "$tmp/s/MASTER_BROKEN.txt" ] && ok "a passing boot is recorded as last good" || bad "pass: $(cat "$tmp/s/verdict.txt")"
n=$(wc -l <"$tmp/booted"); bash "$t" run; [ "$(wc -l <"$tmp/booted")" = "$n" ] && ok "an unchanged master is not checked again" || bad "rechecked"
c two >/dev/null; b="$(c three)"; : >"$tmp/booted"; echo 'FOCUSED RESULT: 0 passed, 1 failed (json: x)' >"$tmp/result"; bash "$t" run
[ "$(cat "$tmp/booted")" = "$b" ] && ok "a burst of pushes checks only the newest" || bad "burst: $(cat "$tmp/booted")"
[ "$(v status)" = FAIL ] && [ "$(v range)" = "$a..$b" ] && grep -q "$a..$b" "$tmp/s/MASTER_BROKEN.txt" && ok "a failure names the first bad range and writes MASTER_BROKEN.txt" || bad "fail: $(cat "$tmp/s/verdict.txt")"
out="$(bash "$t" status)"; grep -q 'MASTER DOES NOT BOOT' <<<"$out" && ok "status shows it" || bad "status"
d="$(c four)"; echo 'FOCUSED RESULT: no results (exit code 1)' >"$tmp/result"; bash "$t" run
[ "$(v status)" = unknown ] && [ -f "$tmp/s/MASTER_BROKEN.txt" ] && [ "$(v last_good)" = "$a" ] && ok "no result is unknown: it neither blames nor clears" || bad "unknown: $(cat "$tmp/s/verdict.txt")"
d2="$(c four-b)"; echo 'FOCUSED RESULT: 1 passed, 0 failed (json: x) [exit 1: the world was not clean: boot gate, watchdog or crash]' >"$tmp/result"; bash "$t" run
[ "$(v status)" = FAIL ] && [ -f "$tmp/s/MASTER_BROKEN.txt" ] && ok "a not-clean boot with 0 failed is FAIL, not pass" || bad "not clean: $(cat "$tmp/s/verdict.txt")"
e="$(c five)"; echo 'FOCUSED RESULT: 1 passed, 0 failed' >"$tmp/result"; bash "$t" run
[ ! -f "$tmp/s/MASTER_BROKEN.txt" ] && [ "$(v last_good)" = "$e" ] && ok "a pass clears it" || bad "clear"
f="$(c six)"; : >"$tmp/booted"; HEALTH_MIN_FREE_GB=99999 HEALTH_RAM_WAITS=1 bash "$t" run
[ ! -s "$tmp/booted" ] && ok "no check starts under the RAM floor" || bad "RAM"
# The holder lives until the test kills it, not a fixed time: beside the other self-tests of check_ratchets.sh a slow `run` outlasted a
# `sleep 30` holder, found it dead, took the lock and booted ("two runners"; test_lane_pool.sh's holder is the same).
mkdir "$tmp/s/run.lock"; sleep 3600 & h=$!; echo "$h" >"$tmp/s/run.lock/pid"; bash "$t" run; [ ! -s "$tmp/booted" ] && ok "one runner at a time" || bad "two runners"; kill "$h" 2>/dev/null; wait "$h" 2>/dev/null
bash "$t" run; [ "$(cat "$tmp/booted")" = "$f" ] && ok "a dead runner's lock is replaced (older pid-inside record)" || bad "dead lock"
mkdir "$tmp/s/run.lock"; sleep 3600 & h=$!; printf 'pid=%s\n' "$h" >"$tmp/s/run.lock.owner"; : >"$tmp/booted"; bash "$t" run; [ ! -s "$tmp/booted" ] && ok "one runner at a time (owner record)" || bad "two runners (owner record)"; kill "$h" 2>/dev/null; wait "$h" 2>/dev/null
bash "$t" run 2>/dev/null; [ ! -e "$tmp/s/run.lock" ] && [ ! -e "$tmp/s/run.lock.owner" ] && ok "a dead runner's owner record is broken" || bad "dead owner record"
s=$(date +%s); bash "$t" start; [ $(( $(date +%s) - s )) -lt 10 ] && ok "start returns at once" || bad "start blocks"
# a boot that regenerated a tracked manifest (stale on master) must not wedge the next switch: settle puts HEAD's content back, staged or not
git init -q "$tmp/w"; ( cd "$tmp/w" && git config user.email t@t && git config user.name t && echo old >fluffstation.dme && echo keep >other.txt && git add -A && git commit -qm w && git commit -q --allow-empty -m next )
echo regenerated >"$tmp/w/fluffstation.dme"; ( cd "$tmp/w" && git add fluffstation.dme ); echo mine >"$tmp/w/other.txt"
bash "$t" settle "$tmp/w" >/dev/null
if [ "$(cat "$tmp/w/fluffstation.dme")" = old ] && git -C "$tmp/w" diff --quiet HEAD -- fluffstation.dme && [ "$(cat "$tmp/w/other.txt")" = mine ] && git -C "$tmp/w" switch -q --detach HEAD~1 2>/dev/null; then ok "settle clears a regenerated manifest (and only it) so the switch goes through"; else bad "settle: $(git -C "$tmp/w" status --short)"; fi
# a file zero-filled at its recorded size and mtime is clean to git's stat cache: repair finds it by content and puts the index's bytes back
git init -q "$tmp/z"; ( cd "$tmp/z" && git config user.email t@t && git config user.name t && mkdir -p 'd ir' && printf 'fn main() {}\n' >'d ir/a b.rs' && echo fine >ok.txt && git add -A && git commit -qm z )
# The files are back-dated before the index is rewritten: an entry whose mtime is not older than the index file is "racily clean" to git,
# which then compares its content, so a file written in the same second as the index was seen as changed (the setup failed at random).
touch -d '-1 minute' "$tmp/z/d ir/a b.rs" "$tmp/z/ok.txt"
git -C "$tmp/z" update-index -q --really-refresh; m="$(stat -c %y "$tmp/z/d ir/a b.rs")"   # with its nanoseconds: git compares them, and a whole-second touch would differ from the recorded mtime
head -c "$(stat -c %s "$tmp/z/d ir/a b.rs")" /dev/zero >"$tmp/z/d ir/a b.rs"; touch -d "$m" "$tmp/z/d ir/a b.rs"
git -C "$tmp/z" diff --quiet || bad "repair setup: the stat cache already saw the change"
out="$(bash "$t" repair "$tmp/z")"
if [ "$(cat "$tmp/z/d ir/a b.rs")" = 'fn main() {}' ] && grep -q 'repairing d ir/a b.rs' <<<"$out" && ! grep -q ok.txt <<<"$out" && [ -z "$(git -C "$tmp/z" status --porcelain)" ]; then ok "repair restores a file git's stat cache calls clean (and only it)"; else bad "repair: $out / $(git -C "$tmp/z" status --short)"; fi
[ -z "$(bash "$t" repair "$tmp/z")" ] && ok "repair is silent on an intact tree" || bad "repair on an intact tree"
IFS=$'\t' read -r _ who _ path size mod _ <"$tmp/zero-fill.tsv"
[ "$who" = health ] && [ "$path" = 'd ir/a b.rs' ] && [ "$size" = 13 ] && [ "$mod" = 13 ] && ok "repair logs the path, who and size" || bad "repair log: $(cat "$tmp/zero-fill.tsv")"
# a stat-hidden change that is not zero-fill (somebody's work, or another corruption) is never overwritten
m="$(stat -c %y "$tmp/z/ok.txt")"; printf 'mine\n' >"$tmp/z/ok.txt"; touch -d "$m" "$tmp/z/ok.txt"
out="$(bash "$t" repair "$tmp/z")"
[ "$(cat "$tmp/z/ok.txt")" = mine ] && grep -q 'ok.txt differs from the index but is not zero-filled; left alone' <<<"$out" && [ "$(wc -l <"$tmp/zero-fill.tsv")" -eq 1 ] && ok "repair leaves a non-zero change alone, unlogged" || bad "non-zero change: $out / $(cat "$tmp/z/ok.txt")"
[ "$fail" -eq 0 ] && echo "ALL PASSED" || { echo "SOME FAILED"; exit 1; }
