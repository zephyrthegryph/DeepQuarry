"""Compile trusted DMM furnishing areas to the native planner's fragment format."""
import argparse
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/mapmerge2"))
from dmm import DMM

OUTPUT = ROOT / "verdigris/gen/layout/src/station_layout/interiors.json"
FIXTURES = {
    "/obj/structure/closet/crate": "supply_crate",
    "/obj/structure/closet/crate/plastic": "pallet",
    "/obj/structure/table/standard": "table",
    "/obj/structure/table/rack/shelf/steel": "shelf",
    "/obj/structure/closet/secure_closet/medical1": "medical_locker",
    "/obj/machinery/iv_drip": "iv_drip",
    "/obj/structure/sink": "sink",
    "/obj/structure/flora/pottedplant": "plant",
    "/obj/structure/filingcabinet/generated_station_compact": "filing_cabinet",
    "/obj/structure/displaycase": "display_case",
    "/obj/machinery/portable_atmospherics/canister/air": "air_canister",
    "/obj/machinery/computer/power_monitor": "power_monitor",
    "/obj/machinery/computer/security": "security_console",
    "/obj/machinery/computer/crew": "crew_monitor",
    "/obj/structure/bed/chair/comfy": "visitor_bench",
    "/obj/structure/bed/chair/office": "chair",
}


def compile_area(path):
    fields = path.stem.split(".")
    if len(fields) > 3 or not all(fields):
        raise ValueError(f"{path} must be purpose[.department[.role]].dmm")
    area = DMM.from_file(path)
    width, height, levels = area.size
    if levels != 1 or len(area.grid) != width * height or not 1 <= max(width, height) <= 64:
        raise ValueError(f"{path} must be a dense single deck up to 64x64")
    features = []
    for coord in sorted(area.grid):
        x, y, _ = coord
        if not (1 <= x <= width and 1 <= y <= height):
            raise ValueError(f"{path} map must start at 1,1")
        atoms = area.get_tile(coord)
        if atoms[-2:] != ("/turf/simulated/floor", "/area/space") or len(atoms) > 3:
            raise ValueError(f"{path} {coord} unsupported floor, area or stack {atoms}")
        if len(atoms) == 3:
            if atoms[0] not in FIXTURES:
                raise ValueError(f"{path} {coord} unknown fixture {atoms[0]}")
            features.append(dict(id=FIXTURES[atoms[0]], dx=x, dy=y, placement_kind="floor"))
    if not features:
        raise ValueError(f"{path} contains no furniture")
    return dict(id=path.stem, width=width, height=height, anchor_kind="wall",
                allow_rotation=True, features=features)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    files = sorted((ROOT / "maps/expedition/interiors").glob("*.dmm"))
    result = json.dumps([compile_area(path) for path in files], indent=2) + "\n"
    if args.check:
        if OUTPUT.read_text() != result:
            sys.exit("Regenerate interiors with python tools/build/station_interiors.py")
    else:
        OUTPUT.write_text(result, newline="\n")
