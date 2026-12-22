# Mapping expedition interiors

Open these DMM files in a map editor. Each is a furnishing layout. The surrounding room keeps its generated hull, doors, utilities, area identity and floor finish. Place at most one supported object on each simulated floor, with /area/space as the placeholder area. Leave space for people to approach the machines. Blank floor is part of your design. The planner reserves it from other furniture and allows a walking route across it.

Use the file name to control where the scene belongs. For example, `quarantine.medical.ward.dmm` gets first choice in an upgraded ward. Then the generator tries `quarantine.medical.dmm` and finally `quarantine.dmm`. Each layout can be installed once per station. The planner tries four rotations. It computes the facing and interaction side in the destination room. When a composition would interfere with the room's required workstations, the room can use the ordinary procedural furniture instead.

1. Use an existing map as a starting point. Keep the origin at (1,1,1) on a single deck. Use the fixture paths listed in [the compiler](../../../tools/build/station_interiors.py). Arbitrary variables, stacked objects and structural turfs are rejected.
2. From the repository root run `python tools/build/station_interiors.py` with the mapmerge2 dependency `bidict` installed. Commit the DMM and the regenerated `verdigris/gen/layout/src/station_layout/interiors.json` together. Use `--check` to detect stale data.
3. Rebuild the native extension. Plans use the embedded catalog. Editing a DMM alone does not change a running server.
4. Run the vg-layout purpose tests with `STATION_REVIEW_DIR` set to an existing directory for five schematic previews. The test uses a representative role catalog. Check final sprite placement and interactions in RustyDream before shipping new maps.

## Purpose and credits

The station job accepts optional `settings.purpose` and `settings.budget` in the catalog request. Both can be passed through the existing DM settings override. Normal expeditions derive them from the seed. Repeating the seed and catalog repeats the funding decisions.

| Purpose | Main department | Secondary | Third | Visual cues |
| --- | --- | --- | --- | --- |
| quarantine | Medical | Security | Engineering | White tile, medical blue, paired IV stations |
| freight | Logistics | Docking | Security | Cargo trim, pallet rows, packing benches |
| salvage | Engineering | Logistics | AI | Orange trim, canisters, equipment shelves |
| listening | AI | Command | Security | Cyan trim, telemetry consoles and records |
| customs | Security | Docking | Command | Reinforced walls, security red, evidence displays |

A credit licenses a role across its full, compact and micro variants. A second credit funds purpose-colored trim and eligibility for a hand-mapped interior. The budget controls which workflows the station supports. Several physical rooms can share one workflow. Floor area and access still limit what fits.

The seven standard wings need 21 credits for their three starting roles apiece. All catalog minima are protected. Automatic budgets add 12 to 19 credits. Each successive credit goes to the largest ratio of priority to one plus discretionary credits already received. The first three departments have weights 8, 5 and 3. Other departments have weight 1. Additional funding grows area targets, upgrades roles and opens additional specialties. A budget below the minimum fails explicitly. Excess credits remain in reserve after all upgrades.

Inspect `funding.departments` in the plan header for grants by department and role. Compare with `content_rooms[].semantic_role` and `content_rooms[].authored_area` to see what actually fit. A null authored area means no DMM was installed there.
