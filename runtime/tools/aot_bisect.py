#!/usr/bin/env python3
"""Find the generated body that changes behaviour (runtime/docs/aot.md, proof 4).

    python3 runtime/tools/aot_bisect.py --procs <file> --check "<command>"

`--procs`: the proc paths whose generated bodies are suspect, one a line (e.g. the `index.txt` paths of game-aot/src/gen, or a
`--procs list:` file). `--check`: a shell command that exits 0 when the run matches the reference (the interpreted run): for
example a paired digest comparison, or `hostconf run` plus `cmp` against the `BWORLD_AOT=0` transcript. The command runs with
`BWORLD_AOT=@<subset file>`; each step keeps the half that still fails, until one proc is left (or the failure needs two
procs together, which it reports). Each check run is the caller's to cap (every run of ours has a 10-minute cap).
"""
import argparse
import os
import subprocess
import sys
import tempfile


def fails(procs, check, tmp):
    with open(tmp, "w") as f:
        f.write("\n".join(procs) + "\n")
    env = dict(os.environ, BWORLD_AOT="@" + tmp)
    r = subprocess.run(check, shell=True, env=env)
    return r.returncode != 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--procs", required=True)
    ap.add_argument("--check", required=True)
    a = ap.parse_args()
    procs = []
    for line in open(a.procs):
        line = line.strip()
        if line and not line.startswith("#"):
            # index.txt rows are "<shape> <file> <path>...": take the paths.
            parts = line.split()
            if parts[0].startswith("/"):
                procs.append(parts[0])
            else:
                procs.extend(p for p in parts if p.startswith("/"))
    procs = sorted(set(procs))
    tmp = os.path.join(tempfile.gettempdir(), f"aot-bisect-{os.getpid()}.txt")
    print(f"aot_bisect: {len(procs)} procs")
    if not fails(procs, a.check, tmp):
        print("aot_bisect: the full set matches the reference: nothing to find")
        return 0
    step = 0
    while len(procs) > 1:
        step += 1
        half = len(procs) // 2
        lo, hi = procs[:half], procs[half:]
        if fails(lo, a.check, tmp):
            procs = lo
        elif fails(hi, a.check, tmp):
            procs = hi
        else:
            print(f"aot_bisect: step {step}: neither half fails alone; the difference needs procs from both: {len(procs)} left")
            with open(a.procs + ".left", "w") as f:
                f.write("\n".join(procs) + "\n")
            return 1
        print(f"aot_bisect: step {step}: {len(procs)} left")
    print(f"aot_bisect: the body of {procs[0]} changes behaviour")
    return 1


if __name__ == "__main__":
    sys.exit(main())
