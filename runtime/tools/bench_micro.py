#!/usr/bin/env python3
"""The interpreter micro-benchmark (runtime_speed_2 step 0): DreamDaemon and bworld run the same `.dmb`.

    python3 runtime/tools/bench_micro.py build                       # dmbc compiles runtime/bench/micro into data/bench-micro
    python3 runtime/tools/bench_micro.py dd --runs 5                  # headless dd.exe (run_dd.js, its own pid, capped) per run
    python3 runtime/tools/bench_micro.py ours --runs 5 --label after [--exe <hostconf.exe>]
    python3 runtime/tools/bench_micro.py table [--labels before,after]

Each run appends `<run> <name> <ns>` rows to data/bench-micro/<side>.txt (dd.txt, ours-<label>.txt); `table` prints medians
(ns per iteration, the loop included) and each row less the empty loop. Every run holds a machine test-world slot and has a
hard cap (DreamDaemon: run_dd.js --cap-s; ours: BWORLD_CONF_CAP_S), under 10 minutes. The `.dmb` is the same for both sides.
"""
import argparse
import os
import re
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORK = ROOT / "data" / "bench-micro"
CORPUS = ROOT / "runtime" / "bench" / "micro"
DEFAULT_EXE = ROOT / "runtime" / "target" / "lane" / "examples" / "hostconf.exe"
CAP_S = 540
# Git Bash (PATH order), not the WSL launcher a bare "bash" can resolve to.
BASH = shutil.which("bash") or "bash"
ROW = re.compile(r"^bench (\S+) (\S+) (\S+) (\S+)\s*$")


def slot(label, cmd):
    return [BASH, (ROOT / "tools" / "machine_slots.sh").as_posix(), "run", "test_world", "--label", label, "--"] + cmd


def parse_rows(text):
    out = []
    for line in text.splitlines():
        m = ROW.match(line.strip())
        if m:
            out.append((m.group(1), float(m.group(2))))
    return out


def append(side, run, rows):
    WORK.mkdir(parents=True, exist_ok=True)
    with open(WORK / f"{side}.txt", "a") as f:
        for name, ns in rows:
            f.write(f"{run} {name} {ns}\n")


def next_run(side):
    p = WORK / f"{side}.txt"
    if not p.exists():
        return 1
    runs = [int(l.split()[0]) for l in p.read_text().splitlines() if l.strip()]
    return max(runs, default=0) + 1


def cmd_build(a):
    WORK.mkdir(parents=True, exist_ok=True)
    out = subprocess.run([str(a.exe), "build", str(WORK), str(CORPUS)], check=True, capture_output=True, text=True)
    print(out.stdout.strip().splitlines()[-1])


def cmd_dd(a):
    dmb = WORK / "conf.dmb"
    for _ in range(a.runs):
        run = next_run("dd")
        log = WORK / "conf.log"
        t = time.time()
        subprocess.run(slot("bench-micro-dd", ["node", str(ROOT / "runtime" / "tools" / "run_dd.js"), str(dmb), str(log), "--cap-s", str(CAP_S)]), check=True)
        rows = parse_rows(log.read_text(errors="replace"))
        append("dd", run, rows)
        print(f"dd run {run}: {len(rows)} rows in {time.time() - t:.0f} s")


def cmd_ours(a):
    dmb = WORK / "conf.dmb"
    env = dict(os.environ, BWORLD_CONF_CAP_S=str(CAP_S))
    side = f"ours-{a.label}"
    for _ in range(a.runs):
        run = next_run(side)
        out = WORK / f"{side}.out"
        t = time.time()
        subprocess.run(slot("bench-micro-ours", [str(a.exe), "run", str(dmb), str(out)]), check=True, env=env)
        rows = parse_rows(out.read_text(errors="replace"))
        append(side, run, rows)
        print(f"{side} run {run}: {len(rows)} rows in {time.time() - t:.0f} s")


def medians(side):
    p = WORK / f"{side}.txt"
    by = {}
    order = []
    if not p.exists():
        return {}, order, 0
    runs = set()
    for line in p.read_text().splitlines():
        r, name, ns = line.split()
        runs.add(r)
        if name not in by:
            order.append(name)
        by.setdefault(name, []).append(float(ns))
    return {k: statistics.median(v) for k, v in by.items()}, order, len(runs)


def cmd_table(a):
    sides = ["dd"] + [f"ours-{l}" for l in a.labels.split(",") if l]
    meds = {}
    order = []
    counts = {}
    for s in sides:
        m, o, n = medians(s)
        meds[s] = m
        counts[s] = n
        for name in o:
            if name not in order:
                order.append(name)
    head = "| statement | " + " | ".join(f"{s} ns ({counts[s]} runs)" for s in sides) + " | " + " | ".join(f"{s} net" for s in sides) + " | " + " | ".join(f"{s}/dd" for s in sides[1:]) + " |"
    print(head)
    print("|" + "---|" * (1 + 2 * len(sides) + len(sides) - 1))
    for name in order:
        cells = []
        for s in sides:
            v = meds[s].get(name)
            cells.append("" if v is None else f"{v:.1f}")
        nets = []
        for s in sides:
            v, e = meds[s].get(name), meds[s].get("empty_loop")
            nets.append("" if v is None or e is None or name.startswith("empty_loop") or name.startswith("for_in") else f"{v - e:.1f}")
        ratios = []
        for s in sides[1:]:
            v, d = meds[s].get(name), meds["dd"].get(name)
            ratios.append("" if not v or not d else f"{v / d:.2f}")
        print(f"| `{name}` | " + " | ".join(cells) + " | " + " | ".join(nets) + " | " + " | ".join(ratios) + " |")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["build", "dd", "ours", "table"])
    ap.add_argument("--runs", type=int, default=1)
    ap.add_argument("--label", default="now")
    ap.add_argument("--labels", default="now")
    ap.add_argument("--exe", default=str(DEFAULT_EXE))
    a = ap.parse_args()
    a.exe = Path(a.exe)
    {"build": cmd_build, "dd": cmd_dd, "ours": cmd_ours, "table": cmd_table}[a.cmd](a)


if __name__ == "__main__":
    sys.exit(main())
