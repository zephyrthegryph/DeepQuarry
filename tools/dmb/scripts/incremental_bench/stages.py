#!/usr/bin/env python3
"""Per-request table of a run_shapes.sh run: path, daemon CPU-s, wall, link and composition stage walls, link delta.

    python3 tools/dmb/scripts/incremental_bench/stages.py data/incremental_bench/<label> [--markdown] [--detail]

link s     = rmark cold.required_types -> cold.linked (the link stage, as section 9 measured it).
compose s  = the sum of the top-level `detail compose.*` timers (decode, bindings, strings, types, link patch, procedures,
             members/headers, output stage, final validation, encode).
after s    = rmark cold.linked -> daemon.build_returned (composition, encode and publication together).
--detail   adds every `detail compose.*` and `detail link.*` timer and the `native link`/`compose.appended` lines.
"""
import os
import re
import sys

RMARK = re.compile(r"^detail rmark ([\w.]+): ([\d.]+)s")
TIMER = re.compile(r"^detail ((?:compose|link)\.[\w.]+): ([\d.]+)s")
COMPILE = re.compile(r"^native compile: (\w+) .*?wall=([\d.]+)s.*?(?:reason=\"([^\"]*)\")?$")


def parse(path):
    marks, timers, notes = {}, {}, []
    status, reason = "?", ""
    with open(path, encoding="utf-8", errors="replace") as handle:
        for line in handle:
            line = line.rstrip("\n")
            m = RMARK.match(line)
            if m:
                marks.setdefault(m.group(1), float(m.group(2)))
                continue
            m = TIMER.match(line)
            if m:
                timers[m.group(1)] = timers.get(m.group(1), 0.0) + float(m.group(2))
                continue
            if line.startswith("native link") or line.startswith("detail compose.appended") \
                    or line.startswith("native compose") or "delta declined" in line \
                    or line.startswith("native incremental output:"):
                notes.append(line)
            m = COMPILE.match(line)
            if m:
                status = m.group(1)
                reason = m.group(3) or ""
    return marks, timers, notes, status, reason


def path_of(status, reason, notes):
    text = " ".join(notes)
    if "patched" in text or "admitted" in text and "declined" not in text:
        return "patch"
    if status == "hit" or "output hit" in reason:
        return "hit"
    if status not in ("ok", "built", "succeeded", "?"):
        return status
    return "full"


def main(argv):
    if len(argv) < 2:
        sys.exit(__doc__)
    run = argv[1]
    markdown = "--markdown" in argv
    detail = "--detail" in argv
    summary = {}
    with open(os.path.join(run, "summary.tsv"), encoding="utf-8") as handle:
        next(handle)
        for row in handle:
            cells = row.rstrip("\n").split("\t")
            if len(cells) != 4:
                continue
            shape, code, wall, cpu = cells
            summary[shape] = (code, wall, cpu)
    header = ["shape", "exit", "CPU-s", "wall s", "path", "link s", "compose s", "after s", "link delta"]
    rows = []
    for shape, (code, wall, cpu) in summary.items():
        marks, timers, notes, status, reason = parse(os.path.join(run, f"{shape}.log"))
        link = marks.get("cold.linked", 0) - marks.get("cold.required_types", 0) if "cold.linked" in marks else None
        compose = sum(v for k, v in timers.items() if k.startswith("compose.") and not k.startswith("compose.mh."))
        after = marks.get("daemon.build_returned", 0) - marks["cold.linked"] if "cold.linked" in marks else None
        delta = next((n for n in notes if n.startswith("native link:")), "")
        delta = delta.replace("native link: ", "")
        rows.append([shape, code, cpu, wall, path_of(status, reason, notes),
                     f"{link:.2f}" if link is not None else "-",
                     f"{compose:.2f}" if compose else "-",
                     f"{after:.2f}" if after is not None else "-", delta[:140]])
        if detail:
            rows[-1].append(timers)
            rows[-1].append([n for n in notes if not n.startswith("native link:")])
    if markdown:
        print("| " + " | ".join(header) + " |")
        print("|" + "---|" * len(header))
        for row in rows:
            print("| " + " | ".join(row[: len(header)]) + " |")
    else:
        print("\t".join(header))
        for row in rows:
            print("\t".join(row[: len(header)]))
    if detail:
        for row in rows:
            print(f"== {row[0]}")
            for key, value in sorted(row[len(header)].items()):
                print(f"   {key}: {value:.3f}")
            for note in row[len(header) + 1]:
                print(f"   {note[:300]}")


if __name__ == "__main__":
    main(sys.argv)
