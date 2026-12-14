#!/usr/bin/env bash
# Proves tools/disk_budget.sh on a temp tree (never the real cache): over-budget eviction oldest first, units in use kept (recently
# modified, leased slot, newest keep), an unknown directory removed, a file-level table and a per-worktree growth dir capped, the
# whole-cache total cap, and the disk floor refusing heavy work. Cargo targets are evicted ONLY as whole profile directories (never file by file),
# never in a permanent, leased or slot-holding worktree, never while recently modified.
set -uo pipefail
cd "$(dirname "$0")/../.."
fail=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }
T="$(mktemp -d)"; T="$(cygpath -m "$T" 2>/dev/null || echo "$T")"; trap 'rm -rf "$T"' EXIT
export TOOLS_CACHE_ROOT="$T/cache" WORKTREE_ROOT="$T/wt" DISK_MANIFEST="$T/m.toml" DISK_TOOLS=0 DISK_FREE_GB=500
mkdir -p "$TOOLS_CACHE_ROOT/lane-pool" "$TOOLS_CACHE_ROOT/logs" "$WORKTREE_ROOT"
cat >"$T/m.toml" <<'TOML'
[settings]
total_gb = 60
floor_gb = 50
aggressive_pct = 50
min_idle_min = 30
index_ttl_min = 0
permanent_worktrees = perm-wt
[cache.units]
policy = children-lru
cap_mb = 3
protect = leased-slot
[cache.logs]
policy = files-lru
depth = 2
cap_mb = 2
keep = 1
[cache.bins]
policy = files-lru
cap_mb = 2
glob = *.bin|*.seg
[cache.targets]
policy = cargo-units
cap_mb = 100
sub_cap_mb = 2
[cache.cargo]
policy = cargo-units
cap_mb = 100
sub_cap_mb = 2
age_days = 5
[cache.small]
policy = children-lru
cap_mb = 100
[cache.hot]
policy = children-lru
cap_mb = 100
squeeze = no
[cache.slots]
policy = state
[cache.lane-pool]
policy = state
[worktree.cargo]
path = tools/analyze/target
policy = cargo-units
cap_mb = 2
age_days = 7
[worktree.dmbt]
path = tools/dmb/target
policy = cargo-units
cap_mb = 2
age_days = 7
[worktree.growth]
path = data/test-runs
policy = files-lru
cap_mb = 1
age_days = 3
TOML
mk() { head -c "$2" /dev/zero >"$1"; if [ -n "${3:-}" ]; then touch -d "$3" "$1"; fi; }   # mk <file> <bytes> [touch -d date]
unit() { mkdir -p "$1"; mk "$1/blob" 1048576; touch -d "$2" "$1/blob" "$1"; }
# children-lru: five 1 MB units against a 3 MB cap; the oldest unprotected goes, the leased one and the fresh one are spared
unit "$TOOLS_CACHE_ROOT/units/u1" "5 days ago"
unit "$TOOLS_CACHE_ROOT/units/pool-9" "6 days ago"; : >"$TOOLS_CACHE_ROOT/lane-pool/pool-9.lease"
unit "$TOOLS_CACHE_ROOT/units/u2" "4 days ago"
unit "$TOOLS_CACHE_ROOT/units/u3" "3 days ago"
unit "$TOOLS_CACHE_ROOT/units/fresh" "1 minute ago"
# cargo targets (cargo-units): a profile directory holds .fingerprint; `cprofile <dir> <days ago> <files> [oldest file days ago]` makes one of 1 MB files.
# The file times are set AFTER the directories, so a unit's age is the age of its newest file or directory.
cprofile() { local d="$1" i; mkdir -p "$d/.fingerprint/c" "$d/deps"; for i in $(seq 1 "$3"); do mk "$d/deps/d$i.rlib" 1048576 "$2"; done; mk "$d/.fingerprint/c/lib" 10 "$2"
	[ -n "${4:-}" ] && touch -d "$4" "$d/deps/d1.rlib"; touch -d "$2" "$d/deps" "$d/.fingerprint/c" "$d/.fingerprint" "$d"; }
for o in lane1 lane2 lane3 pool-8 perm-wt lane4; do mkdir -p "$TOOLS_CACHE_ROOT/targets/$o"; done
: >"$TOOLS_CACHE_ROOT/lane-pool/pool-8.lease"
# lane1: two idle profiles over the 2 MB per-owner cap: the least recently modified goes WHOLE, the other stays intact
cprofile "$TOOLS_CACHE_ROOT/targets/lane1/analyze-test/debug" "5 days ago" 3
cprofile "$TOOLS_CACHE_ROOT/targets/lane1/analyze-test/release" "4 days ago" 1
# lane2: over the cap, but in use (modified a minute ago) although its oldest file is days old: kept whole, the old file included
cprofile "$TOOLS_CACHE_ROOT/targets/lane2/t/debug" "1 minute ago" 4 "9 days ago"
# lane3: idle and over the cap, but it holds a machine slot right now
cprofile "$TOOLS_CACHE_ROOT/targets/lane3/t/debug" "6 days ago" 3
mkdir -p "$TOOLS_CACHE_ROOT/slots/cargo/slot.1"; printf 'kind=bash\npid=1\nworktree=E:/projects/dq-wt/lane3\n' >"$TOOLS_CACHE_ROOT/slots/cargo/slot.1/owner"
# a leased pool slot and a permanent worktree: idle and over the cap, never touched
cprofile "$TOOLS_CACHE_ROOT/targets/pool-8/t/debug" "6 days ago" 3
cprofile "$TOOLS_CACHE_ROOT/targets/perm-wt/t/debug" "6 days ago" 3
# lane4: nothing but leftovers, idle: the owner directory goes whole
mkdir -p "$TOOLS_CACHE_ROOT/targets/lane4/tmp"; mk "$TOOLS_CACHE_ROOT/targets/lane4/tmp/x" 100 "3 days ago"; touch -d "3 days ago" "$TOOLS_CACHE_ROOT/targets/lane4/tmp" "$TOOLS_CACHE_ROOT/targets/lane4"
# a glob table (the dmbc analysis stores: one directory per image, *.bin): four 1 MB matching files against 2 MB go oldest first; a file the
# glob does not name is not the table's and stays, however old. Before the g2r fix every glob expression ended in a stray `}` and matched nothing.
for i in 1 2 3; do mkdir -p "$TOOLS_CACHE_ROOT/bins/img$i"; mk "$TOOLS_CACHE_ROOT/bins/img$i/persist-$i.bin" 1048576 "$((i + 1)) days ago"; done
mk "$TOOLS_CACHE_ROOT/bins/img1/seg.seg" 1048576 "6 days ago"; mk "$TOOLS_CACHE_ROOT/bins/img1/notes.txt" 1048576 "9 days ago"
# a cargo 1.100 profile (the build-dir layout: .cargo-lock, build/<package>/<hash>/fingerprint, no .fingerprint), idle and over the 2 MB
# per-owner cap: it is a unit and goes whole like any other. A .fingerprint-only search found none, so no cargo target was ever evicted.
d="$TOOLS_CACHE_ROOT/targets/lane6/t/release"; mkdir -p "$d/build/pkg/0f05/fingerprint" "$d/deps"; : >"$d/.cargo-lock"
for i in 1 2 3; do mk "$d/build/pkg/0f05/out$i.rlib" 1048576 "6 days ago"; done; mk "$d/build/pkg/0f05/fingerprint/lib" 10 "6 days ago"
touch -d "6 days ago" "$d/.cargo-lock" "$d/build/pkg/0f05/fingerprint" "$d/build/pkg/0f05" "$d/build/pkg" "$d/build" "$d/deps" "$d"
# files-lru with keep: three 1 MB files against 2 MB; the oldest goes and the newest is kept
for i in 1 2 3; do mk "$TOOLS_CACHE_ROOT/logs/f$i.dat" 1048576 "$((i + 1)) days ago"; done
# unknown directory (old), unknown directory (busy), unknown stray file (old), a state dir
mkdir -p "$TOOLS_CACHE_ROOT/mystery" "$TOOLS_CACHE_ROOT/mystery-busy" "$TOOLS_CACHE_ROOT/slots" "$TOOLS_CACHE_ROOT/dmb-probe-old" "$TOOLS_CACHE_ROOT/train/queue" "$TOOLS_CACHE_ROOT/lane-pool/self"
mk "$TOOLS_CACHE_ROOT/dmb-probe-old/x" 2048 "3 days ago"; touch -d "3 days ago" "$TOOLS_CACHE_ROOT/dmb-probe-old"
mk "$TOOLS_CACHE_ROOT/train/queue/q1.q" 10 "30 days ago"; touch -d "30 days ago" "$TOOLS_CACHE_ROOT/train/queue" "$TOOLS_CACHE_ROOT/train"
mk "$TOOLS_CACHE_ROOT/lane-pool/self/x" 10 "30 days ago"; touch -d "30 days ago" "$TOOLS_CACHE_ROOT/lane-pool/self"
mk "$TOOLS_CACHE_ROOT/mystery/x" 2048 "3 days ago"; touch -d "3 days ago" "$TOOLS_CACHE_ROOT/mystery"
mk "$TOOLS_CACHE_ROOT/mystery-busy/x" 2048
mk "$TOOLS_CACHE_ROOT/slots/owner" 10 "9 days ago"
mk "$TOOLS_CACHE_ROOT/stray.log" 100 "2 days ago"
# an unknown stray cargo target (CACHEDIR.TAG): a cache by its own word, removed when idle
mkdir -p "$TOOLS_CACHE_ROOT/stray-target/debug"; mk "$TOOLS_CACHE_ROOT/stray-target/CACHEDIR.TAG" 40 "3 days ago"; mk "$TOOLS_CACHE_ROOT/stray-target/debug/x" 2048 "3 days ago"; touch -d "3 days ago" "$TOOLS_CACHE_ROOT/stray-target/debug" "$TOOLS_CACHE_ROOT/stray-target"
# a worktree growth dir: three 1 MB files, 1 MB cap, one past the 3 day age cap
mkdir -p "$WORKTREE_ROOT/lane-a/data/test-runs"; git init -q "$WORKTREE_ROOT/lane-a"
mk "$WORKTREE_ROOT/lane-a/data/test-runs/old.log" 1048576 "10 days ago"
mk "$WORKTREE_ROOT/lane-a/data/test-runs/mid.log" 1048576 "2 hours ago"
mk "$WORKTREE_ROOT/lane-a/data/test-runs/new.log" 1048576 "1 minute ago"
# a COMMITTED file in the growth dir, old and over the cap: git tracks it, so the enforcer must never delete it
mk "$WORKTREE_ROOT/lane-a/data/test-runs/tracked.log" 1048576 "20 days ago"
git -C "$WORKTREE_ROOT/lane-a" add -f data/test-runs/tracked.log && git -C "$WORKTREE_ROOT/lane-a" -c user.name=t -c user.email=t@t commit -q -m t
touch -d "20 days ago" "$WORKTREE_ROOT/lane-a/data/test-runs/tracked.log"

# a worktree own cargo target: an idle 3 MB profile over the 2 MB cap goes whole, the oldest file of a smaller fresh one never goes alone
cprofile "$WORKTREE_ROOT/lane-a/tools/analyze/target/debug" "5 days ago" 3
cprofile "$WORKTREE_ROOT/lane-a/tools/analyze/target/fresh" "1 minute ago" 1 "9 days ago"
mkdir -p "$WORKTREE_ROOT/perm-wt/tools/analyze/target"; git init -q "$WORKTREE_ROOT/perm-wt"; cprofile "$WORKTREE_ROOT/perm-wt/tools/analyze/target/debug" "9 days ago" 3

# the Codex cargo dir (cache/cargo/<owner>/<profile>): an idle unleased owner loses its profile whole, one named after a leased slot is kept
cprofile "$TOOLS_CACHE_ROOT/cargo/codex-topic/debug" "6 days ago" 3
cprofile "$TOOLS_CACHE_ROOT/cargo/pool-8-topic/debug" "6 days ago" 3
cprofile "$TOOLS_CACHE_ROOT/cargo/codex-live/debug" "1 minute ago" 3
# compiler slots (pool-c*/tools/dmb/target): an idle unleased slot loses the profile whole, a leased one never does
for w in pool-c8 pool-c9; do mkdir -p "$WORKTREE_ROOT/$w/tools/dmb/target"; git init -q "$WORKTREE_ROOT/$w"; cprofile "$WORKTREE_ROOT/$w/tools/dmb/target/debug" "6 days ago" 3; done
# a reserved slot (pool-c2, not leased): its owner manages it by hand, so neither its own target nor its cargo-targets directory is touched
mkdir -p "$WORKTREE_ROOT/pool-c2/tools/analyze/target"; git init -q "$WORKTREE_ROOT/pool-c2"; cprofile "$WORKTREE_ROOT/pool-c2/tools/analyze/target/dev-fast" "9 days ago" 3
cprofile "$TOOLS_CACHE_ROOT/targets/pool-c2/dmb/debug" "9 days ago" 3
: >"$TOOLS_CACHE_ROOT/lane-pool/pool-c9.lease"

dry="$(bash tools/disk_budget.sh enforce --dry-run 2>&1)"
check "dry run removes nothing" '[ -d "$TOOLS_CACHE_ROOT/units/u1" ] && [ -d "$TOOLS_CACHE_ROOT/mystery" ]'
check "dry run reports what it would remove" 'grep -q "would remove .*units/u1" <<<"$dry"'
check "dry run leaves every cargo profile alone" '[ -d "$TOOLS_CACHE_ROOT/targets/lane1/analyze-test/debug" ] && grep -q "would remove .*lane1/analyze-test/debug .*whole cargo profile" <<<"$dry"'

out="$(bash tools/disk_budget.sh enforce 2>&1)"; echo "$out" | sed 's/^/     /'
check "over-budget: the oldest unprotected unit is evicted" '[ ! -d "$TOOLS_CACHE_ROOT/units/u1" ]'
check "over-budget: eviction stops once under the cap" '[ -d "$TOOLS_CACHE_ROOT/units/u3" ]'
check "protected: a leased slot is kept although it is the oldest" '[ -d "$TOOLS_CACHE_ROOT/units/pool-9" ]'
check "protected: a unit modified minutes ago is kept" '[ -d "$TOOLS_CACHE_ROOT/units/fresh" ]'
check "cargo: the least recently modified idle profile is removed WHOLE (never trimmed file by file)" '[ ! -e "$TOOLS_CACHE_ROOT/targets/lane1/analyze-test/debug" ]'
check "cargo: the other profile of the same target is intact, every file" '[ -f "$TOOLS_CACHE_ROOT/targets/lane1/analyze-test/release/deps/d1.rlib" ] && [ -d "$TOOLS_CACHE_ROOT/targets/lane1/analyze-test/release/.fingerprint/c" ]'
check "cargo: a profile in use is kept whole although its oldest file is old (no file-level eviction)" '[ "$(ls "$TOOLS_CACHE_ROOT/targets/lane2/t/debug/deps" | wc -l)" = 4 ] && [ -d "$TOOLS_CACHE_ROOT/targets/lane2/t/debug/.fingerprint" ]'
check "cargo: a worktree that holds a machine slot is never touched" '[ "$(ls "$TOOLS_CACHE_ROOT/targets/lane3/t/debug/deps" | wc -l)" = 3 ] && grep -q "protected (holds a machine slot): lane3" <<<"$out"'
check "cargo: a leased slot is never touched and reported protected" '[ "$(ls "$TOOLS_CACHE_ROOT/targets/pool-8/t/debug/deps" | wc -l)" = 3 ] && grep -q "protected (leased pool slot): pool-8" <<<"$out"'
check "cargo: a permanent worktree is never touched and reported protected" '[ "$(ls "$TOOLS_CACHE_ROOT/targets/perm-wt/t/debug/deps" | wc -l)" = 3 ] && grep -q "protected (permanent worktree): perm-wt" <<<"$out"'
check "cargo: an idle owner with no profile left is removed whole" '[ ! -e "$TOOLS_CACHE_ROOT/targets/lane4" ]'
check "cargo: a worktree own target loses an idle profile whole, keeps the fresh one with its old file" '[ ! -e "$WORKTREE_ROOT/lane-a/tools/analyze/target/debug" ] && [ -f "$WORKTREE_ROOT/lane-a/tools/analyze/target/fresh/deps/d1.rlib" ]'
check "cargo: a permanent worktree own target is never touched" '[ "$(ls "$WORKTREE_ROOT/perm-wt/tools/analyze/target/debug/deps" | wc -l)" = 3 ]'
check "cargo dir: an idle owner's profile over the cap is removed whole" '[ ! -e "$TOOLS_CACHE_ROOT/cargo/codex-topic/debug" ]'
check "cargo dir: an owner named after a leased slot is never touched and reported" '[ "$(ls "$TOOLS_CACHE_ROOT/cargo/pool-8-topic/debug/deps" | wc -l)" = 3 ] && grep -q "protected (named after leased pool slot pool-8): pool-8-topic" <<<"$out"'
check "cargo dir: a profile modified a minute ago is kept whole" '[ "$(ls "$TOOLS_CACHE_ROOT/cargo/codex-live/debug/deps" | wc -l)" = 3 ]'
check "compiler slot: an idle unleased pool-c target loses its profile whole" '[ ! -e "$WORKTREE_ROOT/pool-c8/tools/dmb/target/debug" ]'
check "compiler slot: a leased pool-c target is never touched" '[ "$(ls "$WORKTREE_ROOT/pool-c9/tools/dmb/target/debug/deps" | wc -l)" = 3 ]'
check "cargo: no tombstone is left behind" '[ -z "$(find "$TOOLS_CACHE_ROOT/targets" "$WORKTREE_ROOT" -name ".evicting-*" 2>/dev/null)" ]'
check "glob table: matching files go oldest first down to the cap (one directory per image)" '[ ! -f "$TOOLS_CACHE_ROOT/bins/img1/seg.seg" ] && [ ! -f "$TOOLS_CACHE_ROOT/bins/img3/persist-3.bin" ] && [ -f "$TOOLS_CACHE_ROOT/bins/img1/persist-1.bin" ] && [ -f "$TOOLS_CACHE_ROOT/bins/img2/persist-2.bin" ]'
check "glob table: a file the glob does not name stays, however old" '[ -f "$TOOLS_CACHE_ROOT/bins/img1/notes.txt" ]'
check "reserved slot: an unleased pool-c2 keeps its own cargo target and its cargo-targets directory" '[ -d "$WORKTREE_ROOT/pool-c2/tools/analyze/target/dev-fast/deps" ] && [ -d "$TOOLS_CACHE_ROOT/targets/pool-c2/dmb/debug/deps" ]'
check "cargo: a cargo 1.100 profile (.cargo-lock, no .fingerprint) is a unit and goes whole" '[ ! -d "$TOOLS_CACHE_ROOT/targets/lane6/t/release" ]'
check "files-lru: the oldest file goes, the newest is kept" '[ ! -f "$TOOLS_CACHE_ROOT/logs/f3.dat" ] && [ -f "$TOOLS_CACHE_ROOT/logs/f1.dat" ]'
check "unknown directory that is not clearly a cache is reported, not removed" '[ -d "$TOOLS_CACHE_ROOT/mystery" ] && grep -q "not clearly a cache" <<<"$out"'
check "unknown directory that is clearly a cache (dmb-*) is removed when idle" '[ ! -d "$TOOLS_CACHE_ROOT/dmb-probe-old" ]'
check "coordination state (train queue, lane-pool self) is never touched, even if the manifest does not name it" '[ -f "$TOOLS_CACHE_ROOT/train/queue/q1.q" ] && [ -f "$TOOLS_CACHE_ROOT/lane-pool/self/x" ]'
check "unknown directory with a CACHEDIR.TAG (a stray build target) is removed when idle" '[ ! -d "$TOOLS_CACHE_ROOT/stray-target" ]'
check "unknown stray file is removed when idle" '[ ! -f "$TOOLS_CACHE_ROOT/stray.log" ]'
check "unknown but busy directory is kept" '[ -d "$TOOLS_CACHE_ROOT/mystery-busy" ]'
check "state table is never evicted" '[ -f "$TOOLS_CACHE_ROOT/slots/owner" ]'
check "worktree growth: the file past the age cap goes" '[ ! -f "$WORKTREE_ROOT/lane-a/data/test-runs/old.log" ]'
check "worktree growth: capped to 1 MB, the file in use stays" '[ -f "$WORKTREE_ROOT/lane-a/data/test-runs/new.log" ] && [ ! -f "$WORKTREE_ROOT/lane-a/data/test-runs/mid.log" ]'
check "tracked: a committed file past the age and size caps is never deleted, and git sees no deletion" '[ -f "$WORKTREE_ROOT/lane-a/data/test-runs/tracked.log" ] && [ -z "$(git -C "$WORKTREE_ROOT/lane-a" status --porcelain | grep "^ D")" ]'
check "the report names the tables and the free space" 'grep -q "units " <<<"$out" && grep -q "free now" <<<"$out"'

# an excluded worktree is never touched
mkdir -p "$WORKTREE_ROOT/lane-x/data/test-runs"; git init -q "$WORKTREE_ROOT/lane-x"
mk "$WORKTREE_ROOT/lane-x/data/test-runs/old.log" 1048576 "10 days ago"
DISK_EXCLUDE_WT="lane-x" bash tools/disk_budget.sh enforce --force >/dev/null 2>&1
check "DISK_EXCLUDE_WT: an excluded worktree is left alone" '[ -f "$WORKTREE_ROOT/lane-x/data/test-runs/old.log" ]'

# the user's test-server folder is never an ordinary worktree: its growth dir is left alone with no DISK_EXCLUDE_WT, no manifest row, no live server
mkdir -p "$WORKTREE_ROOT/test-server/data/test-runs"; git init -q "$WORKTREE_ROOT/test-server"
mk "$WORKTREE_ROOT/test-server/data/test-runs/old.log" 1048576 "10 days ago"
mkdir -p "$WORKTREE_ROOT/test-server/tools/analyze/target"; cprofile "$WORKTREE_ROOT/test-server/tools/analyze/target/debug" "9 days ago" 3
bash tools/disk_budget.sh enforce --force >/dev/null 2>&1
check "test-server: its growth dir and cargo target are never trimmed" '[ -f "$WORKTREE_ROOT/test-server/data/test-runs/old.log" ] && [ "$(ls "$WORKTREE_ROOT/test-server/tools/analyze/target/debug/deps" | wc -l)" = 3 ]'

# one process listing of the running game servers per run, however many worktrees and units there are (it is a powershell start each time)
: >"$T/live.count"
LIVE_WORLD_CMD='echo x >>"'"$T"'/live.count"; echo "dd.exe -cd z:/none"' bash tools/disk_budget.sh enforce --force >/dev/null 2>&1
check "the running-world listing is read once per run" '[ "$(wc -l <"$T/live.count")" -eq 1 ]'

# whole-cache total cap: with a total of 0 every unit not in use is squeezed out, oldest first
sed -i 's/^total_gb = 60/total_gb = 0/' "$T/m.toml"
unit "$TOOLS_CACHE_ROOT/small/s1" "3 days ago"; unit "$TOOLS_CACHE_ROOT/small/s2" "2 days ago"; unit "$TOOLS_CACHE_ROOT/hot/h1" "3 days ago"
bash tools/disk_budget.sh enforce --force >/dev/null 2>&1
check "total cap: the cache is squeezed below its tables' own caps" '[ ! -d "$TOOLS_CACHE_ROOT/small/s1" ] && [ ! -d "$TOOLS_CACHE_ROOT/small/s2" ]'
check "total cap: a table marked squeeze = no keeps to its own cap and is not squeezed" '[ -d "$TOOLS_CACHE_ROOT/hot/h1" ]'
sed -i 's/^total_gb = 0/total_gb = 60/' "$T/m.toml"

# the disk floor
DISK_FREE_GB=10 bash tools/disk_budget.sh gate lease --sync --throttle 60 >"$T/gate.out" 2>&1; rc=$?
check "floor: gate refuses (exit 4) below the floor with a clear message" '[ "$rc" = 4 ] && grep -q "REFUSED lease: only 10 GB free" "$T/gate.out"'
DISK_FREE_GB=80 bash tools/disk_budget.sh gate lease --sync --throttle 60 >/dev/null 2>&1; rc=$?
check "floor: gate passes above the floor" '[ "$rc" = 0 ]'
tout="$(DISK_FREE_GB=60 DISK_TARGET_GB=80 bash tools/disk_budget.sh enforce --dry-run 2>&1)"
check "target: under the free-space target the housekeeping runs aggressive (above the floor)" 'grep -q "under the target of 80 GB: aggressive" <<<"$tout" && grep -q "scale 50%" <<<"$tout"'
tout="$(DISK_FREE_GB=90 DISK_TARGET_GB=80 bash tools/disk_budget.sh enforce --dry-run 2>&1)"
check "target: above it the housekeeping stays normal" '! grep -q "under the target" <<<"$tout" && grep -q "scale 100%" <<<"$tout"'
DISK_FREE_GB=10 DISK_FLOOR_GB=5 bash tools/disk_budget.sh gate lease --sync --throttle 60 >/dev/null 2>&1; rc=$?
check "floor: DISK_FLOOR_GB lowers it" '[ "$rc" = 0 ]'

# a profile whose .cargo-lock a running cargo holds is refused via flock, where the platform has it (Windows refuses the rename of an open one)
if command -v flock >/dev/null 2>&1; then
	cprofile "$TOOLS_CACHE_ROOT/targets/lane5/t/debug" "6 days ago" 3; : >"$TOOLS_CACHE_ROOT/targets/lane5/t/debug/.cargo-lock"; touch -d "6 days ago" "$TOOLS_CACHE_ROOT/targets/lane5/t/debug"
	( flock -n 9 && sleep 6 ) 9>"$TOOLS_CACHE_ROOT/targets/lane5/t/debug/.cargo-lock" & holder=$!
	sleep 1; bash tools/disk_budget.sh enforce --force >/dev/null 2>&1; wait "$holder"
	check "cargo: a profile whose .cargo-lock a running cargo holds is never touched" '[ "$(ls "$TOOLS_CACHE_ROOT/targets/lane5/t/debug/deps" | wc -l)" = 3 ]'
fi

# the gate fails ONLY on a real floor breach: every other failure is a warning and exit 0
mkdir "$TOOLS_CACHE_ROOT/disk-budget/enforce.lock" 2>/dev/null || { mkdir -p "$TOOLS_CACHE_ROOT/disk-budget"; mkdir "$TOOLS_CACHE_ROOT/disk-budget/enforce.lock"; }
rm -f "$TOOLS_CACHE_ROOT/disk-budget/enforce.stamp"
DISK_FREE_GB=80 bash tools/disk_budget.sh gate lease --sync --throttle 60 >/dev/null 2>&1; rc=$?
check "gate: a busy enforce lock above the floor is not a refusal" '[ "$rc" = 0 ]'
DISK_FREE_GB=10 bash tools/disk_budget.sh gate lease --sync >"$T/gate2.out" 2>&1; rc=$?
check "gate: below the floor with enforce unable to run it still refuses, naming the free GB and the floor" '[ "$rc" = 4 ] && grep -q "REFUSED lease: only 10 GB free .*floor 50 GB" "$T/gate2.out"'
rmdir "$TOOLS_CACHE_ROOT/disk-budget/enforce.lock"
DISK_MANIFEST="$T/nonexistent.toml" DISK_FREE_GB=80 bash tools/disk_budget.sh gate lease --sync >"$T/gate3.out" 2>&1; rc=$?
check "gate: a missing manifest is a warning, exit 0, no REFUSED" '[ "$rc" = 0 ] && ! grep -q REFUSED "$T/gate3.out" && grep -q WARNING "$T/gate3.out"'
env -u DISK_FREE_GB TOOLS_CACHE_ROOT="$T/no/such/cache" DISK_STATE="$T/gstate" bash tools/disk_budget.sh gate lease --sync >"$T/gate4.out" 2>&1; rc=$?
check "gate: free space that cannot be read is a warning, exit 0, no REFUSED" '[ "$rc" = 0 ] && ! grep -q REFUSED "$T/gate4.out" && grep -q "cannot read the free space" "$T/gate4.out"'

# a table over its cap because its units are protected says so, with the protected size
cat >>"$T/m.toml" <<'TOML'
[cache.held]
policy = children-lru
cap_mb = 1
protect = leased-slot
TOML
unit "$TOOLS_CACHE_ROOT/held/pool-h1" "5 days ago"; unit "$TOOLS_CACHE_ROOT/held/pool-h2" "6 days ago"
: >"$TOOLS_CACHE_ROOT/lane-pool/pool-h1.lease"; : >"$TOOLS_CACHE_ROOT/lane-pool/pool-h2.lease"
out="$(bash tools/disk_budget.sh enforce --force 2>&1)"
check "over cap: a table held over its cap by leased slots is reported with the protected size" 'grep -q "OVER CAP held: 2 MB against 1 MB; protected .*: 2 MB in 2 unit" <<<"$out" && [ -d "$TOOLS_CACHE_ROOT/held/pool-h1" ]'
# status measures fresh: a stale index must not show an old size
mk "$TOOLS_CACHE_ROOT/units/grow.dat" 5242880 "1 minute ago"
st="$(bash tools/disk_budget.sh status 2>&1)"
check "status: sizes are measured now, not read from the index" 'grep -Eq "^  units +([5-9]|[1-9][0-9]) MB" <<<"$st"'
# A target a live build writes (dmb-dev, 2026-12-09: a lane's private compiler target was emptied mid-build): its cargo slot's owner names it
# as target=, and nothing under it is evicted, whatever its mtimes (one large crate compiles for 10 minutes without touching a directory,
# longer than the 5-minute idle window under the floor), in a cargo-units table and in a children-lru one.
cat >>"$T/m.toml" <<'TOML'
[cache.devt]
policy = cargo-units
cap_mb = 1
[cache.devc]
policy = children-lru
cap_mb = 1
TOML
cprofile "$TOOLS_CACHE_ROOT/devt/0123abcd/dev-fast" "6 days ago" 3; : >"$TOOLS_CACHE_ROOT/devt/0123abcd/dev-fast/.cargo-lock"; touch -d "6 days ago" "$TOOLS_CACHE_ROOT/devt/0123abcd/dev-fast/.cargo-lock" "$TOOLS_CACHE_ROOT/devt/0123abcd/dev-fast"
cprofile "$TOOLS_CACHE_ROOT/devt/idle0000/dev-fast" "7 days ago" 3; : >"$TOOLS_CACHE_ROOT/devt/idle0000/dev-fast/.cargo-lock"; touch -d "7 days ago" "$TOOLS_CACHE_ROOT/devt/idle0000/dev-fast/.cargo-lock" "$TOOLS_CACHE_ROOT/devt/idle0000/dev-fast"
unit "$TOOLS_CACHE_ROOT/devc/building" "6 days ago"; unit "$TOOLS_CACHE_ROOT/devc/idle" "7 days ago"
mkdir -p "$TOOLS_CACHE_ROOT/slots/cargo/slot.2"
printf 'kind=bash\npid=1\nworktree=E:/projects/dq-wt/somewhere\ntarget=%s\n' "$TOOLS_CACHE_ROOT/devt/0123abcd" >"$TOOLS_CACHE_ROOT/slots/cargo/slot.2/owner"
mkdir -p "$TOOLS_CACHE_ROOT/slots/cargo/slot.3"
printf 'kind=bash\npid=1\nworktree=E:/projects/dq-wt/elsewhere\ntarget=%s\n' "$TOOLS_CACHE_ROOT/devc/building/target" >"$TOOLS_CACHE_ROOT/slots/cargo/slot.3/owner"
out="$(bash tools/disk_budget.sh enforce --force --aggressive 2>&1)"
check "live target: a cargo profile a held cargo slot names as target= is never evicted, even under the floor" '[ "$(ls "$TOOLS_CACHE_ROOT/devt/0123abcd/dev-fast/deps" | wc -l)" = 3 ] && grep -q "protected (a live build writes it): .*devt/0123abcd/dev-fast" <<<"$out"'
check "live target: an idle target beside it still goes whole" '[ ! -e "$TOOLS_CACHE_ROOT/devt/idle0000/dev-fast" ]'
check "live target: a children-lru unit that holds a live target is kept" '[ -f "$TOOLS_CACHE_ROOT/devc/building/blob" ] && [ ! -e "$TOOLS_CACHE_ROOT/devc/idle" ]'
rm -rf "$TOOLS_CACHE_ROOT/slots/cargo/slot.2" "$TOOLS_CACHE_ROOT/slots/cargo/slot.3"

# A directory unit with a file a running process holds open: Windows refuses its rename, and the unit must be kept WHOLE. `rm -rf` deletes
# the open file too (delete-pending), so the old "delete, then see whether it is still there" check reported "kept (in use)" over an empty
# directory. Only where the platform refuses the rename of a directory with an open file (Windows; probed here).
probe="$T/probe"; mkdir -p "$probe/d"; : >"$probe/d/f"
( exec 9<"$probe/d/f"; sleep 3 ) & holder=$!; sleep 1
if mv "$probe/d" "$probe/e" 2>/dev/null; then refuses=0; else refuses=1; fi
wait "$holder"
if [ "$refuses" = 1 ]; then
	cat >>"$T/m.toml" <<'TOML'
[cache.openu]
policy = children-lru
cap_mb = 1
TOML
	unit "$TOOLS_CACHE_ROOT/openu/old" "7 days ago"; mk "$TOOLS_CACHE_ROOT/openu/old/big" 104857600 "7 days ago"; mk "$TOOLS_CACHE_ROOT/openu/old/held" 10 "7 days ago"
	touch -d "7 days ago" "$TOOLS_CACHE_ROOT/openu/old"
	unit "$TOOLS_CACHE_ROOT/openu/small" "8 days ago"; mk "$TOOLS_CACHE_ROOT/openu/small/held" 10 "8 days ago"; touch -d "8 days ago" "$TOOLS_CACHE_ROOT/openu/small"
	# held until the enforce has finished (a full pass over this manifest takes longer than any fixed sleep)
	( exec 8<"$TOOLS_CACHE_ROOT/openu/old/held" 9<"$TOOLS_CACHE_ROOT/openu/small/held"; until [ -f "$T/release-held" ]; do sleep 0.2; done ) & holder=$!; sleep 1
	out="$(bash tools/disk_budget.sh enforce --force 2>&1)"
	: >"$T/release-held"; wait "$holder"
	check "open file: a big directory unit a process holds a file open in is kept whole, every file" '[ -f "$TOOLS_CACHE_ROOT/openu/old/blob" ] && [ -f "$TOOLS_CACHE_ROOT/openu/old/big" ] && grep -q "kept (in use): .*openu/old" <<<"$out"'
	check "open file: a small directory unit is kept whole too" '[ -f "$TOOLS_CACHE_ROOT/openu/small/blob" ]'
	rm -rf "$TOOLS_CACHE_ROOT/openu"
fi

# an old checkout runs origin/master's script and manifest: its own manifest does not name a directory the newer one does, and must not
# remove it as unknown (2026-12-09: an old copy removed dmb-build-src and emptied dmb-build)
D="$T/deleg"; mkdir -p "$D"
git init -q --bare -b master "$D/o.git" && git clone -q "$D/o.git" "$D/new" 2>/dev/null
mkdir -p "$D/new/tools/lib" "$D/new/tools/ci"
cp tools/disk_budget.sh tools/run_below_normal.sh "$D/new/tools/"; cp tools/lib/lockfile.sh tools/lib/detach_process.sh tools/lib/detach_run.sh "$D/new/tools/lib/"
printf '[settings]\ntotal_gb = 60\nfloor_gb = 50\nmin_idle_min = 0\nindex_ttl_min = 0\n[cache.disk-budget]\npolicy = state\n[cache.dmb-keep]\npolicy = children-lru\ncap_mb = 100\n' >"$D/new/tools/ci/disk_budget.toml"
git -C "$D/new" add -A && git -C "$D/new" -c user.email=t@t -c user.name=t commit -q -m new && git -C "$D/new" push -q origin master 2>/dev/null
git clone -q "$D/o.git" "$D/old" 2>/dev/null
printf '[settings]\ntotal_gb = 60\nfloor_gb = 50\nmin_idle_min = 0\nindex_ttl_min = 0\n[cache.disk-budget]\npolicy = state\n' >"$D/old/tools/ci/disk_budget.toml"   # the old manifest: no dmb-keep
mkdir -p "$D/cache/dmb-keep/x" "$D/cache/dmb-old-probe"; echo k >"$D/cache/dmb-keep/x/f"; echo p >"$D/cache/dmb-old-probe/f"
touch -d "3 days ago" "$D/cache/dmb-keep/x/f" "$D/cache/dmb-keep/x" "$D/cache/dmb-keep" "$D/cache/dmb-old-probe/f" "$D/cache/dmb-old-probe"
out="$(env -u DISK_MANIFEST TOOLS_CACHE_ROOT="$D/cache" WORKTREE_ROOT="$D/wt" bash "$D/old/tools/disk_budget.sh" enforce --force 2>&1)"
check "an old checkout's copy runs origin/master's script and manifest" 'grep -q "running origin/master" <<<"$out"'
check "a directory only the newer manifest names is not removed as unknown" '[ -f "$D/cache/dmb-keep/x/f" ] && ! grep -q "unknown .*dmb-keep" <<<"$out"'
check "an unknown cache directory is still removed (the delegated run did enforce)" '[ ! -e "$D/cache/dmb-old-probe" ]'
out2="$(env -u DISK_MANIFEST TOOLS_CACHE_ROOT="$D/cache" WORKTREE_ROOT="$D/wt" bash "$D/new/tools/disk_budget.sh" status 2>&1)"
check "a checkout at origin/master runs its own copy" '! grep -q "running origin/master" <<<"$out2"'

# the real manifest parses
DISK_MANIFEST="$PWD/tools/ci/disk_budget.toml" TOOLS_CACHE_ROOT="$T/empty" bash tools/disk_budget.sh status >/dev/null 2>&1; rc=$?
check "the real manifest parses" '[ "$rc" = 0 ]'
if [ "$fail" = 0 ]; then echo "test_disk_budget: ok"; else echo "test_disk_budget: FAILED"; fi
exit "$fail"
