"""Report wall times for headless RustyDream unit-test runs, including aborted shards.

Pass one directory per shard, with run.out (world.log), run.log (stderr)
and results.json (unit-tests-file). Always use fresh directories.
"""
import argparse
import json
import math
from pathlib import Path
import re


def read_shard(folder):
    start = end = last = total = planned = boot_errors = None
    queue = guard_s = None
    clean = None
    capped = False
    cases = {}
    begins = {}
    measured = {}
    log_failures = set()
    with (folder / 'run.out').open(errors='replace') as stream:
        for line in stream:
            slot = re.match(r'== machine slots: test_world slot [0-9]+ of [0-9]+(?: after ([0-9]+)s)?', line)
            if slot:
                queue = int(slot[1] or 0)
            entry = re.search(r'world\.log: \[([\d.]+)s .*?\] (.*)', line)
            if not entry:
                continue
            last = float(entry[1])
            msg = entry[2]
            guard = re.search(r'GUARD COST: ([\d.]+) ms per test over (\d+) test', msg)
            if guard:
                guard_s = round(float(guard[1]) * int(guard[2]) / 1000, 3)
            if 'Unit-test suite starting:' in msg:
                start = last
                planned = int(msg.split('starting: ')[1].split()[0])
            if 'Unit-test suite: declaring the round complete.' in msg:
                end = last
            if 'Boot was not clean:' in msg:
                boot_errors = msg
            if 'Finishing the test run: writing the result markers' in msg:
                clean = '(clean)' in msg
            running = re.match(r'Running [0-9]+/[0-9]+: (/datum/unit_test/\S+)', msg)
            if running:
                begins[running[1]] = last
            match = re.search(r'(?:PASS|FAIL) (/datum/unit_test/\S+) ([\d.]+)s', msg)
            if match:
                cases[match[1]] = float(match[2])
                # The DM wall clock can move during a long test. Prefer the
                # monotonic process stamps from the first terminal event.
                if match[1] in begins:
                    measured[match[1]] = round(last - begins.pop(match[1]), 3)
                if 'FAIL ' in msg:
                    log_failures.add(match[1])
    with (folder / 'run.log').open(errors='replace') as stream:
        for line in stream:
            if '[boot-image] HARD CAP:' in line:
                capped = True
            match = re.match(r'\[boot-image\] total ([\d.]+)s', line)
            if match:
                total = float(match[1])
    result = folder / 'results.json'
    try:
        rows = json.loads(result.read_text()) if result.exists() else {}
    except json.JSONDecodeError:
        # An interrupted write is incomplete. Still report the other shards.
        rows = {}
    launch = folder / 'start'
    driver = folder.parent / (folder.name + '.time')
    start_epoch = int(launch.read_text()) if launch.exists() else None
    end_epoch = None
    if driver.exists():
        lines = driver.read_text().splitlines()
        if lines and lines[-1].isdecimal():
            end_epoch = int(lines[-1])
    wall = end_epoch - start_epoch if start_epoch is not None and end_epoch is not None else None
    complete = (end is not None and start is not None and total is not None
                and clean is not None and not capped and bool(rows))
    for name, row in rows.items():
        if 'duration_ds' in row:
            cases[name] = round(row['duration_ds'] / 10, 5)
    anomalies = {name: cases[name] for name, seconds in measured.items()
                 if abs(cases[name] - seconds) > 3600}
    cases.update(measured)
    return dict(clock_outliers=anomalies, monotonic_cases=len(measured), shard=folder.name, source=str(folder), start_epoch=start_epoch, end_epoch=end_epoch, elapsed_s=wall, complete=complete, capped=capped, clean=clean, queue_s=queue, planned=planned, boot_s=start,
                suite_s=round(end-start, 3) if complete else None,
                teardown_s=round(total-end, 3) if complete else None,
                guard_estimate_s=guard_s, total_s=total, last_log_s=last, boot_errors=boot_errors,
                reported=len(rows), passed=sum(row['status'] == 0 for row in rows.values()),
                skipped=sum(row['status'] == 2 for row in rows.values()),
                failed=sum(row['status'] == 1 for row in rows.values()) if rows else None,
                logged_failures=len(log_failures),
                timed=len(cases), slowest=sorted(((duration, name) for name, duration in cases.items()), reverse=True)[:10])


def report(runs, expected=None):
    reports = [read_shard(run) for run in runs]
    done = [r for r in reports if r['complete']]
    missing = []
    if expected is not None:
        present = [r['shard'] for r in reports]
        missing = [i for i in range(expected) if str(i) not in present]
        if len(set(present)) != len(present) or any(
                name not in {str(i) for i in range(expected)} for name in present):
            raise ValueError("expected uniquely numbered shard directories")
    spans = [r for r in reports if r['elapsed_s'] is not None]
    wall = None
    if spans and len(spans) == len(reports) and not missing:
        wall = max(r['end_epoch'] for r in spans) - min(r['start_epoch'] for r in spans)
    # A sum of concurrent process times is work, never elapsed wall time.
    # Sweep tests run once per shard with different input slices. Count
    # executions for timing and distinct identifiers for coverage.
    statuses = {}
    for item in done:
        rows = json.loads((Path(item['source']) / 'results.json').read_text())
        for name, row in rows.items():
            statuses.setdefault(name, set()).add(row['status'])
    coverage = dict(distinct=len(statuses),
                    any_failed=sum(1 in seen for seen in statuses.values()),
                    only_skipped=sum(seen == {2} for seen in statuses.values()))
    return dict(
        coverage=coverage,
        complete=not missing and len(done) == len(reports) and bool(done),
        missing=missing,
        completed=len(done), wall_s=wall,
        guard_estimate_s=(round(math.fsum(r['guard_estimate_s'] for r in done), 3)
                          if done and all(r['guard_estimate_s'] is not None for r in done) else None),
        queue_s=sum(r['queue_s'] or 0 for r in reports),
        boot_s=round(math.fsum(r['boot_s'] for r in done), 3),
        suite_s=round(math.fsum(r['suite_s'] for r in done), 3),
        teardown_s=round(math.fsum(r['teardown_s'] for r in done), 3),
        process_s=round(sum(r['total_s'] for r in done), 3),
        counts={key: sum(r[key] for r in done) for key in ('passed', 'failed', 'skipped')},
        shards=reports,
    )


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('runs', nargs='+', type=Path)
    parser.add_argument('--expected-shards', type=int)
    parser.add_argument('--separate-runs', action='store_true',
                        help='Suppress elapsed time across interrupted or independently launched runs')
    args = parser.parse_args()
    result = report(args.runs, args.expected_shards)
    if args.separate_runs:
        result['wall_s'] = None
    print(json.dumps(result, indent=2))
    raise SystemExit(int(not result['complete'] or any(
        r['clean'] is not True or r['failed'] or r['logged_failures'] or r['boot_errors']
        for r in result['shards']
    )))
