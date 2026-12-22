"""Measure real changes to a test procedure under CPU pressure through the normal build.

Run from the checkout root with Python 3, --logs outside the checkout and
--apply-test-edits. The first sample reflects the existing daemon/cache state.
For process-cold results use a fresh private compiler namespace. Never remove
a shared cache. Set NATIVE_COMPILER and DMBC_DEV_DIR to pin a built compiler.
"""
import argparse
import json
import uuid
from contextlib import contextmanager
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time


@contextmanager
def pressure(count, *, timeout=900):
    workers = []
    try:
        for _ in range(count):
            workers.append(subprocess.Popen([
                sys.executable, "-B", "-c",
                f"import time,zlib;b=bytes(128*1024);end=time.monotonic()+{int(timeout)}\n"
                "while time.monotonic()<end:zlib.crc32(b)",
            ], creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)))
        yield workers
    finally:
        for worker in workers:
            if worker.poll() is None:
                worker.terminate()
            worker.wait()


def replace(path, expected, updated):
    if expected == updated:
        return
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        tmp.write(updated)
    pending = Path(tmp.name)
    try:
        shutil.copymode(path, pending)
        if path.read_bytes() != expected:
            raise RuntimeError(f"Concurrent edit to {path}. Keeping it intact.")
        os.replace(pending, path)
    finally:
        pending.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--logs", type=Path, required=True)
    parser.add_argument("--workers", type=int, default=6)
    parser.add_argument("--apply-test-edits", action="store_true", required=True)
    parser.add_argument("--edit-first", action="store_true")
    parser.add_argument("--first-value", type=int, default=1001)
    parser.add_argument("--live", action="store_true", help="exercise delta-only delivery for middle edits")
    args = parser.parse_args()
    if not 0 <= args.workers <= (os.cpu_count() or 1):
        parser.error("Choose a worker count between zero and the logical CPU count")
    if args.logs.resolve().is_relative_to(Path.cwd()):
        parser.error("Use an external directory for logs")
    source = Path("code/tests/unit_tests/p2_food_behaviour.dm")
    # A fresh station populated more than 4 GiB in temporary writes before the
    # next between-sample guard ran. Check before modifying the checkout.
    if shutil.disk_usage(source.parent).free < 7 * 1024**3:
        parser.error("Reserve at least 7 GiB for the first build and cache publication")
    original = last = source.read_bytes()
    token = b"\treturn 1000"
    if original.count(token) != 1 or b"/obj/item/p2_hot_probe/is_hot()" not in original:
        parser.error("The test procedure has changed")
    args.logs.mkdir(parents=True, exist_ok=False)
    (args.logs / "source.original").write_bytes(original)
    bash = shutil.which("bash")
    if not bash:
        parser.error("Bash is required")
    if not 1001 <= args.first_value <= 9997:
        parser.error("Use a four-digit first value above 1000")
    samples = [*range(args.first_value, args.first_value + 3), 1000]
    if not args.edit_first:
        samples.insert(0, 1000)
    manifest = Path("fluffstation.test.bench.dmb-pair.json")
    acknowledged = None
    image = None
    with pressure(args.workers) as workers:
        try:
            for i, value in enumerate(samples):
                if shutil.disk_usage(source.parent).free < 2200000000:
                    raise RuntimeError("Insufficient disk space")
                start = time.perf_counter()
                new = original.replace(token, b"\treturn %d" % value)
                replace(source, last, new)
                last = new
                log = args.logs / f"edit-{i}.log"
                env = os.environ.copy()
                env["DMBC_BENCHMARK_OUTPUT"] = "1"
                env.pop("DMBC_LIVE_BASE", None)
                live = args.live and 0 < i < len(samples) - 1
                if live:
                    receipt = manifest.read_bytes()
                    pair = json.loads(receipt)
                    if image is None:
                        image = Path("fluffstation.test.bench.dmb").read_bytes()
                    nonce = uuid.uuid4().hex
                    base = acknowledged if acknowledged is not None else pair["dmb_hash"]
                    env["DMBC_LIVE_BASE"] = f"{base}:{pair['rsc_hash']}:{pair['rsc_bytes']}:{nonce}"
                # Use one non-seekable stream for compiler diagnostics and
                # wrapper output. Separate inherited Windows file handles
                # can otherwise overwrite the end of the compiler report.
                command = [bash, "tools/build/build.sh", "prewarm", "--prewarm-variant=test"]
                with log.open("wb") as stream, subprocess.Popen(
                    command, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                ) as build:
                    assert build.stdout is not None
                    while block := build.stdout.read1(64 * 1024):
                        stream.write(block)
                        stream.flush()
                    if build.wait():
                        raise subprocess.CalledProcessError(build.returncode, command)
                elapsed = time.perf_counter() - start
                text = log.read_text(errors="replace")
                if source.read_bytes() != new:
                    raise RuntimeError(f"Probe changed during {log}")
                if (i or args.edit_first) and re.search(r"native incremental output: changed_bodies=0\b", text):
                    raise RuntimeError(f"Another build already consumed the edit in {log}")
                if any(w.poll() is not None for w in workers):
                    raise RuntimeError("Load workers exited during the sample")
                if live:
                    artifact = Path(".dmbc") / f"live-{nonce}.delta"
                    payload = artifact.read_bytes()
                    if (payload[:8] != b"RDDIFF01" or int.from_bytes(payload[8:24], "little") != base
                            or manifest.read_bytes() != receipt or "canonical publication skipped" not in text):
                        raise RuntimeError(f"Invalid direct handoff in {log}")
                    head = int.from_bytes(payload[40:48], "little")
                    tail = int.from_bytes(payload[48:56], "little")
                    if len(payload) < 56 or head + tail > len(image):
                        raise RuntimeError(f"Invalid delta extent in {log}")
                    image = image[:head] + payload[56:] + image[len(image) - tail:]
                    acknowledged = int.from_bytes(payload[24:40], "little")
                    artifact.replace(args.logs / f"edit-{i}.delta")
                    if acknowledged == base:
                        raise RuntimeError("Expected a changed image")
                elif "fluffstation.test.bench.dmb - 0 errors" not in text:
                    raise RuntimeError(f"Missing success report in {log}")
                elif image is not None:
                    undo = Path("fluffstation.test.bench.dmb-delta").read_bytes()
                    if undo[:8] != b"RDDIFF01" or int.from_bytes(undo[8:24], "little") != acknowledged:
                        raise RuntimeError("Canonical undo did not continue the live chain")
                    head = int.from_bytes(undo[40:48], "little")
                    tail = int.from_bytes(undo[48:56], "little")
                    rebuilt = image[:head] + undo[56:] + image[len(image) - tail:]
                    if rebuilt != Path("fluffstation.test.bench.dmb").read_bytes():
                        raise RuntimeError("Chained reload differs from the canonical DMB")
                    print("Chained reload matches canonical DMB byte for byte", flush=True)
                print(i, value, round(elapsed, 3), re.findall(r"native compile: [^\n]{1,96}", text)[-1:], flush=True)
        finally:
            replace(source, last, original)


if __name__ == "__main__":
    main()
