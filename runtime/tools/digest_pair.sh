#!/usr/bin/env bash
# Paired on/off boot (runtime/docs/replacements.md): boot one image twice, replacements off (BWORLD_REPLACE=0) and on (the
# default selection or $REPLACE), each with BWORLD_STATE_DIGEST, and compare the digests taken at the end of each system's init
# and at the ticks listed. Prints per digest point both hashes, and at the first difference the object line and the variables
# that differ with both values.
#   bash runtime/tools/digest_pair.sh <explore.exe> <image> <out-dir> [ticks=] [params=]
# Each boot runs under its own test-world machine slot and `timeout 580` (the 10-minute run cap). Run from the worktree root.
set -euo pipefail
ex="$1"; img="$2"; out="$3"; ticks="${4:-}"; params="${5:-}"
mkdir -p "$out"
one() { # side replace-selection
  local side="$1" sel="$2"
  rm -rf "$out/$side"; mkdir -p "$out/$side"
  local t0; t0=$(date +%s)
  BWORLD_REPLACE="$sel" BWORLD_STATE_DIGEST="$out/$side" BWORLD_STATE_DIGEST_TICKS="$ticks" BWORLD_TIMEOUT=560 \
    BWORLD_PARAMS="$params" ${BWORLD_MAX_TICK:+BWORLD_MAX_TICK=$BWORLD_MAX_TICK} \
    bash tools/machine_slots.sh run test_world --label "digest $side" -- \
    timeout 580 "$ex" "$img" > "$out/$side.out" 2> "$out/$side.log" || true
  echo $(( $(date +%s) - t0 )) > "$out/$side.wall"
}
one off 0 &
pa=$!
one on "${REPLACE:-all}" &
pb=$!
wait "$pa" "$pb"
python3 - "$out" <<'PY'
import os, re, sys
out = sys.argv[1]
def points(side):
    d = os.path.join(out, side)
    return sorted(f for f in os.listdir(d) if f.endswith('.txt'))
off, on = points('off'), points('on')
print(f'digest points: off {len(off)}, on {len(on)}; wall off {open(out+"/off.wall").read().strip()} s, on {open(out+"/on.wall").read().strip()} s')
for side in ('off', 'on'):
    for l in open(os.path.join(out, side + '.log'), errors='replace'):
        if 'replacements' in l and 'done in' in l or l.startswith('[boot-image] replacement ') or 'replace: ' in l:
            print(f'  {side}: {l.rstrip()}')
first = None
for a, b in zip(off, on):
    ta = open(os.path.join(out, 'off', a), errors='replace').read()
    tb = open(os.path.join(out, 'on', b), errors='replace').read()
    same = ta == tb and a == b
    print(f'  {a:<48} {"equal" if same else "DIFFERENT"} ({len(ta.splitlines())} lines)')
    if not same and first is None:
        first = (a, b, ta.splitlines(), tb.splitlines())
if len(off) != len(on):
    print(f'  point count differs: off {off[len(on):]} on {on[len(off):]}')
if first:
    a, b, la, lb = first
    print(f'first difference: {a} / {b}')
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
print('all digest points equal')
PY
