#!/usr/bin/env python3
"""Per-request tables of a run_shapes.sh run: every stage of the request, wall and CPU-s, per shape.

    python3 tools/dmb/scripts/incremental_bench/stages.py data/incremental_bench/<label> [--markdown] [--detail] [--parts]

The request marks (`detail rmark <label>: <wall>s cpu=<cpu>s`, DMB_TIMINGS_DETAIL=1; cpu is the daemon process's CPU since
the request arrived) cut the request into intervals; each interval belongs to the stage of the mark that ends it (STAGES
below, first matching prefix). A mark no rule names is its own stage `?<label>`, so a new mark shows up instead of hiding.

Columns (wall s / CPU-s each):
  admission  daemon slot, serial, memory and worker admission
  setup      runner start, engine input, input context
  inputs     session validation (file watch sync, directory proofs), engine capture, input scan, source context
  frontend   the frontend (preprocess, parse, merged declaration model), source checks, source shape, handoff, captured facts
  resources  resources and maps, linking inputs
  patch      the retained-output patch attempt (admission, early decline) before the general path
  startup    cold.startup_captured
  abi        ABI preparation (cold.abi_*; abi.* inside)
  init       initializers (classification, class projection, warnings, local warnings) and source strings
  lowering   procedure lowering (candidate roster, admission loop, prepare)
  required   modified initializers and required types (class inventory)
  link       the link stage (cold.required_types -> cold.linked)
  compose    composition: prepared -> sealed -> composed (bind_assignments, emit_procedures, members, headers)
  encode     the model's encode and its decoder validation (compilation.encode_begin -> compilation.encoded)
  publish    publication (pair store, install, session admission, resource manifest)
  final      finalization (declarations, generation, memos, cache batch, stats, telemetry) and the reply
  unacc      the client's wall minus the last daemon mark (connect, transfer, client start and exit)
The client's wall is summary.tsv's; CPU-s total is the daemon's TotalProcessorTime delta (run_shapes.sh).

--parts   a second table: every `detail <timer>` whose wall is over 0.1 s on any shape (summed over calls and threads;
          init.*, lowering.*, link.*, compose.*, frontend and input timers), the parts of the stages above.
--detail  per shape, every interval between consecutive marks and every `native link`/`native compose` line.
"""
import os
import re
import sys

RMARK = re.compile(r"^detail rmark ([\w.]+): ([\d.]+)s(?: cpu=([\d.]+)s)?")
TIMER = re.compile(r"^detail ([a-z_]+\.[\w.]+): ([\d.]+)s$")
SUMMED = re.compile(r"^detail   ([a-z_]+\.[\w.]+): ([\d.]+)s over (\d+) calls")
COMPILE = re.compile(r"^native compile: (\w+) .*?wall=([\d.]+)s.*?(?:reason=\"([^\"]*)\")?$")

# (stage, prefixes of the marks that end an interval of that stage), first match wins.
STAGES = [
    ("final", ("daemon.build_returned", "runner.", "finalization.", "one_shot.")),
    ("admission", ("daemon.",)),
    ("setup", ("request.prepare", "engine_input", "input_context")),
    ("inputs", ("session.", "session_validation", "engine_capture", "frontend_context", "input_scan", "source_context",
                "proofs.")),
    ("frontend", ("frontend.", "frontend", "source_checks.", "retained_output.", "patch.source_shape", "frontend_handoff",
                  "captured_facts")),
    ("resources", ("resources_maps", "linking_inputs")),
    ("patch", ("patch.", "incremental.")),
    ("startup", ("startup.", "cold.startup_captured")),
    ("abi", ("abi.", "cold.abi_")),
    ("init", ("cold.initializers_", "cold.source_strings")),
    ("lowering", ("cold.lowered",)),
    ("required", ("cold.modified_collected", "cold.required_types")),
    ("link", ("cold.linked",)),
    ("encode", ("compilation.encoded",)),
    ("compose", ("compilation", "splice.")),
    ("publish", ("publication", "cache_flush")),
]
COLUMNS = ["admission", "setup", "inputs", "frontend", "resources", "patch", "startup", "abi", "init", "lowering",
           "required", "link", "compose", "encode", "publish", "final", "unacc"]


def stage_of(label):
    for name, prefixes in STAGES:
        for prefix in prefixes:
            if label == prefix or label.startswith(prefix + ".") \
                    or prefix.endswith((".", "_")) and label.startswith(prefix):
                return name
    return "?" + label


def parse(path):
    marks, timers, notes = [], {}, []
    status, reason = "?", ""
    seen = set()
    with open(path, encoding="utf-8", errors="replace") as handle:
        for line in handle:
            line = line.rstrip("\n")
            m = RMARK.match(line)
            if m:
                # A mark printed twice (a retried stage) counts once, at its first time.
                if m.group(1) not in seen:
                    seen.add(m.group(1))
                    marks.append((m.group(1), float(m.group(2)), float(m.group(3)) if m.group(3) else None))
                continue
            m = TIMER.match(line) or SUMMED.match(line)
            if m:
                timers[m.group(1)] = timers.get(m.group(1), 0.0) + float(m.group(2))
                continue
            if line.startswith("native link") or line.startswith("native compose") or "delta declined" in line \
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


def intervals(marks):
    """(label, stage, wall, cpu) per interval, in time order; cpu None where a mark has no CPU part."""
    ordered = sorted(marks, key=lambda mark: mark[1])
    rows = []
    previous_wall, previous_cpu = 0.0, 0.0
    for label, wall, cpu in ordered:
        rows.append((label, stage_of(label), wall - previous_wall,
                     None if cpu is None else max(cpu - previous_cpu, 0.0)))
        previous_wall = wall
        if cpu is not None:
            previous_cpu = cpu
    return rows


def fmt(wall, cpu):
    if wall is None:
        return "-"
    if cpu is None:
        return f"{wall:.2f}"
    return f"{wall:.2f}/{cpu:.1f}"


def main(argv):
    if len(argv) < 2:
        sys.exit(__doc__)
    run = argv[1]
    markdown = "--markdown" in argv
    detail = "--detail" in argv
    parts = "--parts" in argv
    summary = {}
    with open(os.path.join(run, "summary.tsv"), encoding="utf-8") as handle:
        next(handle)
        for row in handle:
            cells = row.rstrip("\n").split("\t")
            if len(cells) != 4:
                continue
            shape, code, wall, cpu = cells
            summary[shape] = (code, wall, cpu)
    header = ["shape", "path", "wall s", "CPU-s"] + COLUMNS
    rows, extra_stages, all_timers, all_notes, all_intervals = [], [], {}, {}, {}
    for shape, (code, wall, cpu) in summary.items():
        marks, timers, notes, status, reason = parse(os.path.join(run, f"{shape}.log"))
        spans = intervals(marks)
        totals = {}
        for _label, stage, w, c in spans:
            entry = totals.setdefault(stage, [0.0, None])
            entry[0] += w
            if c is not None:
                entry[1] = (entry[1] or 0.0) + c
            if stage.startswith("?") and stage not in extra_stages:
                extra_stages.append(stage)
        last = max((mark[1] for mark in marks), default=0.0)
        totals["unacc"] = [max(float(wall) - last, 0.0), None]
        if code != "0":
            path = f"exit {code}"
        else:
            path = path_of(status, reason, notes)
        rows.append((shape, path, wall, cpu, totals))
        all_timers[shape] = timers
        all_notes[shape] = notes
        all_intervals[shape] = spans
    columns = COLUMNS + extra_stages
    header = ["shape", "path", "wall s", "CPU-s"] + columns
    table = []
    for shape, path, wall, cpu, totals in rows:
        cells = [shape, path, wall, cpu]
        for column in columns:
            entry = totals.get(column)
            cells.append(fmt(entry[0], entry[1]) if entry else "-")
        table.append(cells)
    emit(header, table, markdown)
    if parts:
        names = sorted({name for timers in all_timers.values() for name, value in timers.items() if value > 0.1})
        print()
        part_header = ["part (wall s)"] + list(all_timers.keys())
        part_rows = [[name] + [f"{all_timers[shape].get(name, 0.0):.2f}" for shape in all_timers] for name in names]
        emit(part_header, part_rows, markdown)
        print()
        for shape, notes in all_notes.items():
            link = next((note for note in notes if note.startswith("native link:")), "")
            print(f"{shape}: {link.replace('native link: ', '')[:220]}")
    if detail:
        for shape, spans in all_intervals.items():
            print(f"== {shape}")
            for label, stage, w, c in spans:
                print(f"   {stage:10} {label:45} {fmt(w, c)}")
            for note in all_notes[shape]:
                print(f"   {note[:300]}")


def emit(header, rows, markdown):
    if markdown:
        print("| " + " | ".join(header) + " |")
        print("|" + "---|" * len(header))
        for row in rows:
            print("| " + " | ".join(row) + " |")
    else:
        print("\t".join(header))
        for row in rows:
            print("\t".join(row))


if __name__ == "__main__":
    main(sys.argv)
