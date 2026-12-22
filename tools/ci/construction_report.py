"""Compare paired join_private_tree samples in DreamDaemon tests.log or RustyDream run.out."""

import argparse
import math
from pathlib import Path
import re
import statistics

SAMPLE = re.compile(r"BODY_SAMPLE: direct=([01]) sample=(\d+) ms=([\d.eE+-]+) births=(\d+)")
OUTFIT = re.compile(
    r"JOIN_STAGED: ([^,\r\n]+), \d+ slots, ([\d.eE+-]+) ms wear, [\d.eE+-]+ ms wear wall, "
    r"([\d.eE+-]+) ms peak slot, ([\d.eE+-]+) ms finish, ([\d.eE+-]+) ms ordinary"
)


def read_log(path):
    data = path.read_bytes()
    return data.decode("utf-16" if data.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8", errors="replace")


def pairs(path, text=None):
    rows = SAMPLE.findall(read_log(path) if text is None else text)
    if not rows or len(rows) % 2:
        raise ValueError(f"{path} has no complete paired run")
    for offset in range(0, len(rows), 2):
        index = offset // 2 + 1
        pair = {}
        for j, (direct, sample, ms, births) in enumerate(rows[offset:offset + 2]):
            expected = (index + j + 1) % 2
            if (int(direct), int(sample), int(births)) != (expected, index, index if j or expected else index - 1):
                raise ValueError(f"{path} unexpected order or fallback at sample {index}")
            pair[expected] = float(ms)
        yield pair[0], pair[1]


def report(label, samples):
    values = sorted(samples)
    p95 = values[math.ceil(len(values) * .95) - 1]
    print(f"{label} n={len(values)} median={statistics.median(values):.3f} "
          f"p95={p95:.3f} max={max(values):.3f} ms  under 25 ms={sum(v < 25 for v in values)}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", type=Path, help="One log per independent boot of the same host")
    parser.add_argument("--gate", action="store_true", help="Require five boots and 100 warm pairs")
    parser.add_argument("--require-tick", action="store_true",
                        help="Require every warm private body and every staged outfit total to be under 25 ms")
    args = parser.parse_args()
    if len(set(p.resolve() for p in args.logs)) != len(args.logs):
        parser.error("duplicate boot log")
    warm = []
    outfits = {}
    for path in args.logs:
        text = read_log(path)
        if (args.gate or args.require_tick) and any(marker in text for marker in (
            "ACT: kernel backstop reset", "Test run failed!", "Unit Tests failed!", "STATE LEAK:",
        )):
            parser.error(f"{path} has a failed test or leaked state")
        first, *rest = pairs(path, text)
        print(f"{path}  first ordinary/direct {first} ms  warm pairs {len(rest)}")
        warm.extend(rest)
        rows = OUTFIT.findall(text)
        if args.require_tick and (not rest or not rows):
            parser.error(f"{path} needs both warm bodies and staged outfits")
        for role, wear, peak, finish, ordinary in rows:
            # Peak is part of wear. Wall time covers the same work on a different clock.
            outfits.setdefault(role, []).append((float(peak), float(wear), float(finish),
                                                 float(wear) + float(finish), float(ordinary)))
    if not warm or (args.gate and (len(args.logs) < 5 or len(warm) < 100)):
        parser.error("insufficient warm pairs or boots")
    for i, label in enumerate(("ordinary", "direct")):
        report(label, (pair[i] for pair in warm))
    print(f"Median paired saving {statistics.median(a - b for a, b in warm):.3f} ms")
    for role, samples in outfits.items():
        for label, values in zip(("peak slot", "wear", "finish", "staged total", "ordinary"), zip(*samples)):
            report(f"{role} {label}", values)
    if args.require_tick and (any(body >= 25 for _, body in warm) or
                              any(row[3] >= 25 for samples in outfits.values() for row in samples)):
        parser.exit(1, "25 ms budget exceeded for private construction or staged equipment\n")


if __name__ == "__main__":
    main()
