#!/usr/bin/env python3
"""The native build steps (`dmbc steps`, tools/dmb/crates/dm-buildsteps) against the Python generators they replace, byte for byte.

    python3 tools/build/native_steps_parity.py --bin PATH/TO/dmbc[.exe]       # every case below, in a scratch copy of the tree
    python3 tools/build/native_steps_parity.py --bin ... --real               # also the checkout itself (read only: a scratch copy)

The scratch tree is a copy of what the generators read (code/, interface/, the scanned maps trees, the manifests, the specs and the
generator sources). Each case changes the copy, runs gen_dme.py then gen_mapping_dme.py (the old build step), puts the outputs back,
runs `dmbc steps manifest`, and compares the five outputs (deepquarry.dme, deepquarry.mapping.dme, maps/~mapping/variant_stubs.dm and
the two test aggregators) and the exit status. Both keep their warm per-file caches from case to case, so the incremental paths are
what is compared; a last case runs the native step with a cold store. The icon cases run the native repack (`dmbc steps icons`) on a
small copy of icon sources: its outputs decode to what tools/dq_icons/repack.py makes of the same sources, and the step regenerates
exactly what is missing, changed or corrupt (see icon_parity). validate-dme is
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


def _icon_sources() -> list[str]:
    """A few small icon sources that between them use every TOML field the repack reads: several dirs, more frames than delays,
    float delays, loop, rewind, movement, hotspots."""
    try:
        import tomllib
    except ModuleNotFoundError:  # pragma: no cover
        import tomli as tomllib  # type: ignore
    picked: list[str] = []
    wanted = {"dirs", "float delay", "loop", "rewind", "movement", "hotspots", "short delays"}
    found: set[str] = set()
    for dp, dirs, files in os.walk(os.path.join(ROOT, "icons")):
        dirs[:] = sorted(d for d in dirs if d != "gen")
        for f in sorted(files):
            if not f.endswith(".dmi.toml"):
                continue
            png = os.path.join(dp, f[:-len(".dmi.toml")] + ".png")
            if not os.path.exists(png) or os.path.getsize(png) > 200_000:
                continue
            with open(os.path.join(dp, f), "rb") as fh:
                data = tomllib.loads(fh.read().decode("utf-8"))
            has: set[str] = set()
            for st in data.get("state") or []:
                if st.get("dirs", 1) > 1:
                    has.add("dirs")
                d = st.get("delays") or []
                if any(isinstance(x, float) for x in d):
                    has.add("float delay")
                if st.get("frames", 1) > 1 and len(d) < st["frames"]:
                    has.add("short delays")
                for k in ("loop", "rewind", "movement", "hotspots"):
                    if st.get(k):
                        has.add(k)
            if has - found or len(picked) < 3:
                found |= has
                picked.append(os.path.relpath(os.path.join(dp, f[:-len(".dmi.toml")]), ROOT).replace(os.sep, "/"))
            if found >= wanted and len(picked) >= 3:
                return picked
    return picked


def icon_parity(binary: str) -> list[str]:
    """The native repack (`dmbc steps icons`) against the Python one (tools/dq_icons/repack.py, the reference semantics): every
    output decodes to the Python output's description and pixels. Then the step's own contract: `--check` answers 10 exactly when a
    run would do something, a second run touches nothing, two generations give the same bytes, a torn, zeroed or missing output is
    regenerated, `--verify` finds a torn output whose stat was kept, a seed copy is used only when it matches its record, the
    machine-wide output store serves verified copies and drops a corrupt one, a removed source's output and a stray output are
    pruned, and an output rewritten by the Python fallback is regenerated."""
    import re
    from pathlib import Path

    failures: list[str] = []
    sources = _icon_sources()
    sys.path.insert(0, ROOT)
    from tools.dq_icons import compare_outputs, repack as py_repack

    def ok(name: str, cond: bool, detail: str = "") -> None:
        print(f"{'ok  ' if cond else 'FAIL'} icons: {name}{(' (' + detail + ')') if detail else ''}")
        if not cond:
            failures.append(f"icons: {name}")

    sub = sources[2].replace("icons/", "icons/sub/", 1)

    def make_tree(tree: str) -> None:
        for i, s in enumerate(sources):
            dst = sub if i == 2 else s
            os.makedirs(os.path.dirname(os.path.join(tree, dst)), exist_ok=True)
            for ext in (".dmi.toml", ".png"):
                shutil.copy2(os.path.join(ROOT, s + ext), os.path.join(tree, dst + ext))

    def outputs(tree: str) -> dict[str, bytes]:
        gen = os.path.join(tree, "icons", "gen")
        got = {}
        for dp, _d, files in os.walk(gen):
            for f in files:
                if f.endswith(".dmi"):
                    got[os.path.relpath(os.path.join(dp, f), gen).replace(os.sep, "/")] = read(os.path.join(dp, f)) or b""
        return got

    def regenerated(out: str) -> int:
        m = re.search(r"(\d+) regenerated", out)
        return int(m.group(1)) if m else 0

    with scratch("icons-") as tree, scratch("icons-seeded-") as tree2:
        make_tree(tree)
        nope = os.path.join(tree, "no-seed")

        def native(*extra: str, at: str = tree, seed: str = nope, store: str = "off") -> tuple[int, str]:
            # The machine-wide output store is off unless a case names a scratch one: the cases count regenerations.
            os.environ["DQ_ICON_SEED"], os.environ["DQ_ICON_CACHE"] = seed, store
            try:
                return run_native(binary, at, "icons", "--output", "icons/gen", *extra, "icons")
            finally:
                del os.environ["DQ_ICON_SEED"], os.environ["DQ_ICON_CACHE"]

        def check(name: str, want: int, at: str = tree) -> None:
            got = native("--check", at=at)[0]
            ok(name, got == want, f"--check exit {got}, want {want}")

        print(f"     icons: sources {', '.join(sources)}")
        check("nothing built yet", 10)
        code, out = native()
        ok("the first run regenerates every output", code == 0 and regenerated(out) == len(sources), out.strip())
        check("after a run", 0)
        first = outputs(tree)
        # Parity with the Python repack: the same description text, sheet size and pixels for every output.
        same = True
        for rel, data in first.items():
            ref_path = Path(tree, "py-ref.dmi")
            py_repack.repack(Path(tree, rel + ".toml"), out_path=ref_path)
            if compare_outputs.decode(ref_path.read_bytes()) != compare_outputs.decode(data):
                same = False
                print(f"     {rel}: native and Python outputs decode differently")
            ref_path.unlink()
        ok("native outputs decode to the Python repack's description and pixels", same and len(first) == len(sources),
           f"{len(first)} outputs")
        code, out = native()
        ok("a second run touches nothing", code == 0 and "up to date" in out and outputs(tree) == first, out.strip())

        shutil.rmtree(os.path.join(tree, "icons", "gen"))
        native()
        ok("two generations give identical bytes", outputs(tree) == first)

        png = os.path.join(tree, sources[0] + ".png")
        os.utime(png, None)
        check("a source touched (same bytes)", 10)
        code, out = native()
        ok("the touch costs a hash, not a repack", regenerated(out) == 0 and "1 re-hashed" in out, out.strip())
        check("after the touch is recorded", 0)
        with open(png, "ab") as fh:
            fh.write(b"\0")  # trailing bytes after IEND: a new input hash, the same pixels
        check("an icon changed", 10)
        code, out = native()
        ok("the changed icon is regenerated", regenerated(out) == 1 and outputs(tree) == first, out.strip())
        check("after the changed icon is repacked", 0)

        victim = os.path.join(tree, "icons", "gen", sources[1] + ".dmi")
        good = read(victim) or b""

        def tear(path: str, keep_stat: bool, all_zero: bool = False) -> None:
            """A lost write as a crash leaves it: a run of zero bytes (page-aligned when the file is big enough), same size."""
            st = os.stat(path)
            data = bytearray(read(path) or b"")
            if all_zero:
                data = bytearray(len(data))
            else:
                lo = (len(data) // 2) & ~0xFFF if len(data) > 3 * 4096 else len(data) // 3
                hi = min(lo + 4096, len(data) - 12)
                data[lo:hi] = bytes(hi - lo)
            with open(path, "wb") as fh:
                fh.write(bytes(data))
            if keep_stat:
                os.utime(path, ns=(st.st_atime_ns, st.st_mtime_ns))

        tear(victim, keep_stat=False)
        check("a torn output (zero hole, same size)", 10)
        code, out = native()
        ok("the torn output is regenerated", regenerated(out) == 1 and read(victim) == good, out.strip())
        tear(victim, keep_stat=False, all_zero=True)
        code, out = native()
        ok("an all-zero output is regenerated", regenerated(out) == 1 and read(victim) == good, out.strip())
        tear(victim, keep_stat=True)
        code, out = native()
        ok("a torn output that kept its size and mtime passes the stat check (what --verify is for)", regenerated(out) == 0,
           out.strip())
        code, out = native("--verify")
        ok("--verify finds it and regenerates it", regenerated(out) == 1 and read(victim) == good, out.strip())
        os.remove(victim)
        code, out = native()
        ok("a missing output is regenerated", regenerated(out) == 1 and read(victim) == good, out.strip())

        # Seeding: a second tree copies the first tree's outputs, except one whose bytes no longer match the seed's record.
        make_tree(tree2)
        with open(os.path.join(tree2, sources[0] + ".png"), "ab") as fh:
            fh.write(b"\0")  # the same input as the first tree's, which has the trailing byte too
        tear(victim, keep_stat=True)
        code, out = native(at=tree2, seed=os.path.join(tree, "icons", "gen"))
        ok("a seed copy of a corrupt file is rejected and that output regenerated",
           regenerated(out) == 1 and f"{len(sources) - 1} seeded" in out and "1 seed copies rejected" in out
           and outputs(tree2) == first, out.strip())
        native("--verify")  # repair the first tree's planted hole

        # The output store: the first tree's --verify publishes its outputs; a second tree with no outputs copies them all; a stored
        # file whose bytes no longer match the hash in its name is deleted and that output encoded again.
        store = os.path.join(tree, "store")
        code, out = native("--verify", store=store)
        ok("--verify publishes verified outputs to the output store", f"{len(sources)} verified outputs added" in out, out.strip())
        shutil.rmtree(os.path.join(tree2, "icons", "gen"))
        code, out = native(at=tree2, store=store)
        ok("a tree with no outputs copies them all from the store", f"{len(sources)} from the output store" in out
           and regenerated(out) == 0 and outputs(tree2) == first, out.strip())
        stored = [os.path.join(dp, f) for dp, _d, fs in os.walk(store) for f in fs if f.endswith(".dmi")]
        tear(sorted(stored)[0], keep_stat=True)
        shutil.rmtree(os.path.join(tree2, "icons", "gen"))
        code, out = native(at=tree2, store=store)
        ok("a corrupt stored output is rejected, deleted and encoded again",
           regenerated(out) == 1 and f"{len(sources) - 1} from the output store" in out and outputs(tree2) == first
           and "is corrupt; deleted" in out, out.strip())
        code, out = native(at=tree2, store=store)
        ok("the store holds the re-encoded output again", "up to date" in out and len(
            [f for _dp, _d, fs in os.walk(store) for f in fs if f.endswith(".dmi")]) == len(sources), out.strip())

        os.remove(os.path.join(tree, sub + ".dmi.toml"))
        check("a source removed", 10)
        code, out = native()
        ok("the removed source's output is pruned", "1 stale pruned" in out, out.strip())
        check("after the stale output is pruned", 0)
        stray = os.path.join(tree, "icons", "gen", "icons", "stray.dmi")
        with open(stray, "wb") as fh:
            fh.write(b"x")
        check("an output without a source", 10)
        native()
        ok("the stray output is swept", not os.path.exists(stray))
        check("after the sweep", 0)
        os.environ["DQ_ICON_FORCE_HASH"] = "1"
        check("DQ_ICON_FORCE_HASH=1 hashes everything and finds nothing to do", 0)
        del os.environ["DQ_ICON_FORCE_HASH"]

        # The Python fallback (for a compiler that predates the native repack) rewrites outputs with Pillow; the native step then
        # sees bytes that differ from its record and writes the canonical ones back.
        shutil.copytree(os.path.join(ROOT, "tools", "dq_icons"), os.path.join(tree, "tools", "dq_icons"))
        shutil.copytree(os.path.join(ROOT, "tools", "dmi"), os.path.join(tree, "tools", "dmi"))
        open(os.path.join(tree, "tools", "__init__.py"), "w").close()
        env = dict(os.environ, DQ_ICON_NO_PARENT_WATCH="1", DQ_ICON_SEED=nope, DQ_ICON_FORCE_HASH="1")
        r = subprocess.run([sys.executable, "-m", "tools.dq_icons.build_step", "--output", "icons/gen", "icons"], cwd=tree,
                           capture_output=True, text=True, env=env, **HIDDEN)
        ok("the Python fallback still repacks", r.returncode == 0, (r.stdout + r.stderr).strip())
        check("after the Python fallback rewrote the outputs", 10)
        code, out = native()
        want = {k: v for k, v in first.items() if not k.startswith(sub)}
        ok("the native step restores the canonical bytes", code == 0 and outputs(tree) == want, out.strip())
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
