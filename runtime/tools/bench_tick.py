#!/usr/bin/env python3
"""Idle tick benchmark of the game on both hosts, read from the game's own tick meter.

The world is the -DBENCHMARK build (the test defines plus BENCHMARK, as `tools/build/build.sh bench` compiles it) with one
tool-only probe added (runtime/tools/bench/live_objects.dm). It runs the game's `idle` scenario: after init, a pure wait of
`--seconds` real seconds with no clients, measured by the kernel's tick meter (code/tests/benchmarks/_benchmark.dm,
end_window()). The world writes data/bench/scenarios.json; this tool copies it to data/runtime-bench/<label>.json.

Run from the worktree root:
  python runtime/tools/bench_tick.py build                         derived manifest, native compile (one-shot), image for bvm
  python runtime/tools/bench_tick.py run --host dd   --label dd1   DreamDaemon, idle 120 s
  python runtime/tools/bench_tick.py run --host ours --label rd1   RustyDream (explore.exe), idle 120 s
  python runtime/tools/bench_tick.py run --host dd --live 10 --seconds 60 --label dd_live
                                                                   also log live datum/atom counts every 10 s (RTLIVE lines;
                                                                   on ours also the host's [live] counts, BWORLD_LIVE_EVERY)
  python runtime/tools/bench_tick.py run --host ours --live 30 --census 130 --seconds 90 --label rd_census
                                                                   and once, 130 s after boot, live instances by type (RTCENSUS)
  python runtime/tools/bench_tick.py table data/runtime-bench/dd1.json data/runtime-bench/rd1.json

Each run holds a test-world machine slot (tools/machine_slots.sh) and has a hard wall cap (--cap-s, 600 at most); at the cap
the tool kills the process tree it started, nothing else. Our host's world clock is not paced to real time (world time
jumps to the next wake-up), so a real-time wait covers more game ticks there: compare per tick, not per second.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
# Git Bash (PATH order), not the WSL launcher a bare "bash" can resolve to.
BASH = shutil.which('bash') or 'bash'
OUT = os.path.join(ROOT, 'data', 'runtime-bench')
DME = 'fluffstation.rtbench.dme'
DEFINES = ['CBT', 'CIBUILDING', 'CITESTING', 'DEBUG', 'BENCHMARK']
PROBE = 'runtime/tools/bench/live_objects.dm'
DD = os.environ.get('DD_EXE', 'D:/Program Files (x86)/BYOND516/bin/dd.exe')
LANE_EX = os.path.join(ROOT, 'runtime', 'target-lane', 'lane', 'examples')


def sh(cmd, **kw):
    print('+', ' '.join(cmd), flush=True)
    return subprocess.run(cmd, **kw)


def dmbc():
    if os.environ.get('DMBC_BIN'):
        return os.environ['DMBC_BIN']
    cur = open('E:/fluff-cache/dmb-bin/current').read().strip()
    return f'E:/fluff-cache/dmb-bin/v/{cur}/dmbc.exe'


def build(_a):
    if not os.path.exists('fluffstation.dme'):
        sys.exit('run from the worktree root')
    if sh([BASH, 'tools/build/build.sh', 'gen']).returncode:
        sys.exit('analyze gen failed')
    text = open('fluffstation.dme', encoding='utf-8').read()
    inc = '#include "' + PROBE.replace('/', '\\') + '"\n'
    # The probe goes last, after every game file (it only reads world state).
    text = text.replace('// END_INCLUDE', inc + '// END_INCLUDE') if '// END_INCLUDE' in text else text + inc
    open(DME, 'w', encoding='utf-8', newline='\n').write(text)
    cmd = [BASH, 'tools/machine_slots.sh', 'run', 'dm_compile', '--label', 'rtbench compile', '--',
           dmbc(), 'compile', os.path.abspath(DME), '--progress', '--no-daemon'] + [f'-D{d}' for d in DEFINES]
    if sh(cmd).returncode:
        sys.exit('compile failed')
    dmb = DME.replace('.dme', '.dmb')
    os.makedirs(OUT, exist_ok=True)
    env = dict(os.environ, BWORLD_RSC=os.path.abspath(DME.replace('.dme', '.rsc')))
    if sh([os.path.join(LANE_EX, 'mkimg.exe'), dmb, os.path.join(OUT, 'rtbench.img')], env=env, stdout=subprocess.DEVNULL).returncode:
        sys.exit('mkimg failed')
    print(f'built {dmb} and {OUT}/rtbench.img')


def kill_tree(p):
    if sys.platform == 'win32':
        subprocess.run(['taskkill', '/PID', str(p.pid), '/T', '/F'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    else:
        p.kill()


def run(a):
    os.makedirs(OUT, exist_ok=True)
    params = {'log-directory': 'ci', 'bench': 'idle', 'bench_seconds': str(a.seconds)}
    if a.live:
        params['rt_live'] = str(a.live)
    if a.census:
        params['rt_census'] = str(a.census)
    query = '&'.join(f'{k}={v}' for k, v in params.items())
    results = os.path.join(ROOT, 'data', 'bench', 'scenarios.json')
    for f in (results, os.path.join(ROOT, 'data', 'unit_tests.json')):
        try:
            os.remove(f)
        except FileNotFoundError:
            pass
    log = os.path.join(OUT, f'{a.label}.log')
    dmb = os.path.abspath(DME.replace('.dme', '.dmb'))
    if a.host == 'dd':
        world = [DD, dmb, '-trusted', '-close', '-logself', '-params', query]
        env = dict(os.environ)
        world_log = dmb.replace('.dmb', '.log')
    else:
        world = [os.path.join(LANE_EX, 'explore.exe'), os.path.join(OUT, 'rtbench.img')]
        env = dict(os.environ, BWORLD_PARAMS=query, BWORLD_RSC=dmb.replace('.dmb', '.rsc'), BWORLD_TIMEOUT=str(a.cap_s - 20))
        if a.live:
            env['BWORLD_LIVE_EVERY'] = str(a.live)
        world_log = None
    cmd = [BASH, 'tools/machine_slots.sh', 'run', 'test_world', '--label', f'rtbench {a.label}', '--'] + world
    print('+', ' '.join(cmd), f'(params {query})', flush=True)
    started = time.time()
    with open(log, 'w', encoding='utf-8') as out:
        p = subprocess.Popen(cmd, env=env, stdout=out, stderr=subprocess.STDOUT)
        done_at = None
        while p.poll() is None:
            time.sleep(1)
            if os.path.exists(results) and done_at is None:
                done_at = time.time()
            if done_at and time.time() - done_at > 15:
                print('world wrote its results but did not exit: killing the tree this tool started')
                kill_tree(p)
            if time.time() - started > a.cap_s:
                print(f'hard cap {a.cap_s} s: killing the tree this tool started')
                kill_tree(p)
        p.wait()
    if world_log and os.path.exists(world_log):
        with open(log, 'a', encoding='utf-8') as out:
            out.write(open(world_log, encoding='utf-8', errors='replace').read())
    for l in open(log, encoding='utf-8', errors='replace'):
        if 'RTLIVE' in l or 'RTCENSUS' in l:
            print(l[l.index('RT'):].rstrip())
        elif l.startswith('[live]'):
            print(l.rstrip())
    if not os.path.exists(results):
        sys.exit(f'no results after {time.time() - started:.0f} s; log: {log}')
    dest = os.path.join(OUT, f'{a.label}.json')
    shutil.copyfile(results, dest)
    print(f'{a.host}: {time.time() - started:.0f} s; results {dest}')
    table(argparse.Namespace(files=[dest], top=a.top))


def summarize(path, top):
    doc = json.load(open(path, encoding='utf-8'))
    sc = doc['scenarios']['idle']
    m = {k: v['value'] for k, v in (sc.get('metrics') or {}).items()}
    lag_ms = 1000.0 / (doc.get('world', {}).get('fps') or 10)
    tps = m.get('idle_tps') or 0
    secs = m.get('idle_seconds') or 0
    ticks = tps * secs
    row = {
        'file': os.path.basename(path), 'status': sc.get('status'), 'init_s': doc.get('init_seconds'),
        'seconds': secs, 'ticks': ticks, 'tps': tps,
        'mean_ms': (m.get('idle_tick_avg') or 0) * lag_ms / 100, 'p50_ms': (m.get('idle_tick_p50') or 0) * lag_ms / 100,
        'p99_ms': (m.get('idle_tick_p99') or 0) * lag_ms / 100, 'max_ms': (m.get('idle_tick_max') or 0) * lag_ms / 100,
        'overruns': m.get('idle_overruns'),
    }
    systems = (sc.get('details') or {}).get('idle_subsystems') or {}
    per_tick = sorted(((name, s.get('estimated_total_ms', 0) / ticks if ticks else 0, s.get('fires', 0)) for name, s in systems.items()),
                      key=lambda r: -r[1])
    row['systems'] = per_tick[:top]
    return row


def table(a):
    rows = [summarize(f, a.top) for f in a.files]
    print('\n| run | status | init s | idle s | ticks | mean ms/tick | p50 | p99 | max | overruns |')
    print('|---|---|---:|---:|---:|---:|---:|---:|---:|---:|')
    for r in rows:
        print(f"| {r['file']} | {r['status']} | {r['init_s'] or 0:.1f} | {r['seconds']:.0f} | {r['ticks']:.0f} | {r['mean_ms']:.3f} | "
              f"{r['p50_ms']:.3f} | {r['p99_ms']:.3f} | {r['max_ms']:.3f} | {r['overruns']} |")
    for r in rows:
        print(f"\n{r['file']}: top systems, ms per tick (fires)")
        for name, ms, fires in r['systems']:
            print(f'  {name:<28} {ms:8.4f}  ({fires})')


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest='cmd', required=True)
    sub.add_parser('build')
    r = sub.add_parser('run')
    r.add_argument('--host', choices=['dd', 'ours'], required=True)
    r.add_argument('--label', required=True)
    r.add_argument('--seconds', type=int, default=120)
    r.add_argument('--live', type=int, default=0, help='log live datum/atom counts every N real seconds')
    r.add_argument('--census', type=int, default=0, help='with --live: log live instances by type once, N real seconds after boot')
    r.add_argument('--cap-s', type=int, default=600)
    r.add_argument('--top', type=int, default=8)
    t = sub.add_parser('table')
    t.add_argument('files', nargs='+')
    t.add_argument('--top', type=int, default=8)
    a = ap.parse_args()
    if getattr(a, 'cap_s', 0) > 600:
        sys.exit('--cap-s is at most 600')
    {'build': build, 'run': run, 'table': table}[a.cmd](a)


if __name__ == '__main__':
    main()
