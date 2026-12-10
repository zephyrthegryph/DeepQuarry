#!/usr/bin/env bash
# Paired boots: two RustyDream builds booting the same test world at the same time, N pairs, so machine load hits both alike.
#   bash runtime/tools/pair_boot.sh <tag> <examples-dir-A> <examples-dir-B> [pairs=3] [list=data/runtime-boot/focus11.txt]
# Each examples dir holds explore.exe and mkimg.exe of one build (e.g. a copy of master's runtime/target-lane/lane/examples and
# this lane's). Both boot fluffstation.test.dmb (compile it first: tools/focused_test.sh on the list) with the list's
# `test-focus` params, each under its own test-world machine slot and `timeout 580`. Per pair and side it prints the
# DM-reported system times (`System X initialized in Ns.`) for Static entries and Atoms, `Initializations complete within`,
# the wall seconds to exit, the interpreter thread's CPU seconds in Atoms and to init complete (a build that prints `cpu=` on its
# world.log lines; nan for an older one) and the tests passed; then the medians. Logs: data/runtime-pair/<tag>/.
# PAIR_ENV_A / PAIR_ENV_B: extra `NAME=value` words for one side's boot (e.g. PAIR_ENV_A=BWORLD_REPLACE=0 with the same
# examples dir on both sides compares one build with replacements off and on). PAIR_DMB_A / PAIR_DMB_B: boot that side from another
# compiled world (a .dmb with its .rsc beside it, e.g. master's test build copied aside) instead of fluffstation.test.dmb, with one
# examples dir on both sides: compares two game builds on one runtime. PAIR_SERIAL=1 boots the two sides of a pair one after the
# other (A first on odd pairs, B first on even ones) when the machine has memory for one world only. Run from the worktree root.
set -euo pipefail
tag="$1"; A="$2"; B="$3"; pairs="${4:-3}"; list="${5:-data/runtime-boot/focus11.txt}"
out="data/runtime-pair/$tag"; mkdir -p "$out"
dmb_of() { local name="PAIR_DMB_$1"; echo "${!name:-fluffstation.test.dmb}"; }
rsc_of() { local dmb; dmb="$(dmb_of "$1")"; echo "$(cd "$(dirname "$dmb")" && { pwd -W 2>/dev/null || pwd; })/$(basename "${dmb%.dmb}").rsc"; }
for side in A B; do
  ex="${!side}"
  BWORLD_RSC="$(rsc_of "$side")" "$ex/mkimg.exe" "$(dmb_of "$side")" "$out/$side.img" > /dev/null
done
one() { # side pair
  local side="$1" i="$2" ex; ex="${!side}"
  local extra_name="PAIR_ENV_$side"; local -a extra=(${!extra_name:-})
  local t0; t0=$(date +%s)
  env ${extra[@]+"${extra[@]}"} BWORLD_RSC="$(rsc_of "$side")" BWORLD_TIMEOUT=540 BWORLD_MAX_TICK=60000 \
    BWORLD_PARAMS="test-focus=$list&unit-tests-file=$out/$side$i.json&staleness=bounded" \
    bash tools/machine_slots.sh run test_world --label "pair $tag $side$i" -- \
    timeout 580 "$ex/explore.exe" "$out/$side.img" > "$out/$side$i.out" 2> "$out/$side$i.log" || true
  echo $(( $(date +%s) - t0 )) > "$out/$side$i.wall"
}
for i in $(seq 1 "$pairs"); do
  if [ "${PAIR_SERIAL:-0}" = 1 ]; then
    if [ $((i % 2)) = 1 ]; then one A "$i"; one B "$i"; else one B "$i"; one A "$i"; fi
  else
    one A "$i" & pa=$!
    one B "$i" & pb=$!
    wait "$pa" "$pb"
  fi
done
python3 - "$out" "$pairs" <<'PY'
import json, re, statistics, sys
out, pairs = sys.argv[1], int(sys.argv[2])
def row(side, i):
    text = open(f'{out}/{side}{i}.log', errors='replace').read() + open(f'{out}/{side}{i}.out', errors='replace').read()
    def sys_s(name):
        m = re.search(rf'System {re.escape(name)} initialized in ([\d.]+)s', text)
        return float(m.group(1)) if m else float('nan')
    m = re.search(r'Initializations complete within ([\d.]+) second', text)
    try:
        tests = json.load(open(f'{out}/{side}{i}.json'))
        tests = tests.get('tests', tests)
        passed = sum(1 for r in tests.values() if r.get('status') == 0)
        ran = len(tests)
    except Exception:
        passed = ran = 0
    # The interpreter thread's CPU seconds (`cpu=` on each echoed line, bworld run.rs `thread_cpu_secs`): Atoms CPU is the
    # stamp of its line less the stamp of the system line before it; init CPU the stamp of `Initializations complete`.
    cpu = [(float(c), l) for c, l in re.findall(r'cpu=([\d.]+)s t[^\]]*\] (.*)', text)]
    atoms_cpu = init_cpu = float('nan')
    prev = None
    for c, l in cpu:
        if 'Atoms initialized' in l and prev is not None:
            atoms_cpu = c - prev
        if 'initialized in' in l:
            prev = c
        if 'Initializations complete' in l:
            init_cpu = c
    return [sys_s('Static entries'), sys_s('Atoms'), float(m.group(1)) if m else float('nan'), float(open(f'{out}/{side}{i}.wall').read()), atoms_cpu, init_cpu, passed, ran]
print('| side | pair | Static entries | Atoms | Init complete | Wall to exit | Atoms CPU | Init CPU | Passed |')
print('|---|---:|---:|---:|---:|---:|---:|---:|---:|')
med = {}
for side in 'AB':
    rows = [row(side, i) for i in range(1, pairs + 1)]
    for i, r in enumerate(rows, 1):
        print(f'| {side} | {i} | {r[0]:.2f} | {r[1]:.2f} | {r[2]:.2f} | {r[3]:.1f} | {r[4]:.2f} | {r[5]:.2f} | {r[6]}/{r[7]} |')
    med[side] = [statistics.median(r[k] for r in rows) for k in range(6)]
for side in 'AB':
    m = med[side]
    print(f'| {side} | median | {m[0]:.2f} | {m[1]:.2f} | {m[2]:.2f} | {m[3]:.1f} | {m[4]:.2f} | {m[5]:.2f} | |')
PY
rm -f "$out/A.img" "$out/B.img"
