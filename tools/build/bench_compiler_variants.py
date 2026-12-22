"""Run via build.sh compiler-variants. Isolated Git worktrees without a live server."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from contextlib import ExitStack
import hashlib
import json
import os
import re
import shutil
import subprocess
import time
import uuid

from bench_compiler_edits import pressure

project = Path.cwd().resolve()
native = os.environ.get("DMBC_NATIVE_MATRIX") == "1"
if not __debug__:
    raise RuntimeError("The benchmark requires enabled correctness assertions")
root = Path(os.environ["DMBC_BENCH_DIR"]).resolve()
source_compiler = Path(os.environ["NATIVE_COMPILER"]).resolve(strict=True)
if root.is_relative_to(project) or (os.name == "nt" and root.drive.lower() != "e:"):
    raise ValueError("Use a new external benchmark directory on E:")
root.mkdir(parents=True)
# Keep the compiler fixed throughout a run. A private daemon may survive
# long enough for Windows to deny Cargo's next executable replacement.
compiler = root / source_compiler.name
shutil.copy2(source_compiler, compiler)
env = dict(
    os.environ,
    DMB_DAEMON_NAMESPACE="matrix" + uuid.uuid4().hex,
    DMB_CACHE_DIR=str(root / "cache"),
    DMB_DAEMON_IDLE_EXIT_SECS="60",
)
variants = dict(
    production=["CBT"],
    test=["CBT", "CIBUILDING", "CITESTING", "DEBUG"],
    full=["CBT", "CIBUILDING", "CITESTING", "DEBUG", "CITESTING_FULL_MAP"],
)
sample = Path("code/tests/unit_tests/p2_food_behaviour.dm").read_text(encoding="utf8")
body = re.search(r"/obj/item/p2_hot_probe/is_hot\(\)\s+return 1000", sample).group()
source = """/obj/item/proc/is_hot()
    return 0
#ifdef CITESTING
#define MARKER 17
#ifdef CITESTING_FULL_MAP
/proc/map_kind()
    return 2
#else
/proc/map_kind()
    return 1
#endif
#else
#define MARKER 13
#endif
/proc/conditional()
    return MARKER
#undef MARKER
""" + "".join(f"/proc/p{i}()\n    return {i}\n" for i in range(1024))


def git(*args):
    subprocess.run(["git", "worktree", *args], check=True, cwd=project)


def cleanup(tree):
    if (
        tree.resolve() != tree
        or tree.parent != root
        or not re.fullmatch(r"w[0-9]+", tree.name)
    ):
        raise RuntimeError(f"Unexpected worktree {tree}")
    git("remove", "--force", tree)


def file_digest(path):
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def native_digest(bundle):
    manifest = (bundle / "program.rdpack").read_bytes()
    descriptor = json.loads((bundle / "program.target.json").read_text(encoding="utf8"))
    assert descriptor["version"] == 1
    assert descriptor["image"] == hashlib.sha256(manifest).hexdigest()
    assert manifest[:8] == b"RDPAGE01" and len(manifest) >= 44
    assert hashlib.sha256(manifest[:-32]).digest() == manifest[-32:]
    assert (len(manifest) - 44) % 37 == 0
    pages = bundle / ".rdpages"
    packed = (pages / "proc-00000000.bin").exists()
    procedure = 0
    segment = None
    for i in range(12, len(manifest) - 32, 37):
        key = manifest[i + 5 : i + 37].hex()
        length = int.from_bytes(manifest[i + 1 : i + 5], "little")
        if manifest[i] == 3 and packed:
            if procedure % 32 == 0:
                if segment is not None:
                    assert segment.read(1) == b""
                    segment.close()
                segment = (pages / f"proc-{procedure // 32:08x}.bin").open("rb")
            payload = segment.read(length)
            assert len(payload) == length
            assert hashlib.sha256(payload).hexdigest() == key
            procedure += 1
        else:
            page = pages / key
            assert page.stat().st_size == length
            assert file_digest(page) == key
    if segment is not None:
        assert segment.read(1) == b""
        segment.close()
    archive = file_digest(bundle / "program.rsc")
    assert descriptor["archive"] == archive
    return manifest[-32:].hex() + archive


def timings(log):
    # Wall time is measured by the parent, admission and build are the
    # compiler's own counters. Nullable when testing an older compiler.
    def metric(name):
        values = re.findall(r"\b" + name + r"=([0-9.]+)(?:s|GB)", log)
        return float(values[-1]) if values else None

    delivery = re.search(
        r"native bundle: pages=(\d+)(?: reused=(\d+))? image_bytes=(\d+) asset_bytes=(\d+)",
        log,
    )
    pages = re.search(r"native procedure pages: encoded=(\d+) skipped=(\d+)", log)
    archive = re.search(r"native archive: linked=(\w+) digest_reused=(\w+)", log)
    # CPU is cumulative process time. Interpret only for isolated daemon
    # execution. Queue time and elapsed time are independent of this value.
    cpu = {
        key: float(value)
        for key, value in re.findall(
            r"detail rmark ([^:\n]+): [0-9.]+s cpu=([0-9.]+)s", log
        )
    }
    batches = re.findall(r"native active includes: files=(\d+) elapsed=([0-9.]+)s", log)
    return dict(
        process_cpu=cpu,
        active_includes=sum(int(files) for files, _ in batches),
        include_seconds=sum(float(seconds) for _, seconds in batches),
        shared_graph_candidate="frontend shared graph: candidate" in log,
        graph_handoff="dmbd memory admission: sibling declaration lease" in log,
        compacted_hosts=log.count("dmbd admission: preserved frontend"),
        graph_restored="frontend stored tree: restored (" in log,
        dropped_session="released idle session" in log,
        proc_encoded=int(pages[1]) if pages else None,
        proc_skipped=int(pages[2]) if pages else None,
        archive_linked=archive[1] == "true" if archive else None,
        digest_reused=archive[2] == "true" if archive else None,
        created=int(delivery[1]) if delivery else None,
        reused=int(delivery[2] or 0) if delivery else None,
        image_bytes=int(delivery[3]) if delivery else None,
        archive_bytes=int(delivery[4]) if delivery else None,
        native=native,
        timeline={
            k: float(t) for k, t in re.findall(r"detail rmark ([^:]+): ([0-9.]+)s", log)
        },
        stages={
            key: metric(key)
            for key in (
                "input_preparation",
                "frontend",
                "resources_maps",
                "linking_inputs",
                "compilation",
                "publication",
            )
        },
        compiler=metric("wall"),
        queue=metric("admission_wait"),
        peak_gb=metric("peak"),
        patch="native compile: patch" in log or "relink=false" in log,
        native_stages={k: float(t) for k,t in re.findall(
            r"detail mark rd\.(\w+): ([0-9.]+)s", log
        )},
    )


def check_station_delta(base, revision):
    """The probe changes one numeric literal without rebinding any other page."""

    def entries(bundle):
        data = (bundle / "program.rdpack").read_bytes()
        return [data[i : i + 37] for i in range(12, len(data) - 32, 37)]

    changed = [
        (i, old[0], new[0])
        for i, (old, new) in enumerate(
            zip(entries(base), entries(revision), strict=True)
        )
        if old != new
    ]
    assert len(changed) == 1 and changed[0][1:] == (3, 3), changed[:10]
    assert (base / "program.rsc").stat().st_size == (
        revision / "program.rsc"
    ).stat().st_size
    return changed[0][0]


def station_matrix():
    env["DMB_TIMINGS_DETAIL"] = "1"
    # Materialize generated sources from one checkout snapshot, including local
    # edits. Never link files back into the developer's writable checkout.
    with ExitStack() as stack:
        scale = int(os.environ.get("DMBC_WORKTREE_COUNT", "0"))
        if scale and (not 2 <= scale <= 8 or not native or os.environ.get("DMBC_PRODUCTION_MATRIX") != "1"):
            raise ValueError("Worktree scaling requires 2–8 native production trees")
        trees = [root / f"w{i}" for i in range(scale or 2)]
        # Only the first tree copies assets. The second hard-links the same
        # files. Reserve space before the copy and check the compile floor
        # again before every request.
        if shutil.disk_usage(root).free < 12 * 1024**3:
            raise RuntimeError("Insufficient space for station benchmark")
        for i, tree in enumerate(trees):
            git("add", "--detach", "--no-checkout", tree, "HEAD")
            stack.callback(cleanup, tree)
            origin = project if i == 0 else trees[0]
            for name in [
                "code",
                "maps",
                "icons",
                "sound",
                "interface",
                "html",
                "strings",
                "config",
                "news_articles",
                "tgui/public",
                "tools/ci/generated",
            ]:
                if name == "tools/ci/generated" and not (origin / name).is_dir():
                    continue
                shutil.copytree(
                    origin / name,
                    tree / name,
                    copy_function=shutil.copyfile if i == 0 else os.link,
                )
            shutil.copyfile(origin / "fluffstation.dme", tree / "fluffstation.dme")
        # Separate frontend measurement. Never report a probe as a station build.
        if os.environ.get("RD_INDEX_MATRIX") == "1":
            env.update(RD_INDEX_ROOT=str(root), RAYON_NUM_THREADS="8")
            with pressure(6, timeout=1200) as load:
                subprocess.run(
                    [Path(os.environ["RD_INDEX_TEST"]).resolve(strict=True),
                     "--ignored", "--nocapture", "--exact", "station_pair"],
                    cwd=project, env=env, check=True, timeout=1100,
                )
                assert all(worker.poll() is None for worker in load)
            return

        # An opt-in production pair for a connected RustyDream reload test.
        # The test-only probe does not exist in a production image.
        production = os.environ.get("DMBC_PRODUCTION_MATRIX") == "1"
        probe = Path(
            "code/content/client/preferences/types/character/size_voice.dm"
            if production
            else "code/tests/unit_tests/p2_food_behaviour.dm"
        )
        initial = 42500 if production else 1000
        edits = (43000, 43500) if production else (6111, 6222)
        needle = f"\treturn {initial}".encode()
        original = (trees[0] / probe).read_bytes()
        assert original.count(needle) == 1

        def compile_one(args):
            index, variant, edit = args
            tree = trees[index]
            source_file = tree / probe
            tmp = source_file.with_suffix(".edit")
            body = original.replace(needle, f"\treturn {edit}".encode())
            if structural and index == 0:
                body += b"\n/proc/rd_matrix_layout_probe(n)\n\treturn n + 24\n"
            tmp.write_bytes(body)
            tmp.replace(source_file)
            if shutil.disk_usage(root).free < 6 * 1024**3:
                raise RuntimeError("Insufficient space for station compile")
            cmd = [
                compiler,
                "compile",
                tree / "fluffstation.dme",
                "--progress",
                "--workers",
                os.environ.get("DMBC_MATRIX_WORKERS", "4"),
            ]
            cmd.extend("-D" + key for key in variants[variant])
            bundle = root / f"bundle-{index}-{len(results)}"
            if native:
                cmd.extend(["--native-bundle", bundle])
            log = root / f"station-{index}-{variant}-{edit}-{len(results)}.log"
            start = time.monotonic()
            with log.open("wb") as stream:
                result = subprocess.run(
                    cmd,
                    cwd=root,
                    env=env,
                    stdout=stream,
                    stderr=subprocess.STDOUT,
                    timeout=420,
                )
            seconds = time.monotonic() - start
            if result.returncode:
                raise RuntimeError(log.read_text(errors="replace")[-1200:])
            if native:
                assert not (tree / "fluffstation.dmb").exists()
                digest = native_digest(bundle)
                if edit != initial and not scale:
                    base = root / f"bundle-{index}-{len(results) - 2}"
                    assert results[-2 + index]["digest"][-64:] == digest[-64:]
                    print("Changed procedure page", check_station_delta(base, bundle))
                # Preserve native revisions for cold-load and rollback tests.
                # Their read-only archives may share a store inode. Never
                # clear permissions to delete a single link on Windows.
            else:
                digest = file_digest(tree / "fluffstation.dmb")
            return dict(
                index=index,
                variant=variant,
                edit=edit,
                seconds=seconds,
                digest=digest,
                **timings(log.read_text(errors="replace")),
            )

        structural = False
        results = []
        if scale:
            # Compare the first use of each checkout with edits submitted all
            # at once. Keep the same daemon namespace across every phase.
            def resident_mib():
                for proc in Path("/proc").glob("[0-9]*"):
                    try:
                        if (proc / "exe").resolve() == compiler and b"--serve-daemon" in (proc / "cmdline").read_bytes().split(b"\0"):
                            fields = (proc / "status").read_text()
                            return int(re.search(r"VmRSS:\s+(\d+)", fields)[1]) / 1024
                    except (OSError, TypeError):
                        continue
                return None

            def save(phase, rows, start):
                elapsed = time.monotonic() - start
                rss = resident_mib()
                for row in rows:
                    row.update(phase=phase, resident_mib=rss, batch_with_validation=elapsed)
                results.extend(rows)
                (root / "results.json").write_text(json.dumps(results, indent=1))
                print(phase, rss, [(x["index"], round(x["seconds"], 2), x["queue"], x["proc_encoded"]) for x in rows], flush=True)

            with pressure(6, timeout=5400) as load, ThreadPoolExecutor(scale) as pool:
                for i in range(scale):
                    started = time.monotonic()
                    row = compile_one((i, "production", initial))
                    if i:
                        assert row["digest"] == results[0]["digest"]
                    save("first", [row], started)
                    if os.environ.get("RD_COLD_ONLY") == "1":
                        return
                for phase in ("edit", "undo"):
                    started = time.monotonic()
                    base = len(results)
                    batch = list(pool.map(compile_one, [
                        (i, "production", initial + i + 1 if phase == "edit" else initial)
                        for i in range(scale)
                    ]))
                    if phase == "edit":
                        assert len({r["digest"] for r in batch + results[:1]}) == scale + 1
                        for i, row in enumerate(batch):
                            assert row["digest"][-64:] == results[0]["digest"][-64:]
                            check_station_delta(root / f"bundle-{i}-{i}", root / f"bundle-{i}-{base}")
                    else:
                        assert all(r["digest"] == results[0]["digest"] for r in batch)
                    save(phase, batch, started)
                for phase, variant in [("switch", "test"), ("return", "production"), ("peer", "production")]:
                    started = time.monotonic()
                    row = compile_one((int(phase == "peer"), variant, initial))
                    assert (row["digest"] == results[0]["digest"]) == (phase != "switch")
                    save(phase, [row], started)
                # Alternate while changing the common production source. A
                # parked configuration must validate edits made in its absence.
                test_digest = results[-3]["digest"]
                for phase, variant, value, expected in (
                    ("test-edit", "test", initial + 1, None),
                    ("prod-edit", "production", initial + 1, results[scale]["digest"]),
                    ("test-undo", "test", initial, test_digest),
                    ("prod-undo", "production", initial, results[0]["digest"]),
                ):
                    started = time.monotonic()
                    row = compile_one((0, variant, value))
                    if expected is None:
                        assert row["digest"] != test_digest
                    else:
                        assert row["digest"] == expected
                    save(phase, [row], started)
                if os.environ.get("RD_FULL_SWITCH") == "1":
                    started = time.monotonic()
                    full = compile_one((0, "full", initial))
                    assert full["digest"] not in (test_digest, results[0]["digest"])
                    save("full", [full], started)
                    for variant, expected in (("test", test_digest), ("full", full["digest"]),
                                              ("production", results[0]["digest"])):
                        started = time.monotonic()
                        row = compile_one((0, variant, initial))
                        assert row["digest"] == expected
                        save("resume-" + variant, [row], started)
                if os.environ.get("RD_STRUCTURE_MATRIX") == "1":
                    for structural in (True, False):
                        started = time.monotonic()
                        row = compile_one((0, "production", initial))
                        assert (row["digest"] != results[0]["digest"]) == structural
                        assert row["digest"][-64:] == results[0]["digest"][-64:]
                        save("add-proc" if structural else "drop-proc", [row], started)
                        if structural and (runtime := os.environ.get("RD_VERIFY_STRUCTURE")):
                            # Verification is outside the timed request. Preserve
                            # the daemon's current and undo generations intact.
                            reference = root / "clean-structure"
                            edited = root / f"bundle-0-{len(results) - 1}"
                            cmd = [compiler, "compile", trees[0] / "fluffstation.dme",
                                   "--no-daemon", "--workers", os.environ.get("DMBC_MATRIX_WORKERS", "4"),
                                   *("-D" + key for key in variants["production"]),
                                   "--native-bundle", reference]
                            with (root / "structure-equivalence.log").open("wb") as stream:
                                subprocess.run(cmd, cwd=root, env=env, stdout=stream,
                                               stderr=subprocess.STDOUT, check=True, timeout=420)
                                assert native_digest(reference)[-64:] == row["digest"][-64:]
                                subprocess.run([runtime, "image-diff", reference / "program.rdpack",
                                                edited / "program.rdpack"], cwd=root, env=env,
                                               stdout=stream, stderr=subprocess.STDOUT,
                                               check=True, timeout=420)
                assert all(w.poll() is None for w in load)
            return
        # Six batches, up to 420 seconds each. Preserve the load for the
        # last batch even when admission serialized the previous compiles.
        with pressure(6, timeout=3000) as load, ThreadPoolExecutor(2) as pool:
            for variant in (("production",) if production else ("test", "full")):
                baseline = None
                for values in [(initial, initial), edits, (initial, initial)]:
                    batch = list(
                        pool.map(
                            compile_one, [(i, variant, e) for i, e in enumerate(values)]
                        )
                    )
                    assert all(w.poll() is None for w in load)
                    print(
                        [
                            (
                                x["index"],
                                x["variant"],
                                x["edit"],
                                round(x["seconds"], 3),
                                x["queue"],
                                x["patch"],
                            )
                            for x in batch
                        ],
                        flush=True,
                    )
                    results.extend(batch)
                    (root / "results.json").write_text(
                        json.dumps(results, indent=1), encoding="utf8"
                    )
                    if values[0] == initial:
                        assert batch[0]["digest"] == batch[1]["digest"]
                        if baseline is None:
                            baseline = batch[0]["digest"]
                            if os.environ.get("RD_COLD_ONLY") == "1":
                                return
                        assert baseline == batch[0]["digest"]
                        if variant == "full":
                            assert baseline != results[0]["digest"], (
                                "test map did not switch"
                            )
                    else:
                        assert (
                            len({baseline, batch[0]["digest"], batch[1]["digest"]}) == 3
                        )

            if native and os.environ.get("RD_STRUCTURE_MATRIX") == "1":
                for structural in (True, False):
                    batch = list(pool.map(compile_one, [(i, variant, initial) for i in (0, 1)]))
                    assert all(w.poll() is None for w in load)
                    assert batch[1]["digest"] == baseline
                    assert batch[0]["digest"][-64:] == baseline[-64:]
                    assert (batch[0]["digest"] != baseline) == structural
                    print("New method" if structural else "Method undo",
                          [round(x["seconds"], 3) for x in batch], flush=True)
                    results.extend(batch)
                    (root / "results.json").write_text(
                        json.dumps(results, indent=1), encoding="utf8"
                    )
            if native and os.environ.get("RD_ASSET_MATRIX") == "1":
                # Detach the hard link before changing one checkout. The sibling
                # must keep its archive, and undo must restore the entire bundle.
                target = trees[0] / "sound/AI/preamble.ogg"
                temporary = target.with_suffix(".edit")
                saved = target.read_bytes()
                for data in [(target.parent / "airlockin.ogg").read_bytes(), saved]:
                    temporary.write_bytes(data)
                    temporary.replace(target)
                    batch = list(pool.map(compile_one, [(i, variant, initial) for i in (0, 1)]))
                    assert all(w.poll() is None for w in load)
                    assert batch[1]["digest"] == baseline
                    if data == saved:
                        assert batch[0]["digest"] == baseline
                    else:
                        assert batch[0]["digest"][-64:] != baseline[-64:]
                    print("Asset undo" if data == saved else "Asset change",
                          [round(x["seconds"], 3) for x in batch], flush=True)
                    results.extend(batch)
                    (root / "results.json").write_text(
                        json.dumps(results, indent=1), encoding="utf8"
                    )

        if native and os.environ.get("RD_STRUCTURE_MATRIX") == "1":
            # Compare against the exact sources after all undo assertions,
            # even if the developer edits the main checkout during the run.
            # This happens outside both the timers and the load interval.
            shutil.copytree(trees[0], root / "verified-inputs",
                            ignore=shutil.ignore_patterns(".git"), copy_function=os.link)


def run(job):
    index, variant, edit, mode = job
    tree = root / f"w{index}"
    out = tree / "out"
    out.mkdir(exist_ok=True)
    (tree / "edit.dm").write_text(
        body.replace("1000", str(edit)) + "\n", encoding="utf8"
    )
    image = root / "images" / f"{index}-{variant}.rdpack"
    bundle = root / f"native-{index}-{len(rows)}"
    cmd = [compiler, "compile"]
    if native:
        cmd.extend(["--native-bundle", bundle])
    else:
        cmd.extend(["--artifact-directory", out])
    if mode == "image" and not native:
        cmd.extend(["--emit-image", image])
    cmd.extend("-D" + key for key in variants[variant])
    cmd.append(tree / "fixture.dme")
    start = time.monotonic()
    result = subprocess.run(
        cmd,
        cwd=root,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        timeout=120,
    )
    elapsed = time.monotonic() - start
    log = result.stdout.decode(errors="replace")
    (root / f"{len(rows)}-{index}-{variant}-{edit}-{mode}.log").write_text(
        log, encoding="utf8"
    )
    if result.returncode:
        raise RuntimeError(log[-1200:])
    if native:
        digest = native_digest(bundle)
        assert not (tree / "fixture.dmb").exists()
    else:
        digest = file_digest(out / "fixture.dmb")
    if mode == "image" and not native:
        assert image.read_bytes()[:8] == b"RDPAGE01"
    return dict(
        index=index,
        variant=variant,
        edit=edit,
        mode=mode,
        seconds=elapsed,
        digest=digest,
        **timings(log),
    )


if os.environ.get("DMBC_STATION_MATRIX") == "1":
    station_matrix()
    raise SystemExit(0)

(root / "images").mkdir()
rows = []
with ExitStack() as stack:
    for i in range(16):
        tree = root / f"w{i}"
        git("add", "--detach", "--no-checkout", tree, "HEAD")
        stack.callback(cleanup, tree)
        (tree / "fixture.dme").write_text(
            '#include "base.dm"\n#include "edit.dm"\n', encoding="utf8"
        )
        (tree / "base.dm").write_text(source, encoding="utf8")
    with pressure(6) as load, ThreadPoolExecutor(4) as pool:
        for count in [1, 4, 8, 16]:
            for variant in variants:
                for mode, offset in [("image", 0), ("edit", 1), ("undo", 0)]:
                    batch = list(
                        pool.map(
                            run,
                            [
                                (i, variant, 1000 + i * 10 + offset, mode)
                                for i in range(count)
                            ],
                        )
                    )
                    rows.extend(batch)
                    assert all(w.poll() is None for w in load)
                    assert len({x["digest"] for x in batch}) == count
                    for row in batch:
                        prev = [
                            x for x in rows[: -len(batch)] if x["index"] == row["index"]
                        ]
                        for old in prev:
                            if (
                                row["edit"] == old["edit"]
                                and row["variant"] == old["variant"]
                            ) != (row["digest"] == old["digest"]):
                                raise RuntimeError(f"incorrect build {old}, {row}")
                    print(
                        count,
                        variant,
                        mode,
                        round(max(x["seconds"] for x in batch), 3),
                        flush=True,
                    )
                    (root / "results.json").write_text(
                        json.dumps(rows, indent=1), encoding="utf8"
                    )
