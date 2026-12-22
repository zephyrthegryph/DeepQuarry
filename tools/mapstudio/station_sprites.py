"""Export MapStudio's fixture frames for the vg-layout review_station example."""

import argparse
import json
import re
from pathlib import Path

from sprites import ROOT, SpriteIndex


def export(index):
    materializer = (
        ROOT / "code/content/generated_station/generated_station_materializer.dm"
    )
    table = (
        materializer.read_text(encoding="utf-8")
        .split("/proc/generated_station_rust_fixture_type(", 1)[1]
        .split("return null", 1)[0]
    )
    supply = (ROOT / "code/content/generated_station/generated_station_materializer.dm").read_text(encoding="utf-8").split('/proc/workplace_supply_type(')[1].split('return null')[0]
    table += supply
    result = {}
    for names, path in re.findall(r"if\((.+)\) return (/\S+)", table):
        frame = index.resolve(path)
        if frame is None:
            raise ValueError(f"No MapStudio sprite for {path}")
        icon, state, _ = frame
        for name in re.findall(r'"([^"]+)"', names):
            result[name] = dict(icon_file=icon, icon_state=state)
    if not result:
        raise ValueError("No fixture definitions found")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    (args.directory / "sprites.json").write_text(
        json.dumps(export(SpriteIndex()), indent=2), encoding="utf-8"
    )
