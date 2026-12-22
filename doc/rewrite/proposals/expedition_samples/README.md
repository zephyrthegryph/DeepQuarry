# Expedition review

[Open the textured atlas](index.html) · [Design studies](../expedition_concepts/README.md) · [Mapping guide](../../../../maps/expedition/workplaces/README.md)

The atlas samples 28 native plans across three purposes and three budgets. Toggle the routes to compare entry to objective through the shutter and via an alternate waypoint with the shutter closed. These are walkable paths on the plan. Some alternate paths require EVA. The art uses static MapStudio frames. Power, air hardware, live lighting, incident changes and player interactions need the game.

## Repeat the batch

Use a fresh output directory on E. The renderer reads a sprites.json beside the plans directory if present. Refresh it with `python tools/mapstudio/station_sprites.py E:/workspace/explo-review` after changing the fixture or supply registry. From verdigris run

    bash ../tools/machine_slots.sh run cargo -- cargo run --locked --offline -p vg-layout --example expedition -- E:/workspace/explo-review/plans 100

Then from the checkout root run

    python tools/mapstudio/audit_workplaces.py E:/workspace/explo-review/plans
    python tools/mapstudio/workplace_review.py E:/workspace/explo-review/plans doc/rewrite/proposals/expedition_samples

The batch uses seeds 1 through 100 for each of three purposes at six budget levels. The latest run took 63.9 seconds including file writes with the layout package compiled at optimization level 2. All 1,800 plans passed without a fallback, independently checked against the emitted JSON. Each group of 100 had 100 distinct footprints, treating mirrored or rotated copies as the same. The library contains 7 principal scenes, 26 support suites and 2 concourses. Rooms still repeat across stations.

| Credits | Median floor tiles | Fixtures | Loose supplies | Doors | Maintenance tiles |
| --- | ---: | ---: | ---: | ---: | ---: |
| 70 | 416.5 | 105 | 36 | 15 | 26 |
| 100 | 566.5 | 147 | 64 | 22 | 28 |
| 135 | 700.5 | 178 | 77 | 26 | 28 |
| 190 | 898 | 227 | 93 | 35 | 55 |
| 260 | 1079.5 | 276 | 117 | 41 | 55 |
| 300 | 1127 | 293 | 125 | 43 | 55 |

All columns after credits are medians. Stations at 135 credits and above had two-wide concourses in all 1,200 examples. 1,799 of 1,800 stations had maintenance walks. Clinic 100 seed 67 lacked a suitable span. [Listening post 135 seed 3](listening-135-3.png) shows the concourse, shutter, maintenance loop, stocked diner and external truss together. See the [outfitting plan](../expedition_outfitting.md) for details.

Floor counts exclude walls, windows and EVA grates. The overview includes a 260-credit yard, 300-credit clinic and 135-credit listening post. Generation requests without a specified budget roll 70, 100, 100, 135, 190 or 260. The 300 tier is a stress case. Money is a ceiling. The generator stops buying once it runs out of distinct offers, usable ports, personnel or equipment capacity.

The audit checks chair fronts, both directions across every door, full walkable coverage with the gate closed, interaction access beside every furnishing, internal seals, budget arithmetic and excessive circulation space. The script checks the plans in its input folder. Confirm the expected file count as well.

## Integration coverage

The exploration_workplace unit test uses the native plans below. To refresh, copy the JSON from the review directory into code/tests/unit_tests with these file names.

| Native plan | Test fixture |
| --- | --- |
| yard-100-4 | workplace.json |
| clinic-100-5 | workplace_clinic.json |
| listening-135-3 | workplace_listening.json |
| yard-260-1 | workplace_campus.json |

Run through RustyDream. The test builds all four synchronously and overruns its tick. It does not measure live job scheduling, native library loading or multiplayer performance.

Inspect the open loading jaw, the long glazed garden and the diner pantry shortcut first. Compare the smaller tow yard's truss with its welded gate. The single dry dock is still recognizable across expensive yards. The largest listening posts reuse the same bank of receivers. A second principal workplace for each of these would add more variety than another storage room. Player navigation without labels, live equipment interaction, patient transport and recovery after utility loss still need a play session.

[Visitor, security and NPC proposal](../expedition_encounters.md)
