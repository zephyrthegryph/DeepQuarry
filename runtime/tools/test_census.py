#!/usr/bin/env python3
"""The whole-tier test census: every normal-tier unit test on DreamDaemon and on bworld, in consecutive capped worlds.

    python3 runtime/tools/test_census.py inventory <inventory.json> --out DIR
    python3 runtime/tools/test_census.py dd   --out DIR [--chunk N] [--runs K]
    python3 runtime/tools/test_census.py bw   --out DIR --image game.img [--worlds K] [--world-cap S] [--test-limit S] [--chunk N]
    python3 runtime/tools/test_census.py forget --out DIR [--label why]   # rerun the differing tests with a newer binary
    python3 runtime/tools/test_census.py report --out DIR

Run from the worktree root. State lives in DIR (data/test-census/<name> by convention):

- `inventory.txt`: the normal tier in the harness's own order, from the `test-inventory-file` world param (unit_test.dm writes the
  eligible list after the tier filter and the priority sort; any runtime that boots the test .dmb can issue it).
- `dd.json` / `bw.json`: one row per test and side, `{status, message, runtime_errors, source}`. `source` is `json` (the world's
  results file), `log` (the world was stopped before it wrote the file: status read from its `PASS`/`FAIL`/`SKIPPED` log lines) or
  `timeout` (the test ran past `--test-limit` seconds of real time, or was in progress at two world caps; it is not run again).
- `census.tsv`: test, DreamDaemon, bworld, kind, first failing line, cause group. `report` rewrites it and prints the table.

`dd` runs the next `--chunk` tests without a DreamDaemon row through `tools/focused_test.sh --force --no-split-slow` (its own 10-minute
cap and guard), `--runs` times. A record already on disk can be merged first with `dd --merge data/test-runs/X.json`.
`bw` runs the next `--chunk` tests without a bworld row in one capped `explore` world (`BWORLD_TIMEOUT=--world-cap`, killed by its own
pid at the cap + 30 s), `--worlds` times. A watcher tails the world's runtime.log; a test running longer than `--test-limit` seconds kills
the world, is recorded as `timeout`, and the next world continues after it.
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time

# Windows' CreateProcess finds System32\bash.exe (WSL) before PATH: name the bash this script was started from.
BASH = shutil.which('bash') or 'bash'
STATUS = {0: 'pass', 1: 'fail', 2: 'skip'}
GROUP_RE = re.compile(r'::group::\((\d+)/(\d+)\) (/datum/unit_test/\S+)')
ANSI_RE = re.compile(r'\x1b\[[0-9;]*m')


def digest(path):
    """A short content hash of a file (which .dmb or image a world ran), or None."""
    try:
        h = hashlib.md5()
        with open(path, 'rb') as f:
            for block in iter(lambda: f.read(1 << 20), b''):
                h.update(block)
        return h.hexdigest()[:12]
    except OSError:
        return None


def load(path, default):
    try:
        with open(path, encoding='utf-8') as f:
            return json.load(f)
    except (OSError, ValueError):
        return default


def save(path, data):
    tmp = path + '.tmp'
    with open(tmp, 'w', encoding='utf-8') as f:
        json.dump(data, f, indent=0, sort_keys=True)
    os.replace(tmp, path)


def inventory(out):
    with open(os.path.join(out, 'inventory.txt'), encoding='utf-8') as f:
        return [l.strip() for l in f if l.strip()]


def results_rows(path):
    d = load(path, {})
    if isinstance(d, dict) and isinstance(d.get('tests'), dict):
        d = d['tests']
    return d if isinstance(d, dict) else {}


def row_from_result(r, source):
    return {
        'status': STATUS.get(r.get('status'), str(r.get('status'))),
        'message': (r.get('message') or '')[:4000],
        'runtime_errors': [
            {k: e.get(k) for k in ('name', 'file', 'line')} for e in (r.get('runtime_errors') or [])[:8] if isinstance(e, dict)
        ],
        'source': source,
    }


def parse_log(path):
    """Per test, in run order: [test, verdict or None, message lines, runtime messages]. Verdict None = started, never finished."""
    tests, cur = [], None
    try:
        f = open(path, encoding='utf-8', errors='replace')
    except OSError:
        return tests
    with f:
        for raw in f:
            line = ANSI_RE.sub('', raw.rstrip('\n'))
            m = GROUP_RE.search(line)
            if m:
                cur = [m.group(3), None, [], []]
                tests.append(cur)
                continue
            if cur is None:
                continue
            body = line.split('] ', 1)[-1]
            body = re.sub(r'^RUNTIME: ', '', body)
            if body.startswith('PASS ' + cur[0]) and cur[1] is None:
                cur[1] = 'pass'
            elif body.startswith('::error::FAIL ' + cur[0]):
                cur[1] = 'fail'
            elif body.startswith('::error file=') and len(cur[2]) < 6:
                # `::error file=F,line=N,title=MAP: TEST::MESSAGE`: the message is what the results file holds.
                cur[2].append(body.split(cur[0] + '::', 1)[-1])
            elif body.startswith('UNIT TEST RUNTIME: ' + cur[0] + ': ') and len(cur[3]) < 8:
                cur[3].append(body[len('UNIT TEST RUNTIME: ' + cur[0] + ': '):].split(' at ')[0])
            elif body.startswith('SKIPPED') and cur[1] is None:
                cur[1] = 'skip'
            elif body.startswith('UNIT TEST TIMEOUT:') or body.startswith('UNIT TEST HANG:'):
                cur[2].append(body)
    return tests


def merge_log(rows, log, have):
    """Rows for the tests a stopped world finished (not in `have`); returns the test in progress at the stop, or None."""
    in_progress = None
    for test, verdict, msg, rts in parse_log(log):
        if test in have:
            continue
        if verdict is None:
            in_progress = test
            continue
        rows[test] = {'status': verdict, 'message': '\n'.join(msg)[:4000], 'runtime_errors': [{'name': r} for r in rts], 'source': 'log'}
    return in_progress


def pending(out, side):
    rows = load(os.path.join(out, side + '.json'), {})
    return [t for t in inventory(out) if t not in rows], rows


# ---- DreamDaemon side ---------------------------------------------------------------------------------------------------------

def cmd_dd(a):
    path = os.path.join(a.out, 'dd.json')
    if a.merge:
        rows = load(path, {})
        inv = set(inventory(a.out))
        n = 0
        for rec in a.merge:
            for t, r in results_rows(rec).items():
                if t in inv and t not in rows:
                    rows[t] = row_from_result(r, 'json')
                    n += 1
        save(path, rows)
        print(f'test_census dd: merged {n} rows from {len(a.merge)} records')
        return
    for run in range(a.runs):
        todo, rows = pending(a.out, 'dd')
        cut = load(os.path.join(a.out, 'dd_cut.json'), {})
        todo = [t for t in todo if cut.get(t, 0) < 2]
        if not todo:
            print('test_census dd: every test has a DreamDaemon row')
            return
        chunk = todo[:a.chunk]
        n = len(load(os.path.join(a.out, 'dd_runs.json'), []))
        log = os.path.join(a.out, f'dd_run{n:03}.out')
        print(f'test_census dd: run {n}: {len(chunk)} tests ({len(todo)} without a row)', flush=True)
        t0 = time.time()
        with open(log, 'w', encoding='utf-8') as f:
            p = subprocess.run([BASH, 'tools/focused_test.sh', '--force', '--no-split-slow'] + [t.replace('/datum/unit_test/', '') for t in chunk],
                               stdout=f, stderr=subprocess.STDOUT)
        text = open(log, encoding='utf-8', errors='replace').read()
        # A name focused_test.sh cannot run (a test type it does not list: an intermediate parent the harness still runs) gets an
        # `unnamed` row, counted as not run, and the chunk is tried again without it.
        unnamed = re.findall(r"(?i)no compiled /datum/unit_test type named '([^']+)'", text)
        if unnamed and 'nothing was compiled' in text:
            for u in unnamed:
                rows['/datum/unit_test/' + u] = {'status': 'unnamed', 'message': 'focused_test.sh does not name this test type',
                                                 'runtime_errors': [], 'source': 'focused_test'}
            save(path, rows)
            print(f'test_census dd: run {n}: {len(unnamed)} test name(s) focused_test.sh does not know, recorded as unnamed', flush=True)
            continue
        m = re.findall(r'\(json: (data/test-runs/[^)]*\.json)\)', text) or re.findall(r'\(saved (data/test-runs/[^)]*\.json)\)', text)
        got = results_rows(m[-1]) if m else {}
        have = set()
        for t, r in got.items():
            if t in chunk:
                rows[t] = row_from_result(r, 'json')
                have.add(t)
        stopped = None
        if len(have) < len(chunk):
            # The world was stopped (cap) before writing its results file: its runtime.log still has every finished test.
            runlog = os.path.join('data', 'logs', 'run1', 'runtime.log')
            if os.path.exists(runlog):
                keep = os.path.join(a.out, f'dd_run{n:03}.runtime.log')
                with open(runlog, 'rb') as src, open(keep, 'wb') as dst:
                    dst.write(src.read())
                stopped = merge_log(rows, keep, have)
                if stopped:
                    cut[stopped] = cut.get(stopped, 0) + 1
                    if cut[stopped] >= 2:
                        rows[stopped] = {'status': 'timeout', 'message': 'in progress at two DreamDaemon caps', 'runtime_errors': [], 'source': 'timeout'}
        save(path, rows)
        save(os.path.join(a.out, 'dd_cut.json'), cut)
        runs = load(os.path.join(a.out, 'dd_runs.json'), [])
        runs.append({'tests': len(chunk), 'rows': sum(1 for t in chunk if t in rows), 'json': m[-1] if m else None, 'exit': p.returncode,
                     'seconds': round(time.time() - t0), 'stopped_in': stopped, 'dmb': digest('fluffstation.test.dmb')})
        save(os.path.join(a.out, 'dd_runs.json'), runs)
        print(f'test_census dd: run {n}: {runs[-1]}', flush=True)


# ---- bworld side --------------------------------------------------------------------------------------------------------------

def cmd_bw(a):
    path = os.path.join(a.out, 'bw.json')
    ex = os.path.abspath(a.exe)
    for world in range(a.worlds):
        todo, rows = pending(a.out, 'bw')
        if a.only_dd:
            dd = load(os.path.join(a.out, 'dd.json'), {})
            todo = [t for t in todo if t in dd and dd[t]['status'] != 'unnamed']
        if not todo:
            print('test_census bw: every test has a bworld row')
            return
        chunk = todo[:a.chunk]
        runs = load(os.path.join(a.out, 'bw_runs.json'), [])
        n = len(runs)
        tag = f'w{n:03}'
        wdir = os.path.join(a.out, tag)
        os.makedirs(wdir, exist_ok=True)
        focus = os.path.join(wdir, 'focus.txt')
        with open(focus, 'w', encoding='utf-8') as f:
            f.write('\n'.join(chunk) + '\n')
        results = os.path.join(wdir, 'bworld.json')
        logdir = f'census/{os.path.basename(os.path.normpath(a.out))}/{tag}'
        runlog = os.path.join('data', 'logs', *logdir.split('/'), 'runtime.log')
        for p in (results, runlog):
            try:
                os.remove(p)
            except OSError:
                pass
        env = dict(os.environ)
        env.update({
            'BVM_ERR_TRACE': env.get('BVM_ERR_TRACE', '1'),
            'BWORLD_MAX_TICK': env.get('BWORLD_MAX_TICK', '600000'),
            'BWORLD_RSC': os.path.abspath('fluffstation.test.rsc'),
            'BWORLD_TIMEOUT': str(a.world_cap),
            'BWORLD_PARAMS': f'test-focus={focus}&unit-tests-file={results}&staleness=bounded&log-directory={logdir}',
        })
        print(f'test_census bw: world {tag}: {len(chunk)} tests ({len(todo)} without a row)', flush=True)
        t0 = time.time()
        with open(os.path.join(wdir, 'bworld.out'), 'w', encoding='utf-8') as fo, open(os.path.join(wdir, 'bworld.log'), 'w', encoding='utf-8') as fe:
            proc = subprocess.Popen([ex, a.image], stdout=fo, stderr=fe, env=env)
            state = {'killed': None}

            def watch():
                # Tail runtime.log: the newest ::group:: line names the test running and when it started (our clock).
                seen, started, current = 0, time.time(), None
                while proc.poll() is None:
                    time.sleep(1)
                    try:
                        with open(runlog, encoding='utf-8', errors='replace') as f:
                            f.seek(seen)
                            chunk_text = f.read()
                            seen = f.tell()
                    except OSError:
                        chunk_text = ''
                    for m in GROUP_RE.finditer(chunk_text):
                        current, started = m.group(3), time.time()
                    now = time.time()
                    if current and now - started > a.test_limit:
                        state['killed'] = ('timeout', current)
                        proc.kill()
                        return
                    if now - t0 > a.world_cap + 30:
                        state['killed'] = ('cap', current)
                        proc.kill()
                        return
            th = threading.Thread(target=watch, daemon=True)
            th.start()
            proc.wait()
            th.join(5)
        got = results_rows(results)
        have = set()
        for t, r in got.items():
            if t in chunk:
                rows[t] = row_from_result(r, 'json')
                have.add(t)
        stopped = None
        cut = load(os.path.join(a.out, 'bw_cut.json'), {})
        if len(have) < len(chunk):
            stopped = merge_log(rows, runlog, have)
            if os.path.exists(runlog):
                with open(runlog, 'rb') as src, open(os.path.join(wdir, 'runtime.log'), 'wb') as dst:
                    dst.write(src.read())
            if stopped:
                limit_hit = state['killed'] and state['killed'][0] == 'timeout'
                cut[stopped] = cut.get(stopped, 0) + 1
                if limit_hit or cut[stopped] >= 2:
                    why = f'over the {a.test_limit} s per-test limit' if limit_hit else 'in progress at two world caps'
                    rows[stopped] = {'status': 'timeout', 'message': why, 'runtime_errors': [], 'source': 'timeout'}
        save(path, rows)
        save(os.path.join(a.out, 'bw_cut.json'), cut)
        runs.append({'tests': len(chunk), 'rows': sum(1 for t in chunk if t in rows), 'exit': proc.returncode,
                     'seconds': round(time.time() - t0), 'killed': state['killed'], 'stopped_in': stopped,
                     'image': digest(a.image), 'exe': digest(ex)})
        save(os.path.join(a.out, 'bw_runs.json'), runs)
        print(f'test_census bw: world {tag}: {runs[-1]}', flush=True)
        if not os.path.exists(results) and not os.path.exists(os.path.join(wdir, 'runtime.log')):
            print('test_census bw: the world wrote neither results nor a log; stopping (see bworld.log)', flush=True)
            return


# ---- report -------------------------------------------------------------------------------------------------------------------

def first_line(r):
    for l in (r.get('message') or '').splitlines():
        l = l.strip()
        if l:
            return l[:240]
    return ''


def fold(text):
    text = re.sub(r'\[0x[0-9a-f]+\]', '[ref]', text)
    text = re.sub(r'\d+(\.\d+)?', 'N', text)
    return text[:140]


CAUSE_PATTERNS = [
    (re.compile(r'built-in (\w+) \('), lambda m: f'built-in {m.group(1)} not implemented'),
    (re.compile(r'built-in proc (\S+) is not implemented'), lambda m: f'built-in proc {m.group(1)} not implemented'),
    (re.compile(r'Cannot read /proc/\S+\.(\w+)|Cannot read /[\w/]+/(?:proc|verb)/\S+\.(\w+)'), lambda m: f'read of a proc path .{m.group(1) or m.group(2)}'),
    (re.compile(r'Cannot read /[\w/]+\.(\w+)'), lambda m: f'read of a type path .{m.group(1)}'),
    (re.compile(r'undefined proc: (\w+)'), lambda m: 'undefined proc (call by name)'),
    (re.compile(r'(\w[\w ()/]*) is not (?:implemented|supported)'), lambda m: f'{m.group(1)} not implemented'),
]


def runtime_text(r):
    """The first runtime a row reports: its runtime_errors, or a runtime quoted in its message."""
    for e in r.get('runtime_errors') or []:
        if e.get('name'):
            return str(e['name'])
    msg = r.get('message') or ''
    m = re.search(r'(?:Runtime in [^:]*: |runtime in Run\(\): |runtime in [\w ]+: )(.*?)(?:%|\(rng seed|$)', msg)
    return m.group(1) if m else ''


def cause(dd, bw):
    if bw['status'] == 'timeout':
        return 'timeout'
    rt = runtime_text(bw)
    if rt and not runtime_text(dd):
        for rx, name in CAUSE_PATTERNS:
            m = rx.search(rt)
            if m:
                return 'runtime: ' + name(m)
        return 'runtime: ' + fold(rt)
    if bw['status'] == 'pass' and dd['status'] == 'fail':
        return 'dd fails: ' + fold(first_line(dd))
    return 'assert: ' + fold(first_line(bw))


def cmd_report(a):
    inv = inventory(a.out)
    dd = load(os.path.join(a.out, 'dd.json'), {})
    bw = load(os.path.join(a.out, 'bw.json'), {})
    counts = {'matched': 0, 'differing': 0, 'timeout': 0, 'not run': 0}
    groups = {}
    lines = ['test\tdreamdaemon\tbworld\tkind\tfirst_failing_line\tcause_group']
    for t in inv:
        a_, b_ = dd.get(t), bw.get(t)
        if a_ is None or b_ is None or a_['status'] in ('timeout', 'unnamed'):
            kind, line, grp = 'not run', '', ''
        elif b_['status'] == 'timeout':
            kind, line, grp = 'timeout', '', 'timeout'
        elif a_['status'] == b_['status']:
            kind, line, grp = 'matched', '', ''
        else:
            kind = 'differing'
            line = first_line(b_) if b_['status'] != 'pass' else first_line(a_)
            grp = cause(a_, b_)
            groups.setdefault(grp, []).append(t)
        counts[kind] += 1
        lines.append('\t'.join([t, a_['status'] if a_ else '-', b_['status'] if b_ else '-', kind, line.replace('\t', ' '), grp]))
    with open(os.path.join(a.out, 'census.tsv'), 'w', encoding='utf-8') as f:
        f.write('\n'.join(lines) + '\n')
    dd_only = sum(1 for t in inv if t in dd)
    bw_only = sum(1 for t in inv if t in bw)
    print(f'inventory {len(inv)}; DreamDaemon rows {dd_only}, bworld rows {bw_only}; run (both sides) {counts["matched"] + counts["differing"] + counts["timeout"]}: '
          f'matched {counts["matched"]}, differing {counts["differing"]}, timed out {counts["timeout"]}, not run {counts["not run"]}')
    for grp, ts in sorted(groups.items(), key=lambda kv: -len(kv[1]))[:a.top]:
        print(f'{len(ts):5}  {grp}  (e.g. {ts[0].split("/datum/unit_test/")[-1]})')


def cmd_forget(a):
    """Drop the bworld rows of differing tests (timed-out ones too with `--timeouts`) so the next `bw` runs them again with a newer binary; the old rows
    go to bw_history.json."""
    dd = load(os.path.join(a.out, 'dd.json'), {})
    bw = load(os.path.join(a.out, 'bw.json'), {})
    hist = load(os.path.join(a.out, 'bw_history.json'), [])
    drop = [t for t, r in bw.items() if t in dd and r['status'] != dd[t]['status'] and (a.timeouts or r['status'] != 'timeout')]
    for t in drop:
        hist.append({'test': t, 'row': bw.pop(t), 'label': a.label})
    cut = load(os.path.join(a.out, 'bw_cut.json'), {})
    for t in drop:
        cut.pop(t, None)
    save(os.path.join(a.out, 'bw.json'), bw)
    save(os.path.join(a.out, 'bw_history.json'), hist)
    save(os.path.join(a.out, 'bw_cut.json'), cut)
    print(f'test_census forget: {len(drop)} differing or timed-out bworld rows dropped ({a.label})')


def cmd_inventory(a):
    d = load(a.inventory_json, {})
    os.makedirs(a.out, exist_ok=True)
    with open(os.path.join(a.out, 'inventory.txt'), 'w', encoding='utf-8') as f:
        f.write('\n'.join(d['eligible']) + '\n')
    print(f'test_census inventory: tier {d.get("tier")}: {len(d["eligible"])} eligible, {len(d.get("excluded", []))} excluded '
          f'(abstract/focus_only), {len(d.get("tierExcluded", []))} of another tier, {d.get("preTierCount")} test types compiled')


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest='cmd', required=True)
    p = sub.add_parser('inventory'); p.add_argument('inventory_json'); p.add_argument('--out', required=True)
    p = sub.add_parser('dd'); p.add_argument('--out', required=True); p.add_argument('--chunk', type=int, default=400)
    p.add_argument('--runs', type=int, default=1); p.add_argument('--merge', nargs='*')
    p = sub.add_parser('bw'); p.add_argument('--out', required=True); p.add_argument('--image', required=True)
    p.add_argument('--worlds', type=int, default=1); p.add_argument('--chunk', type=int, default=400)
    p.add_argument('--world-cap', type=int, default=540); p.add_argument('--test-limit', type=int, default=90)
    p.add_argument('--exe', default=os.path.join('runtime', 'target-lane', 'lane', 'examples', 'explore.exe'),
                   help='the explore binary (a copy, so cargo can rebuild the example while a world runs)')
    p.add_argument('--only-dd', action='store_true', help='run only tests that already have a DreamDaemon row')
    p = sub.add_parser('forget'); p.add_argument('--out', required=True); p.add_argument('--label', default=''); p.add_argument('--timeouts', action='store_true')
    p = sub.add_parser('report'); p.add_argument('--out', required=True); p.add_argument('--top', type=int, default=40)
    a = ap.parse_args()
    {'inventory': cmd_inventory, 'forget': cmd_forget, 'dd': cmd_dd, 'bw': cmd_bw, 'report': cmd_report}[a.cmd](a)


if __name__ == '__main__':
    main()
