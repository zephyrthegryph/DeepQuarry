#!/usr/bin/env bash
# Run a list of unit tests on DreamDaemon and on bworld and compare the outcomes per test.
#   bash runtime/tools/test_match.sh <list-file> [--golden data/test-runs/X.json] [--out data/test-match/<name>]
# <list-file> holds one test path per line (/datum/unit_test/x). The DreamDaemon side is one `tools/focused_test.sh --force` run of
# the list (its data/test-runs/*.json record), unless --golden names an existing record of the same list. The bworld side is one
# capped world (explore, BWORLD_TIMEOUT 540 s, `timeout 580`) booted from an image of the test .dmb that run compiled, with the
# world params `test-focus=<list>&unit-tests-file=<out>/bworld.json`. The report (stdout and <out>/report.txt) lists per test:
# matched (same status), differing (both ran, statuses differ, with each side's first failure line), not run (no row on a side).
# Run from the worktree root. Needs runtime/target-lane/lane/examples/{explore,mkimg}.exe (cargo build --profile lane -p
# rustydream-bworld --examples with CARGO_TARGET_DIR=runtime/target-lane). The census of the bworld run is in <out>/bworld.log.
set -euo pipefail
list=""; golden=""; out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --golden) golden="$2"; shift 2 ;;
    --out) out="$2"; shift 2 ;;
    *) list="$1"; shift ;;
  esac
done
[ -n "$list" ] && [ -f "$list" ] || { echo "usage: test_match.sh <list-file> [--golden X.json] [--out dir]" >&2; exit 2; }
name="$(basename "$list" .txt)"
out="${out:-data/test-match/$name}"
mkdir -p "$out"
ex="runtime/target-lane/lane/examples"
if [ -z "$golden" ]; then
  # shellcheck disable=SC2046
  bash tools/focused_test.sh --force $(grep -v '^\s*$' "$list" | tr '\n' ' ') > "$out/dd.log" 2>&1 || true
  golden="$(sed -n 's/.*(json: \(data\/test-runs\/[^)]*\.json\)).*/\1/p' "$out/dd.log" | tail -n 1)"
  [ -n "$golden" ] || golden="$(sed -n 's/.*(saved \(data\/test-runs\/[^)]*\.json\)).*/\1/p' "$out/dd.log" | tail -n 1)"
  [ -n "$golden" ] && [ -f "$golden" ] || { echo "test_match: no DreamDaemon record in $out/dd.log" >&2; tail -5 "$out/dd.log" >&2; exit 3; }
fi
echo "test_match: DreamDaemon record $golden"
BWORLD_RSC="$(pwd -W 2>/dev/null || pwd)/fluffstation.test.rsc" "$ex/mkimg.exe" fluffstation.test.dmb "$out/game.img" > /dev/null
rm -f "$out/bworld.json"
BVM_ERR_TRACE=1 BWORLD_MAX_TICK="${BWORLD_MAX_TICK:-60000}" BWORLD_RSC="$(pwd -W 2>/dev/null || pwd)/fluffstation.test.rsc" BWORLD_TIMEOUT=540 \
  BWORLD_PARAMS="test-focus=$list&unit-tests-file=$out/bworld.json&staleness=bounded" \
  timeout 580 "$ex/explore.exe" "$out/game.img" > "$out/bworld.out" 2> "$out/bworld.log" || true
rm -f "$out/game.img"
python3 - "$list" "$golden" "$out/bworld.json" "$out/report.txt" <<'PY'
import json, sys
lst, gold, ours, report = sys.argv[1:5]
tests = [l.strip() for l in open(lst) if l.strip()]
def rows(p):
    try:
        d = json.load(open(p))
    except Exception:
        return {}
    return d.get('tests', d) if isinstance(d, dict) else {}
dd, bw = rows(gold), rows(ours)
name = {0: 'pass', 1: 'fail', 2: 'skip'}
def first(r):
    m = (r.get('message') or '').strip().splitlines()
    return m[0].strip()[:200] if m else ''
lines, counts = [], {'matched': 0, 'differing': 0, 'not run': 0}
for t in tests:
    a, b = dd.get(t), bw.get(t)
    if a is None or b is None:
        kind = 'not run'
        detail = f"DreamDaemon {'-' if a is None else name.get(a.get('status'), a.get('status'))}, bworld {'-' if b is None else name.get(b.get('status'), b.get('status'))}"
    elif a.get('status') == b.get('status'):
        kind, detail = 'matched', name.get(a.get('status'), a.get('status'))
    else:
        kind = 'differing'
        detail = f"DreamDaemon {name.get(a.get('status'))} [{first(a)}] / bworld {name.get(b.get('status'))} [{first(b)}]"
    counts[kind] += 1
    lines.append(f"{kind:9} {t.split('/')[-1]}: {detail}")
head = f"matched {counts['matched']}, differing {counts['differing']}, not run {counts['not run']} (of {len(tests)})"
open(report, 'w').write(head + '\n' + '\n'.join(lines) + '\n')
print(head)
print('\n'.join(l for l in lines if not l.startswith('matched')))
PY
