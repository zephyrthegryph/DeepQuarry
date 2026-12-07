#!/usr/bin/env bash
# Paired on/off boot (runtime/docs/replacements.md): boot one image twice, replacements off (BWORLD_REPLACE=0) and on (the
# default selection or $REPLACE), each with BWORLD_STATE_DIGEST, and compare the digests taken at the end of each system's init
# and at the ticks listed. Each side writes `index.txt` (one `NNN <hash> <label>` line per digest point); the digest text of a
# point (about 900 MB on the test world) is written only for the points in $DUMP (`BWORLD_STATE_DIGEST_DUMP`, e.g. `DUMP=7`).
# Prints per point both hashes, and at the first difference, when both texts are there, the object line and the variables
# that differ with both values (otherwise the DUMP= to rerun with).
#   [SIDE=off|on|compare|all] [DUMP=n,m] bash runtime/tools/digest_pair.sh <explore.exe> <image> <out-dir> [ticks=] [params=]
# The two boots run one after the other (both write the same data/logs files, so side by side they disturb each other's
# log counters); SIDE= runs one, so each call stays under the 10-minute cap. Each boot runs under its own test-world machine
# slot and `timeout 580`. Run from the worktree root.
set -euo pipefail
ex="$1"; img="$2"; out="$3"; ticks="${4:-}"; params="${5:-}"
side_sel="${SIDE:-all}"
mkdir -p "$out"
one() { # side replace-selection
  local side="$1" sel="$2"
  rm -rf "$out/$side"; mkdir -p "$out/$side"
  local t0; t0=$(date +%s)
  BWORLD_REPLACE="$sel" BWORLD_STATE_DIGEST="$out/$side" BWORLD_STATE_DIGEST_TICKS="$ticks" BWORLD_TIMEOUT=560 \
    BWORLD_STATE_DIGEST_DUMP="${DUMP:-}" BWORLD_PARAMS="$params" BWORLD_MAX_TICK="${BWORLD_MAX_TICK:-}" \
    bash tools/machine_slots.sh run test_world --label "digest $side" -- \
    timeout 580 "$ex" "$img" > "$out/$side.out" 2> "$out/$side.log" || true
  echo $(( $(date +%s) - t0 )) > "$out/$side.wall"
}
case "$side_sel" in
  off) one off 0 ;;
  on) one on "${REPLACE:-all}" ;;
  all) one off 0; one on "${REPLACE:-all}" ;;
  compare) ;;
  *) echo "SIDE must be off, on, compare or all" >&2; exit 2 ;;
esac
[ "$side_sel" = off ] || [ "$side_sel" = on ] && exit 0
python3 - "$out" <<'PY'
import os, sys
out = sys.argv[1]
def index(side):
    p = os.path.join(out, side, 'index.txt')
    if not os.path.exists(p):
        return []
    return [l.rstrip('\n').split(' ', 2) for l in open(p) if l.strip()]
off, on = index('off'), index('on')
if not off or not on:
    print('no digest taken: see off.log / on.log'); sys.exit(2)
def wall(side):
    p = os.path.join(out, side + '.wall')
    return open(p).read().strip() if os.path.exists(p) else '?'
print(f'digest points: off {len(off)}, on {len(on)}; wall off {wall("off")} s, on {wall("on")} s')
for side in ('off', 'on'):
    for l in open(os.path.join(out, side + '.log'), errors='replace'):
        if 'replacements' in l and 'done in' in l or l.startswith('[boot-image] replacement ') or 'replace: ' in l:
            print(f'  {side}: {l.rstrip()}')
first = None
for a, b in zip(off, on):
    same = a == b
    print(f'  {a[0]} {a[2]:<44} {a[1]} {"equal" if same else "DIFFERENT (on " + b[1] + " " + b[2] + ")"}')
    if not same and first is None:
        first = a
if len(off) != len(on):
    print(f'  point count differs: off {len(off)}, on {len(on)}')
if first is None:
    print('all digest points equal' if len(off) == len(on) else 'common digest points equal')
    sys.exit(0 if len(off) == len(on) else 1)
n = first[0]
def text(side):
    d = os.path.join(out, side)
    f = [x for x in os.listdir(d) if x.startswith(n + '_') and x.endswith('.txt')]
    return open(os.path.join(d, f[0]), errors='replace').read().splitlines() if f else None
la, lb = text('off'), text('on')
print(f'first difference: point {n} ({first[2]})')
if la is None or lb is None:
    print(f'  no text for it: rerun both sides with DUMP={int(n)}')
    sys.exit(1)
for i, (x, y) in enumerate(zip(la, lb)):
    if x != y:
        print(f'  line {i + 1}:')
        fa = x.split(' | ', 1); fb = y.split(' | ', 1)
        print(f'    off: {fa[0][:200]}')
        print(f'    on:  {fb[0][:200]}')
        if len(fa) == 2 and len(fb) == 2:
            va = dict(p.strip().split('=', 1) for p in fa[1].split(';') if '=' in p)
            vb = dict(p.strip().split('=', 1) for p in fb[1].split(';') if '=' in p)
            for k in sorted(set(va) | set(vb)):
                if va.get(k) != vb.get(k):
                    print(f'    {k}: off {va.get(k, "<none>")[:200]} | on {vb.get(k, "<none>")[:200]}')
        else:
            print(f'    off: {x[:400]}\n    on:  {y[:400]}')
        break
else:
    print(f'  one digest is longer: off {len(la)} lines, on {len(lb)} lines')
sys.exit(1)
PY
