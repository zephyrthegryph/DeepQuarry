#!/usr/bin/env python3
"""Edit shapes for the incremental-link/composition measurements (tools/dmb/doc/incremental_core.md section 9).

Each shape is a cumulative state of `code/content/metrics/metrics_hooks.dm` (a block appended to its committed text), of an
extra file `code/content/metrics/lane_bench_extra.dm` and of its `#include` line in the manifest. A state is a function of the
shape name and a per-run salt, so every state of a run is distinct and no request hits a stored output.

    python3 shapes.py list
    python3 shapes.py write <shape> <salt> <root> <dme> <hooks-original> <dme-original>

`write` rewrites the edited file, the extra file and the manifest from the given originals (it never reads the edited files
themselves, so a run that was interrupted is repaired by the next write or by `restore`).
"""
import os
import sys

HOOKS = "code/content/metrics/metrics_hooks.dm"
EXTRA = "code/content/metrics/lane_bench_extra.dm"
INCLUDE_AFTER = '#include "code\\content\\metrics\\metrics_hooks.dm"'
INCLUDE_EXTRA = '#include "code\\content\\metrics\\lane_bench_extra.dm"'

# The order of the run: each shape is one step from the previous state.
ORDER = [
    "warm", "noop", "newtype", "addvar", "rmvar", "body", "addstr", "dropstr", "header", "rmproc",
    "reparent", "midtype", "dmeadd", "rmtype", "dmerm", "revert",
]


def features(shape):
    """The cumulative feature set of a shape's state."""
    index = ORDER.index(shape)
    done = set(ORDER[: index + 1])
    f = {
        "block": shape != "revert",
        "newtype": "newtype" in done and "rmtype" not in done,
        # rmvar removes a var the type had from the start (not v3: that would restore the newtype state, an output hit).
        "v3": "addvar" in done,
        "b": "rmvar" not in done,
        "body": None,
        "header": "header" in done,
        "p2": "rmproc" not in done,
        "reparent": "reparent" in done,
        "midtype": "midtype" in done,
        "extra": "dmeadd" in done and "dmerm" not in done,
    }
    if "dropstr" in done:
        f["body"] = "drop"
    elif "addstr" in done:
        f["body"] = "str"
    elif "body" in done:
        f["body"] = "edit"
    return f


def block(salt, f):
    t = f"/datum/lane_bench_{salt}"
    lines = ["", f"// lane bench block {salt}", t, "\tvar/v1 = 1", ""]
    if f["body"] == "str":
        ret = f'"lane bench string {salt}"'
    elif f["body"] == "edit":
        ret = "v1 + 2"
    elif f["body"] == "drop":
        ret = "v1 + 3"
    else:
        ret = "v1 + 1"
    lines += [f"{t}/proc/p1()", f"\treturn {ret}", ""]
    if f["p2"]:
        params = "a, b = 1" if f["header"] else "a"
        lines += [f"{t}/proc/p2({params})", "\treturn a", ""]
    if f["newtype"]:
        lines += [f"{t}_n"]
        if f["reparent"]:
            lines += ["\tparent_type = /obj"]
        lines += ["\tvar/a = 1"]
        if f["b"]:
            lines += ["\tvar/b = 2"]
        if f["v3"]:
            lines += ["\tvar/v3 = 3"]
        lines += [""]
    if f["midtype"]:
        lines += [f"/datum/ticket/lane_bench_{salt}_mid", "\tvar/m = 1", ""]
    return "\n".join(lines) + "\n"


def write(shape, salt, root, dme, hooks_original, dme_original):
    f = features(shape)
    with open(hooks_original, "r", encoding="utf-8", newline="") as handle:
        text = handle.read()
    if f["block"]:
        text = text + block(salt, f)
    with open(os.path.join(root, HOOKS), "w", encoding="utf-8", newline="") as handle:
        handle.write(text)
    extra = os.path.join(root, EXTRA)
    with open(dme_original, "r", encoding="utf-8", newline="") as handle:
        manifest = handle.read()
    if f["extra"]:
        with open(extra, "w", encoding="utf-8", newline="") as handle:
            handle.write(f"/datum/lane_bench_{salt}_extra\n\tvar/e = 1\n\n/datum/lane_bench_{salt}_extra/proc/pe()\n\treturn e\n")
        newline = "\r\n" if "\r\n" in manifest else "\n"
        if INCLUDE_AFTER not in manifest:
            sys.exit(f"shapes.py: {dme} does not include {HOOKS}")
        manifest = manifest.replace(INCLUDE_AFTER, INCLUDE_AFTER + newline + INCLUDE_EXTRA, 1)
    elif os.path.exists(extra):
        os.remove(extra)
    with open(os.path.join(root, dme), "w", encoding="utf-8", newline="") as handle:
        handle.write(manifest)


def main(argv):
    if argv[1:2] == ["list"]:
        print(" ".join(ORDER))
        return
    if len(argv) == 8 and argv[1] == "write":
        write(*argv[2:8])
        return
    sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv)
