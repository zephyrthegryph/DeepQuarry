#!/usr/bin/env python3
"""Decode two generated .dmi trees and compare what DreamMaker reads from them, not their bytes.

    python3 -m tools.icon_repack.compare_outputs OLD_DIR NEW_DIR [--python-ref ROOT]

For every .dmi under NEW_DIR: the DMI description text (states, dirs, frames, delays, loop, rewind, movement, hotspots, in
order), the sheet size and every RGBA pixel must equal OLD_DIR's file of the same relative path. Equal descriptions and equal
sheets mean equal frames for every state and dir (the sheet layout is a function of the description). A file OLD_DIR lacks, or
one that does not decode there (a torn output), is compared instead with a fresh Python repack of its sources when --python-ref
names the source root (tools/icon_repack/repack.py, the reference semantics); otherwise it is reported as unchecked. Exit 1 on any
difference.
"""
from __future__ import annotations

import argparse
import io
import os
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from PIL import Image  # noqa: E402


def decode(data: bytes) -> tuple[str, tuple[int, int], bytes]:
    im = Image.open(io.BytesIO(data))
    im.load()
    text = im.info.get("Description")
    if im.mode != "RGBA":
        im = im.convert("RGBA")
    return text, im.size, im.tobytes()


def python_reference(root: Path, rel: str, scratch: Path) -> bytes:
    from tools.icon_repack import repack as repack_mod

    toml = root / (rel + ".toml")
    with tempfile.TemporaryDirectory(dir=scratch) as d:  # beside the trees, never the system temp drive
        out = Path(d) / "ref.dmi"
        repack_mod.repack(toml, out_path=out)
        return out.read_bytes()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("old", type=Path)
    ap.add_argument("new", type=Path)
    ap.add_argument("--python-ref", type=Path, help="source root: repack in Python where OLD is missing or undecodable")
    args = ap.parse_args()
    checked = diff = vs_python = unchecked = byte_equal = 0
    problems: list[str] = []
    for dp, _dirs, files in os.walk(args.new):
        for name in files:
            if not name.endswith(".dmi"):
                continue
            new_path = Path(dp) / name
            rel = new_path.relative_to(args.new).as_posix()
            new_bytes = new_path.read_bytes()
            new = decode(new_bytes)
            old = None
            old_path = args.old / rel
            try:
                old_bytes = old_path.read_bytes()
                old = decode(old_bytes)
                byte_equal += old_bytes == new_bytes
            except Exception:  # noqa: BLE001 - missing or torn: fall back to the reference repack
                if args.python_ref is not None:
                    old = decode(python_reference(args.python_ref, rel, args.new.resolve().parent))
                    vs_python += 1
            if old is None:
                unchecked += 1
                problems.append(f"unchecked (old missing or undecodable): {rel}")
                continue
            checked += 1
            if old != new:
                diff += 1
                what = [k for k, a, b in zip(("description", "size", "pixels"), old, new) if a != b]
                problems.append(f"DIFFERS ({', '.join(what)}): {rel}")
    for p in problems[:50]:
        print(p)
    print(f"compare_outputs: {checked} decoded and compared ({vs_python} against a fresh Python repack), {diff} differ, "
          f"{unchecked} unchecked; {byte_equal} byte-identical to the old file")
    return 1 if diff or unchecked else 0


if __name__ == "__main__":
    sys.exit(main())
