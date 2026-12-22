"""Validate RustyDream region_evidence cycle records and the final test result."""
import argparse
import json
import re
from pathlib import Path


def check(directory: Path, cycles: int) -> None:
    if cycles < 2:
        raise ValueError("Need at least two cycles to prove reuse")
    level = None
    for i in range(1, cycles + 1):
        row = json.loads((directory / f"cycle-{i}.json").read_bytes())
        if level is None:
            level = row["z"]
        failures = []
        if row["cycle"] != i or row["z"] != level or not row["pooled"]:
            failures.append("backing level not pooled or reused")
        substrate = row["level"]
        if not substrate["turfs"] or any(substrate[k] for k in ("not_space", "not_space_area", "movables")):
            failures.append(f"level not cleared {substrate}")
        if row["expedition"]["teardown"] or row["expedition"]["free_z"].count(level) != 1:
            failures.append("level pool inconsistent")
        count = re.search(r"retirements: (\d+)", row["retire_report"])
        if not row["retire_status"].startswith("reusable") or not count or int(count[1]) < i:
            failures.append("native retirement failed " + row["retire_status"][:160])
        for key in ("body", "keyed"):
            actor = row[key]
            if not actor["live"] or actor["z_is_released"] or not actor["on_turf"]:
                failures.append(f"{key} not evacuated")
        held = row["held_list"]
        if row["keyed"]["locker_live"] or held["live"] or held["deleted"] or not held["null"]:
            failures.append("locker or machinery references not cleared")
        kit = row["kit"]
        if not kit or not kit["live"] or not kit["with_body"]:
            failures.append("carried product lost")
        for key in ("slots_dangling", "slots_on_level", "stale_reverse_rows", "init_open"):
            if row["audit"][key]:
                failures.append(f"nonzero {key}")
        if not row["registries"]:
            failures.append("no registry evidence")
        for registry, counts in row["registries"].items():
            if counts[3]:
                failures.append(f"{registry} still references retired level")
        for key in ("live", "registered", "infrastructure", "doors", "furnishings", "crew"):
            if not row["bystander"][key]:
                failures.append(f"bystander lost {key}")
        if failures:
            raise ValueError(f"cycle {i}: {', '.join(failures)}")
        print(f"cycle {i} z{level} released in {row['release_call_us']} us, pooled after {row['pooled_after_ds']} ds")
    log = (directory / "run.log").read_text(encoding="utf-8-sig", errors="replace")
    if "timed out false" not in log or "timed out true" in log:
        raise ValueError("RustyDream did not finish within its deadline")
    if re.findall(r"\[census\] whole run: (\d+) runtime errors", log) != ["0"]:
        raise ValueError("Missing clean whole-run census (including caught errors)")
    results = json.loads((directory / "tests.json").read_bytes())
    if "/datum/unit_test/region_evidence" not in results:
        raise ValueError("Missing region_evidence result")
    for name, result in results.items():
        if result["status"] != 0 or result["runtimes"] or result["runtime_errors"] or result["runtime_errors_truncated"]:
            raise ValueError(f"{name} failed: {result['message']}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--cycles", type=int, default=2)
    args = parser.parse_args()
    check(args.directory, args.cycles)

