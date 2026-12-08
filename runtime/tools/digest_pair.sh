#!/usr/bin/env bash
# Paired on/off boot (runtime/docs/replacements.md): boot one image twice, replacements off (BWORLD_REPLACE=0) and on (the
# default selection or $REPLACE), each with BWORLD_STATE_DIGEST, and compare the digests taken at the end of each system's init
# and at the ticks listed. Each side writes `index.txt` (one `NNN <hash> <label>` line per digest point); the digest text of a
# point (about 900 MB on the test world) is written only for the points in $DUMP (`BWORLD_STATE_DIGEST_DUMP`, e.g. `DUMP=7`).
# Prints per point both hashes, and at the first difference, when both texts are there, the object line and the variables
# that differ with both values (otherwise the DUMP= to rerun with).
#   [SIDE=off|on|compare|all] [DUMP=n,m] bash runtime/tools/digest_pair.sh <explore.exe> <image> <out-dir> [ticks=] [params=]
# The two boots run one after the other, each with a fresh log directory (data/logs/digest-pair, the `log-directory` param):
# boots that share log files count their writes differently. SIDE= runs one, so each call stays under the 10-minute cap. Each boot runs under its own test-world machine
# slot and `timeout 580`. Run from the worktree root. BWORLD_MAX_TICK defaults to 60000 (as pair_boot.sh): after the test run
# shuts the world down, the clock jumps to about 2^28 deciseconds, where a float tick no longer advances, and the kernel loop
# spins there until the timeout (560 s a side instead of about 100).
# OFF_REPLACE=<selection> boots the off side with that selection instead of none (isolating a new entry: every replacement
# but the new ones), and OFF_EX=<explore.exe> OFF_IMG=<image> boot it with another build (a cross-build pair: a replacement
# changed in place, old build off, new build on).
# PAIR_VAR=<name> pairs on another switch than BWORLD_REPLACE (off sets it to 0, on to $REPLACE or all): PAIR_VAR=BWORLD_AOT
# compares generated bodies off and on (runtime/docs/aot.md), with the replacements as they are by default on both sides.
set -euo pipefail
ex="$1"; img="$2"; out="$3"; ticks="${4:-}"; params="${5:-}"
side_sel="${SIDE:-all}"
mkdir -p "$out"
one() { # side replace-selection [explore image]
  local side="$1" sel="$2" exe="${3:-$ex}" image="${4:-$img}"
  rm -rf "$out/$side"; mkdir -p "$out/$side"
  # Each side starts from no log files: a second boot that finds the first one's logs counts its writes differently.
  rm -rf data/logs/digest-pair
  # Each side starts from the same persistence files (data/persistent: filth, paintings, ...): every boot rewrites them at
  # shutdown, so a side that loads what the previous boot (or any other world of this checkout) saved differs from it (a dirt
  # decal's `age` is the saved age + 1). The first side of an out dir keeps a copy; every side starts from that copy.
  if [ -d data/persistent ] && [ ! -d "$out/persistent.start" ]; then cp -r data/persistent "$out/persistent.start"; fi
  if [ -d "$out/persistent.start" ]; then rm -rf data/persistent; cp -r "$out/persistent.start" data/persistent; fi
  # The same for the world's scratch files (tmp/: the human bake cache, the preview icons): a side that finds what another
  # boot left there builds less than one that starts without it (aot-3: a cold off side against a warm on side differed by
  # 443,536 lines from the shared-cache counters on; with only the bakes reset, a second pair differed by one object id
  # from /datum/system/research on and was equal when both sides ran from the same tmp/). The first side keeps a copy (or a
  # marker that there was none); every side starts from it.
  if [ ! -e "$out/tmp.start" ]; then
    if [ -d tmp ]; then cp -r tmp "$out/tmp.start"; else touch "$out/tmp.start"; fi
  fi
  rm -rf tmp
  if [ -d "$out/tmp.start" ]; then cp -r "$out/tmp.start" tmp; fi
  local t0; t0=$(date +%s)
  env "${PAIR_VAR:-BWORLD_REPLACE}=$sel" BWORLD_STATE_DIGEST="$out/$side" BWORLD_STATE_DIGEST_TICKS="$ticks" BWORLD_TIMEOUT=560 \
    BWORLD_STATE_DIGEST_DUMP="${DUMP:-}" BWORLD_PARAMS="${params:+$params&}log-directory=digest-pair" BWORLD_MAX_TICK="${BWORLD_MAX_TICK:-60000}" \
    bash tools/machine_slots.sh run test_world --label "digest $side" -- \
    timeout 580 "$exe" "$image" > "$out/$side.out" 2> "$out/$side.log" || true
  echo $(( $(date +%s) - t0 )) > "$out/$side.wall"
}
case "$side_sel" in
  off) one off "${OFF_REPLACE:-0}" "${OFF_EX:-}" "${OFF_IMG:-}" ;;
  on) one on "${REPLACE:-all}" ;;
  all) one off "${OFF_REPLACE:-0}" "${OFF_EX:-}" "${OFF_IMG:-}"; one on "${REPLACE:-all}" ;;
  compare) ;;
  *) echo "SIDE must be off, on, compare or all" >&2; exit 2 ;;
esac
[ "$side_sel" = off ] || [ "$side_sel" = on ] && exit 0
python3 - "$out" <<'PY'
import os, re, sys, collections
out = sys.argv[1]
# Readings of the native wall clocks (rustg_time_milliseconds, rustg_unix_timestamp, the log timestamp text) are outside the
# deterministic clock: these variables differ between any two boots and are counted apart, not as differences.
CLOCK_VARS = {('/datum/log_entry', 'timestamp'), ('/datum/log_holder', 'logging_start_timestamp')}
CLOCK_VAR_NAMES = {'init_time_ms'}
# The checkout's git revisions (`/datum/getrev` reads origin/master and HEAD from the checkout at boot, and logs them): a landing
# by another lane between the two boots moves origin/master. Counted apart when the values differ only in 40-digit hashes.
SHA = re.compile(r'[0-9a-f]{40}')
# The revision log names HEAD only when it differs from origin/master, so a landing can also add or drop that line.
HEAD_LINE = re.compile(r'HEAD: [0-9a-f]{40}(\\n|\n)?')
def checkout_reading(ty, u, w):
    if ty not in ('/datum/getrev', '/datum/log_entry') or not SHA.search(u):
        return False
    norm = lambda v: SHA.sub('#', HEAD_LINE.sub('', v))
    return norm(u) == norm(w)
def digits(v):
    return re.sub(r'[0-9][0-9.e+-]*', '#', v)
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
for a, b in zip(off, on):
    print(f'  {a[0]} {a[2][:44]:<44} {a[1]} {"equal" if a == b else "hash differs (on " + b[1] + ")"}')
if len(off) != len(on):
    print(f'  point count differs: off {len(off)}, on {len(on)}')
def text(side, n):
    d = os.path.join(out, side)
    f = [x for x in os.listdir(d) if x.startswith(n + '_') and x.endswith('.txt')]
    return os.path.join(d, f[0]) if f else None
# `\ref` texts: an object's `[0x...]` number is its slot, which two runs may give out differently (garbage reclaimed at another
# moment frees slots in another order). Each dump point has `NNN_refs.txt` (slot to creation index): a ref text is named by
# the object it resolves to, and a value that differs only in ref numbers of the same objects is counted apart.
def refs(side, n):
    d = os.path.join(out, side)
    p = os.path.join(d, n + '_refs.txt')
    if not os.path.exists(p):
        return None
    return dict(l.split() for l in open(p) if l.strip())
REF = re.compile(r'\[0x([0-9a-f]+)\]')
def named(v, table):
    def one(m):
        x = int(m.group(1), 16)
        if table is not None and 0x2000000 <= x < 0x3000000:
            return '[' + table.get(format(x - 0x2000000, 'x'), 'stale ' + m.group(1)) + ']'
        return m.group(0)
    return REF.sub(one, v)
def obj_vars(line):
    head, _, rest = line.partition(' | ')
    return head, dict(p.strip().split('=', 1) for p in rest.split(';') if '=' in p)
verdict = 0
for a, b in zip(off, on):
    if a == b:
        continue
    n = a[0]
    fa, fb = text('off', n), text('on', n)
    if not fa or not fb:
        print(f'point {n}: no text; rerun both sides with DUMP={int(n)}')
        verdict = max(verdict, 1)
        continue
    clock = collections.Counter(); refnum = collections.Counter(); real = []; numeric_lists = []; lines = 0
    ra, rb = refs('off', n), refs('on', n)
    with open(fa, errors='replace') as A, open(fb, errors='replace') as B:
        for i, (x, y) in enumerate(zip(A, B)):
            lines += 1
            if x == y:
                continue
            if x.startswith('#') and y.startswith('#'):
                ha, va = obj_vars(x.rstrip('\n')); hb, vb = obj_vars(y.rstrip('\n'))
                ty = ha.split(' ')[1] if ' ' in ha else ha
                if ha != hb:
                    real.append((i + 1, ha[:120], hb[:120], '<object line>')); continue
                for k in sorted(set(va) | set(vb)):
                    u, w = va.get(k, '<none>'), vb.get(k, '<none>')
                    if u == w:
                        continue
                    if (ty, k) in CLOCK_VARS or k in CLOCK_VAR_NAMES or (ty, k) == ('/datum/log_entry', 'message') and digits(u) == digits(w):
                        clock[(ty, k)] += 1
                    elif checkout_reading(ty, u, w):
                        clock[(ty, k + ' (checkout revision)')] += 1
                    elif ra is not None and rb is not None and REF.search(u) and named(u, ra) == named(w, rb):
                        refnum[(ty, k)] += 1
                    else:
                        real.append((i + 1, ha[:80], k, f'off {u[:160]} | on {w[:160]}'))
            elif ra is not None and rb is not None and REF.search(x) and named(x, ra) == named(y, rb):
                refnum[(x.split(' ', 1)[0][:1] + ' line', '')] += 1
            elif digits(x) == digits(y):
                numeric_lists.append((i + 1, x[:70].strip()))
            else:
                real.append((i + 1, x[:200].strip(), y[:200].strip(), '<line>'))
        rest_a, rest_b = A.read(1), B.read(1)
    print(f'point {n} ({a[2][:40]}): {lines} lines compared')
    by_var = collections.defaultdict(lambda: [0, set()])
    for (ty, k), c in clock.items():
        by_var[k][0] += c; by_var[k][1].add(ty)
    for k, (c, tys) in sorted(by_var.items()):
        print(f'  clock reading {k}: {c} on {len(tys)} type(s) ({", ".join(sorted(tys)[:3])}{", ..." if len(tys) > 3 else ""})')
    for (ty, k), c in sorted(refnum.items()):
        print(f'  ref numbering (same object both sides) {ty} {k}: {c}')
    if ra is None or rb is None:
        print('  no _refs.txt on a side: ref texts are compared as text')
    for ln, head in numeric_lists:
        print(f'  line {ln}: differs only in numbers (check it is a timing table): {head}')
    if rest_a or rest_b:
        real.append((lines, 'length', '', 'one digest is longer'))
    for r in real[:20]:
        print(f'  DIFFERENT line {r[0]}: {r[1]} {r[2]} {r[3]}')
    if real:
        groups = collections.Counter((r[1].split(' ')[1] if r[3] != '<line>' and ' ' in r[1] else r[3], r[2] if r[3] != '<line>' else '') for r in real)
        for (ty, k), c in groups.most_common(40):
            print(f'  differs: {ty} {k}: {c}')
        print(f'  {len(real)} differences outside clock readings')
        verdict = max(verdict, 1)
    else:
        print('  equal except clock readings' + (' and numeric-only lines above' if numeric_lists else ''))
print('all digest points equal' if verdict == 0 and all(a == b for a, b in zip(off, on)) else
      'compared points equal except clock readings' if verdict == 0 else 'digests differ')
sys.exit(verdict)
PY
