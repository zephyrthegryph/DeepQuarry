"""Run from the repository root with --apply-test-edits and a fresh external log directory."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import uuid

from bench_compiler_edits import pressure, replace


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply-test-edits", action="store_true", required=True)
    parser.add_argument("--logs", type=Path, required=True)
    parser.add_argument("--workers", type=int, default=6)
    parser.add_argument("--compiler-profile", choices=["dev-fast", "release", "local-native"],
                        default="dev-fast", help="local-native targets this CPU and must stay on this machine")
    args = parser.parse_args()
    root = args.logs.resolve()
    if root.is_relative_to(Path.cwd()) or not 0 <= args.workers <= (os.cpu_count() or 1):
        parser.error("Use a fresh external directory and a valid worker count")
    root.mkdir(parents=True, exist_ok=False)
    source = Path("code/tests/unit_tests/p2_food_behaviour.dm")
    original = last = source.read_bytes()
    if original.count(b"\treturn 1000") != 1:
        parser.error("Missing unique test probe")
    edited = original.replace(b"\treturn 1000", b"\treturn 6111")
    (root / "source.original").write_bytes(original)
    env = dict(os.environ, DMB_DAEMON_NAMESPACE="ready" + uuid.uuid4().hex,
               DMB_DAEMON_IDLE_EXIT_SECS="120", DMB_CACHE_DIR=str(root / "cache"))
    rows = []
    with pressure(args.workers, timeout=3600) as load:
        try:
            for phase, variant, data in [
                ("first", "test", original), ("warm", "test", original),
                ("edit", "test", edited), ("switch", "production", edited),
                ("return", "test", edited), ("undo", "test", original),
            ]:
                replace(source, last, data)
                last = data
                dest = root / phase
                log = root / (phase + ".log")
                start = time.monotonic()
                with log.open("wb") as stream:
                    subprocess.run([sys.executable, "-B", "tools/build/native_ready.py", dest,
                                    "--variant", variant, "--compiler-profile", args.compiler_profile],
                                   stdout=stream, stderr=subprocess.STDOUT,
                                   check=True, env=env)
                elapsed = time.monotonic() - start
                if source.read_bytes() != data or any(w.poll() is not None for w in load):
                    raise RuntimeError("Probe changed or CPU pressure ended")
                report = json.loads(log.read_text().splitlines()[-1])
                meta = json.loads((dest / "program.target.json").read_text())
                row = dict(phase=phase, wall=round(elapsed, 3), image=meta["image"],
                           archive=meta["archive"], **report["seconds"])
                print(row, flush=True)
                rows.append(row)
                (root / "results.json").write_text(json.dumps(rows, indent=2))
        finally:
            replace(source, last, original)
    ids = [(row["image"], row["archive"]) for row in rows]
    if not (ids[0] == ids[1] == ids[5] and ids[2] == ids[4] and len(set(ids)) == 3):
        raise RuntimeError("Unexpected image identity across build variants")


if __name__ == "__main__":
    main()
