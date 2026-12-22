import json
import struct
import shutil
import argparse
from pathlib import Path

parser = argparse.ArgumentParser(
    description="Package seed 41 review blueprints and 2x renders with a tile inspector."
)
parser.add_argument("source", type=Path)
parser.add_argument("output", type=Path)
args = parser.parse_args()
folder = args.source
out = args.output
out.mkdir(parents=True, exist_ok=True)
data = {}
for name in ["quarantine", "freight", "salvage", "listening", "customs"]:
    b = json.loads((folder / (name + ".json")).read_text(encoding="utf-8"))
    layout = b["layout"]
    w = layout["width"]
    t = layout["tiles"]
    rooms = {r["room_id"]: r for r in b["rooms"]}
    pts = [(i % w, i // w) for i, c in enumerate(t) if c["class"] != "Exterior"]
    left = min(x for x, y in pts) - 2
    top = max(y for x, y in pts) + 2
    cols = max(x for x, y in pts) + 3 - left
    rows = top - min(y for x, y in pts) + 3

    def key(p):
        return (top - p["y"]) * cols + p["x"] - left

    labels = {}
    details = {}
    for x, y in pts:
        c = t[y * w + x]
        r = rooms.get(c["room"])
        label = r["area_name"].removeprefix("Test ").title() if r else c["class"]
        if r and r["authored_area"]:
            label += " · " + r["authored_area"] + ".dmm"
        labels[(top - y) * cols + x - left] = label
    for d in layout["doors"]:
        details[key(d["at"])] = [
            "Maintenance door" if d["connects_maintenance"] else "Airlock"
        ]
    for f in b["fixtures"]:
        details.setdefault(key(f["at"]), []).append(f["fixture_id"].replace("_", " "))
    data[name] = dict(
        cols=cols,
        rows=rows,
        left=left,
        top=top,
        labels=labels,
        details=details,
        rooms=len(rooms),
        doors=len(layout["doors"]),
        fixtures=len(b["fixtures"]),
    )
    path = folder / (name + ".textures.png")
    dimensions = struct.unpack(">II", path.read_bytes()[16:24])
    print(name, dimensions)
    if dimensions != (64 * cols, 64 * rows):
        raise ValueError("Use SPRITE_SCALE=2 for review renders")
    if path.resolve() != (out / path.name).resolve():
        shutil.copyfile(path, out / path.name)

    w = cols
    hall = {k for k, v in labels.items() if v == "Local"}
    runs = []
    for k in hall:
        j, i = divmod(k, w)
        for depth in range(1, min(cols - i, rows - j) + 1):
            if (
                i + depth > cols
                or j + depth > rows
                or any(
                    k + y * w + x not in hall
                    for x in range(depth)
                    for y in range(depth)
                )
            ):
                break
            length = depth
            while i + length < w and all(
                k + y * w + length in hall for y in range(depth)
            ):
                length += 1
            height = depth
            while j + height < rows and all(
                k + height * w + x in hall for x in range(depth)
            ):
                height += 1
            runs.extend(
                [
                    (depth, length, i, j, length, depth),
                    (depth, height, i, j, depth, height),
                ]
            )
    data[name]["hall"] = max(runs)[2:] if runs else (0, 0, cols, rows)
    print(data[name]["hall"])
viewer = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
(out / "review.html").write_text(
    viewer.replace(
        "DATAHERE", json.dumps(data, separators=(",", ":")).replace("<", r"\u003c")
    ),
    encoding="utf-8",
)
