#!/usr/bin/env python3
"""The native build steps (`dmbc steps`, tools/dmb/crates/dm-buildsteps) against the Python generators they replace, byte for byte.

    python3 tools/build/native_steps_parity.py --bin PATH/TO/dmbc[.exe]       # every case below, in a scratch copy of the tree
    python3 tools/build/native_steps_parity.py --bin ... --real               # also the checkout itself (read only: a scratch copy)

The scratch tree is a copy of what the generators read (code/, interface/, the scanned maps trees, the manifests, the specs and the
generator sources). Each case changes the copy, runs gen_dme.py then gen_mapping_dme.py (the old build step), puts the outputs back,
runs `dmbc steps manifest`, and compares the five outputs (deepquarry.dme, deepquarry.mapping.dme, maps/~mapping/variant_stubs.dm and
the two test aggregators) and the exit status. Both keep their warm per-file caches from case to case, so the incremental paths are
what is compared; a last case runs the native step with a cold store. The icon cases run tools/dq_icons/build_step.py on a small copy
of icon sources and check that `dmbc steps icons` says "up to date" exactly when the repack would do nothing. validate-dme is
compared with the build tool's former TypeScript check on the same cases (`--validate-ts FILE`, the old function as a Bun script).
"""
from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
# Scratch copies live in the checkout's ignored data/ (the same disk as the tree), never in the system temp directory.
SCRATCH = os.path.join(ROOT, "data", "steps-parity")


def scratch(prefix: str) -> tempfile.TemporaryDirectory:
    os.makedirs(SCRATCH, exist_ok=True)
    return tempfile.TemporaryDirectory(prefix=prefix, dir=SCRATCH)
OUTPUTS = ["deepquarry.dme", "deepquarry.mapping.dme", "maps/~mapping/variant_stubs.dm", "code/tests/_tests.dm",
           "code/tests/unit_tests/_unit_tests.dm"]
TREES = ["code", "interface", "maps/common", "maps/common_areas", "maps/common_submaps", "maps/~map_system",
         "maps/submaps/engine_submaps", "maps/~turfpacks", "maps/~mapping"]
FILES = ["deepquarry.dme", "deepquarry.mapping.dme", "tools/build/dme_spec.txt", "tools/build/test_includes_spec.txt",
         "tools/build/dme_moves.txt", "tools/build/gen_dme.py", "tools/build/gen_mapping_dme.py", "tools/build/gen_test_includes.py",
         "tools/build/dm_filecache.py", "tools/ci/check_variants.py", "tools/ci/variant_census.py"]


# No console window for any child (a console program started from a windowless parent gets a new, visible one on Windows).
HIDDEN = {"creationflags": subprocess.CREATE_NO_WINDOW} if os.name == "nt" else {}


def read(p: str) -> bytes | None:
    try:
        with open(p, "rb") as fh:
            return fh.read()
    except FileNotFoundError:
        return None


def snapshot(tree: str) -> dict[str, bytes | None]:
    return {o: read(os.path.join(tree, o)) for o in OUTPUTS}


def restore(tree: str, snap: dict[str, bytes | None]) -> None:
    for o, data in snap.items():
        p = os.path.join(tree, o)
        if data is None:
            if os.path.exists(p):
                os.remove(p)
        elif read(p) != data:
            with open(p, "wb") as fh:
                fh.write(data)


def run_python(tree: str) -> int:
    env = dict(os.environ, DQ_DME_CACHE="1")
    env.pop("CI", None)
    rc = subprocess.run([sys.executable, "tools/build/gen_dme.py"], cwd=tree, capture_output=True, text=True, env=env, **HIDDEN).returncode
    if rc != 0:
        return rc
    return subprocess.run([sys.executable, "tools/build/gen_mapping_dme.py"], cwd=tree, capture_output=True, text=True, env=env, **HIDDEN).returncode


def run_native(binary: str, tree: str, *args: str) -> tuple[int, str]:
    env = dict(os.environ, DQ_DME_CACHE="1")
    env.pop("CI", None)
    r = subprocess.run([binary, "steps", *args], cwd=tree, capture_output=True, text=True, env=env, **HIDDEN)
    return r.returncode, r.stdout + r.stderr


def put(tree: str, rel: str, text: str) -> None:
    p = os.path.join(tree, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(text)


def append(tree: str, rel: str, text: str) -> None:
    with open(os.path.join(tree, rel), "a", encoding="utf-8", newline="\n") as fh:
        fh.write(text)


def move(tree: str, old: str, new: str) -> None:
    os.makedirs(os.path.dirname(os.path.join(tree, new)), exist_ok=True)
    os.replace(os.path.join(tree, old), os.path.join(tree, new))


def edit(tree: str, rel: str, old: str, new: str) -> None:
    p = os.path.join(tree, rel)
    with open(p, encoding="utf-8", newline="") as fh:
        text = fh.read()
    assert old in text, (rel, old)
    with open(p, "w", encoding="utf-8", newline="") as fh:
        fh.write(text.replace(old, new, 1))


def manifest_cases(tree: str):
    """(name, mutation) in order; each mutation builds on the previous ones."""
    table = "code/content/clothing/variants/clothing_accessory_gaiter.dm"
    return [
        ("no change", lambda: None),
        ("a body-only edit", lambda: append(tree, "code/content/variants/variant_tables.dm", "\n// parity: a comment\n")),
        ("a file added", lambda: put(tree, "code/content/parity/zz_new.dm", "/obj/item/parity_new\n\tname = \"x\"\n")),
        ("a file added before others in path order", lambda: put(tree, "code/content/parity/aa_first.dm", "/obj/item/parity_first\n")),
        ("a file removed", lambda: os.remove(os.path.join(tree, "code/content/parity/aa_first.dm"))),
        ("a file renamed (no move log)", lambda: move(tree, "code/content/parity/zz_new.dm", "code/content/parity2/zz_new.dm")),
        ("a file renamed (move log)", lambda: (move(tree, "code/content/parity2/zz_new.dm", "code/zz_last/moved.dm"),
                                                append(tree, "tools/build/dme_moves.txt", "code/content/parity2/zz_new.dm\tcode/zz_last/moved.dm\n"))),
        ("an aggregator include added", lambda: (put(tree, "code/content/parity/agg.dm", '#include "agg_part.dm"\n'),
                                                  put(tree, "code/content/parity/agg_part.dm", "/obj/item/agg_part\n"))),
        ("a map added", lambda: (put(tree, "maps/~map_system/parity_map.dm", '#include "parity_map.dmm"\n/datum/map/parity\n'),
                                 put(tree, "maps/~map_system/parity_map.dmm", '"a" = (/turf/space)\n'))),
        ("a test file added", lambda: put(tree, "code/tests/unit_tests/parity_test.dm", "/datum/unit_test/parity\n")),
        ("a test file removed", lambda: os.remove(os.path.join(tree, "code/tests/unit_tests/parity_test.dm"))),
        ("spec changed (first rule)", lambda: append(tree, "tools/build/dme_spec.txt", "first code/content/parity/agg.dm\n")),
        ("spec changed (before rule)", lambda: append(tree, "tools/build/dme_spec.txt", "before code/zz_last/moved.dm code/content/parity/**\n")),
        ("a variant row added", lambda: edit(tree, table, '\t"tan" = list(', '\t"parityrow" = list("name" = "parity, row", "icon_state" = list(1, 2)),\n\t"tan" = list(')),
        ("a stub declared for real", lambda: append(tree, "code/content/parity/agg_part.dm", "/obj/item/clothing/accessory/gaiter\n\tparityrow\n\t\tname = \"real\"\n")),
        ("a CRLF file", lambda: put(tree, "code/content/parity/crlf.dm", "/obj/item/crlf\r\n\tname = \"c\"\r\n")),
        ("a stale spec rule (error)", lambda: append(tree, "tools/build/dme_spec.txt", "first code/nonexistent/**\n")),
        ("the stale rule dropped", lambda: edit(tree, "tools/build/dme_spec.txt", "first code/nonexistent/**\n", "")),
    ]


def copy_tree(dst: str, src: str = ROOT) -> None:
    for t in TREES:
        if os.path.isdir(os.path.join(src, t)):
            shutil.copytree(os.path.join(src, t), os.path.join(dst, t))
    for f in FILES:
        if os.path.isfile(os.path.join(src, f)):
            os.makedirs(os.path.dirname(os.path.join(dst, f)) or dst, exist_ok=True)
            shutil.copy2(os.path.join(src, f), os.path.join(dst, f))


def run_validate_ts(script: str | None, tree: str) -> tuple[int, str] | None:
    if not script:
        return None
    r = subprocess.run([shutil.which("bun") or "bun", script], cwd=tree, capture_output=True, text=True, **HIDDEN)
    return r.returncode, r.stdout + r.stderr


def missing_lines(out: str) -> list[str]:
    return sorted(line.strip() for line in out.splitlines() if line.startswith("  code/"))


def manifest_parity(binary: str, validate_ts: str | None) -> list[str]:
    failures: list[str] = []
    with scratch("manifest-") as tree:
        copy_tree(tree)
        for name, change in manifest_cases(tree):
            change()
            before = snapshot(tree)
            py_rc = run_python(tree)
            py_out = snapshot(tree)
            restore(tree, before)
            nat_rc, nat_text = run_native(binary, tree, "manifest")
            nat_out = snapshot(tree)
            same = py_out == nat_out and (py_rc == 0) == (nat_rc == 0)
            diffs = [o for o in OUTPUTS if py_out[o] != nat_out[o]]
            print(f"{'ok  ' if same else 'FAIL'} manifest: {name} (python rc {py_rc}, native rc {nat_rc}{', differ: ' + ', '.join(diffs) if diffs else ''})")
            if not same:
                failures.append(f"manifest: {name}")
                print(nat_text)
            restore(tree, py_out)
            if validate_ts and nat_rc == 0:
                ts = run_validate_ts(validate_ts, tree)
                v_rc, v_out = run_native(binary, tree, "validate")
                agree = ts is not None and (ts[0] == 0) == (v_rc == 0) and missing_lines(ts[1]) == missing_lines(v_out)
                print(f"{'ok  ' if agree else 'FAIL'} validate: {name} (ts rc {ts[0] if ts else '-'}, native rc {v_rc})")
                if not agree:
                    failures.append(f"validate: {name}")
                    print(ts[1] if ts else "", v_out)
        # An unreachable file: both validators must name it.
        if validate_ts:
            put(tree, "code/content/parity_orphan/orphan.dm", "/obj/item/orphan\n")
            edit(tree, "deepquarry.dme", '#include "code\\content\\parity_orphan\\orphan.dm"\n', "") if b"parity_orphan" in (read(os.path.join(tree, "deepquarry.dme")) or b"") else None
            ts = run_validate_ts(validate_ts, tree)
            v_rc, v_out = run_native(binary, tree, "validate")
            agree = ts is not None and ts[0] != 0 and v_rc != 0 and missing_lines(ts[1]) == missing_lines(v_out) == ["code/content/parity_orphan/orphan.dm"]
            print(f"{'ok  ' if agree else 'FAIL'} validate: an unreachable file is named by both (ts rc {ts[0] if ts else '-'}, native rc {v_rc})")
            if not agree:
                failures.append("validate: unreachable file")
                print(ts[1] if ts else "", v_out)
            os.remove(os.path.join(tree, "code/content/parity_orphan/orphan.dm"))
        # A cold native store gives the same bytes as the warm runs.
        cache = os.path.join(tree, "data", "dme-gen-cache", "native-steps.json")
        if os.path.exists(cache):
            os.remove(cache)
        before = snapshot(tree)
        rc, text = run_native(binary, tree, "manifest")
        same = rc == 0 and snapshot(tree) == before
        print(f"{'ok  ' if same else 'FAIL'} manifest: cold native store matches")
        if not same:
            failures.append("manifest: cold store")
            print(text)
    return failures


def real_parity(binary: str) -> list[str]:
    """The checkout as it is (a scratch copy with git's ignore answer: run where .git exists, so the copy is only for writing)."""
    failures: list[str] = []
    with scratch("real-") as tree:
        copy_tree(tree)
        before = snapshot(tree)
        py_rc = run_python(tree)
        py_out = snapshot(tree)
        restore(tree, before)
        cache = os.path.join(tree, "data", "dme-gen-cache", "native-steps.json")
        rc, text = run_native(binary, tree, "manifest")
        same = py_out == snapshot(tree) and py_rc == rc == 0
        print(f"{'ok  ' if same else 'FAIL'} real tree copy: native == python (cold store {not os.path.exists(cache) or 'written'})")
        if not same:
            failures.append("real tree")
            print(text)
    return failures


def icon_parity(binary: str) -> list[str]:
    failures: list[str] = []
    sources = sorted(f[:-len(".dmi.toml")] for f in os.listdir(os.path.join(ROOT, "icons")) if f.endswith(".dmi.toml")
                     and os.path.exists(os.path.join(ROOT, "icons", f[:-len(".dmi.toml")] + ".png")))[:3]
    with scratch("icons-") as tree:
        os.makedirs(os.path.join(tree, "icons", "sub"))
        for i, s in enumerate(sources):
            sub = "sub/" if i == 2 else ""
            for ext in (".dmi.toml", ".png"):
                shutil.copy2(os.path.join(ROOT, "icons", s + ext), os.path.join(tree, "icons", sub + s + ext))
        shutil.copytree(os.path.join(ROOT, "tools", "dq_icons"), os.path.join(tree, "tools", "dq_icons"))
        shutil.copytree(os.path.join(ROOT, "tools", "dmi"), os.path.join(tree, "tools", "dmi"))
        open(os.path.join(tree, "tools", "__init__.py"), "w").close()

        def repack() -> str:
            env = dict(os.environ, DQ_ICON_NO_PARENT_WATCH="1", DQ_ICON_SEED=os.path.join(tree, "no-seed"))
            r = subprocess.run([sys.executable, "-m", "tools.dq_icons.build_step", "--output", "icons/gen", "icons"], cwd=tree,
                               capture_output=True, text=True, env=env, **HIDDEN)
            return r.stdout + r.stderr

        def native() -> int:
            return run_native(binary, tree, "icons", "--output", "icons/gen", "icons")[0]

        def expect(name: str, want: int) -> None:
            got = native()
            ok = got == want
            print(f"{'ok  ' if ok else 'FAIL'} icons: {name} (native exit {got}, want {want})")
            if not ok:
                failures.append(f"icons: {name}")

        expect("nothing built yet", 10)
        out = repack()
        expect("after a repack", 0)
        # The Python step agrees: a second run regenerates nothing and hashes nothing.
        out = repack()
        quiet = "0 regenerated" in out and "0 stale pruned" in out and f"({len(sources)} by stat)" in out
        print(f"{'ok  ' if quiet else 'FAIL'} icons: the repack itself finds nothing to do ({out.strip()})")
        if not quiet:
            failures.append("icons: repack not quiet")
        png = os.path.join(tree, "icons", sources[0] + ".png")
        os.utime(png, None)
        expect("a source touched (same bytes)", 10)
        repack()
        expect("after the touch is recorded", 0)
        with open(png, "ab") as fh:
            fh.write(b"\0")
        expect("an icon changed", 10)
        repack()
        expect("after the changed icon is repacked", 0)
        toml = os.path.join(tree, "icons", "sub", sources[2] + ".dmi.toml")
        os.remove(toml)
        expect("a source removed", 10)
        repack()
        expect("after the stale output is pruned", 0)
        stray = os.path.join(tree, "icons", "gen", "icons", "stray.dmi")
        os.makedirs(os.path.dirname(stray), exist_ok=True)
        with open(stray, "wb") as fh:
            fh.write(b"x")
        expect("an output without a source", 10)
        repack()
        expect("after the sweep", 0)
        os.environ["DQ_ICON_FORCE_HASH"] = "1"
        expect("DQ_ICON_FORCE_HASH=1", 10)
        del os.environ["DQ_ICON_FORCE_HASH"]
    return failures


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True, help="the compiler executable (dmbc) to test")
    ap.add_argument("--real", action="store_true", help="also compare on a copy of the checkout as it is")
    ap.add_argument("--validate-ts", help="the former TypeScript validate-dme as a Bun script, to compare validate with")
    ap.add_argument("--only", choices=["manifest", "icons", "real"], action="append")
    args = ap.parse_args()
    binary = os.path.abspath(args.bin)
    only = set(args.only or ["manifest", "icons"] + (["real"] if args.real else []))
    failures: list[str] = []
    if "real" in only:
        failures += real_parity(binary)
    if "manifest" in only:
        failures += manifest_parity(binary, os.path.abspath(args.validate_ts) if args.validate_ts else None)
    if "icons" in only:
        failures += icon_parity(binary)
    print(f"native steps parity: {'FAILED: ' + ', '.join(failures) if failures else 'all cases match'}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
