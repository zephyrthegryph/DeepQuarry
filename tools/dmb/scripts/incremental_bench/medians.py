#!/usr/bin/env python3
"""Medians of repeated shapes (`body#1 ... body#5`, shapes.py) of one or more run_shapes.sh runs, side by side.

    python3 tools/dmb/scripts/incremental_bench/medians.py data/incremental_bench/<label> [...] [--markdown] [--parts]

Per run and repeated shape kind (body, addstr, dropstr, header): the number of samples and the median of the client's wall,
of every stage column of stages.py (wall/CPU-s) and, with --parts, of every top-level `detail compose.*` timer over 0.05 s.
The `native compose:` lines of each sample are counted by their first words (delta or full and its reason).
"""
import os
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import stages  # noqa: E402

KINDS = ("body", "edit", "addstr", "dropstr", "header")


def median(values):
    values = [value for value in values if value is not None]
    return statistics.median(values) if values else None


def collect(run):
    """{kind: [sample, ...]} with sample = (wall, cpu, {stage: (wall, cpu)}, timers, notes)."""
    samples = {}
    with open(os.path.join(run, "summary.tsv"), encoding="utf-8") as handle:
        next(handle)
        for row in handle:
            cells = row.rstrip("\n").split("\t")
            if len(cells) != 4 or "#" not in cells[0] or cells[1] != "0":
                continue
            shape, _code, wall, cpu = cells
            kind = shape.split("#")[0]
            marks, timers, notes, _status, _reason = stages.parse(os.path.join(run, f"{shape}.log"))
            totals = {}
            for _label, stage, w, c in stages.intervals(marks):
                entry = totals.setdefault(stage, [0.0, None])
                entry[0] += w
                if c is not None:
                    entry[1] = (entry[1] or 0.0) + c
            samples.setdefault(kind, []).append((float(wall), float(cpu), totals, timers, notes))
    return samples


def main(argv):
    runs = [arg for arg in argv[1:] if not arg.startswith("--")]
    markdown = "--markdown" in argv
    parts = "--parts" in argv
    if not runs:
        sys.exit(__doc__)
    columns = [column for column in stages.COLUMNS if column != "unacc"]
    header = ["run", "shape", "n", "wall s", "CPU-s"] + columns
    table = []
    part_rows = {}
    note_rows = []
    for run in runs:
        label = os.path.basename(os.path.normpath(run))
        samples = collect(run)
        for kind in KINDS:
            rows = samples.get(kind)
            if not rows:
                continue
            cells = [label, kind, str(len(rows)), f"{median([r[0] for r in rows]):.2f}", f"{median([r[1] for r in rows]):.2f}"]
            for column in columns:
                wall = median([r[2].get(column, [None])[0] for r in rows])
                cpu = median([r[2].get(column, [None, None])[1] for r in rows])
                cells.append(stages.fmt(wall, cpu))
            table.append(cells)
            for name in sorted({name for r in rows for name in r[3]}):
                if name.startswith("compose.") and name.count(".") == 1 or name.startswith("compose.delta."):
                    value = median([r[3].get(name, 0.0) for r in rows])
                    part_rows.setdefault(name, {})[(label, kind)] = value
            counts = {}
            for r in rows:
                for note in r[4]:
                    if note.startswith("native compose:"):
                        text = note.replace("native compose: ", "")
                        key = text.split(" (")[0] if text.startswith("delta") else text[:90]
                        counts[key] = counts.get(key, 0) + 1
            for key, count in counts.items():
                note_rows.append(f"{label} {kind}: {count}x {key}")
    stages.emit(header, table, markdown)
    if parts:
        print()
        keys = [(os.path.basename(os.path.normpath(run)), kind) for run in runs for kind in KINDS]
        keys = [key for key in keys if any(key in values for values in part_rows.values())]
        part_header = ["part (median wall s)"] + [f"{label} {kind}" for label, kind in keys]
        rows = []
        for name, values in sorted(part_rows.items()):
            if max(values.values()) < 0.05:
                continue
            rows.append([name] + [f"{values[key]:.2f}" if key in values else "-" for key in keys])
        stages.emit(part_header, rows, markdown)
    if note_rows:
        print()
        for row in note_rows:
            print(row)


if __name__ == "__main__":
    main(sys.argv)
