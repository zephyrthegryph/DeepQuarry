#!/usr/bin/env bash
# Self-test of tools/lib/detach_process.sh, the one way tools/ starts background work that outlives its caller (on Windows: a hidden
# console of its own, so no window opens on the user's desktop when the job starts git, node or bash). Also a guard: no other
# `nohup` start and no node `detached: true` spawn may come back in tools/.
set -uo pipefail
cd "$(dirname "$0")/../.."
fails=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fails=$((fails + 1)); fi; }

. tools/lib/detach_process.sh
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/a dir"
log="$tmp/a dir/job.log"
# arguments with spaces, quotes and a dollar sign arrive as they were given, in the caller's directory, output in the log
cd "$tmp/a dir" && detach_process "$log" bash -c 'echo "pwd=$(basename "$PWD")"; printf "arg=[%s]\n" "$@"; git --version >/dev/null && echo git-ok; echo done' _ "two words" "it's" '$HOME'
cd - >/dev/null
check "a start reports a pid" '[ -n "$DETACH_PID" ]'
for _ in $(seq 1 100); do grep -q '^done$' "$log" 2>/dev/null && break; sleep 0.2; done
check "the job ran and finished" 'grep -q "^done$" "$log"'
check "in the caller's directory" 'grep -q "^pwd=a dir$" "$log"'
check "arguments survive unchanged" 'grep -qx "arg=\[two words\]" "$log" && grep -qx "arg=\[it'"'"'s\]" "$log" && grep -qx "arg=\[\$HOME\]" "$log"'
check "its native children run (git)" 'grep -q "^git-ok$" "$log"'
# a job outlives the shell that started it
(detach_process "$tmp/late.log" bash -c 'sleep 2; echo late')
for _ in $(seq 1 60); do grep -q late "$tmp/late.log" 2>/dev/null && break; sleep 0.2; done
check "the job outlives its starter" 'grep -q late "$tmp/late.log"'

# a job whose output is dropped writes no file named nul in the caller's directory
cd "$tmp" && detach_process /dev/null bash -c 'echo dropped; touch "$1"' _ "$tmp/dropped.done"
cd - >/dev/null
for _ in $(seq 1 60); do [ -f "$tmp/dropped.done" ] && break; sleep 0.2; done
check "/dev/null output is dropped, not written to a file named nul" '[ -f "$tmp/dropped.done" ] && [ ! -e "$tmp/nul" ]'

# guards: every background start in tools/ goes through detach_process
stray="$(grep -rnE '(^|[;&|(]\s*)nohup ' tools --include='*.sh' | grep -v '^tools/lib/detach_process.sh:' | grep -v '^tools/ci/test_' || true)"
check "no other nohup start in tools/ ($stray)" '[ -z "$stray" ]'
stray="$(grep -rnE 'detached:\s*true' tools --include='*.ts' --include='*.js' | grep -v node_modules | grep -v '\.test\.ts:' | grep -v '^\S*:\s*//' | grep -vE ':[0-9]+:\s*//' || true)"
check "no node detached spawn in tools/ ($stray)" '[ -z "$stray" ]'

[ "$fails" -eq 0 ] && echo "test_detach: ok" || { echo "test_detach: $fails failed"; exit 1; }
