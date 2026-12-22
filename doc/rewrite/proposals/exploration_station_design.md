# Exploration stations that feel inhabited

**Proposal for review.** Let mappers design the places players remember. Let the generator decide how those places connect, what happened here, and how a crew can accomplish its mission. Keep the existing expedition job, native planner boundary, materialization phases, utilities, simulation and director.

## What the generator does today

The live path in `code/content/expedition/expedition_controller.dm` calls `plan_async` with a 160 × 160 canvas. DM provides a catalog. Verdigris builds the structure and contents. DM reconstructs rooms and spawns the result, then initializes the site's systems.

I ran the repository's Rust `live_catalog_shape_request` fixture through `generate` and `render_png` at scale 4. These are structural diagrams. They show room shapes and circulation only. The fixture approximates the catalog dimensions. The live catalog export test was explicitly skipped by `code/tests/unit_tests/unit_test.dm` along with the other generated-station tests.

| Seed and reported shape | Rooms | Door records | Plan |
|---|---:|---:|---|
| 1 Ring | 42 | 113 | [View](exploration_layouts/seed-1.png) |
| 2 Bent | 40 | 117 | [View](exploration_layouts/seed-2.png) |
| 3 Branch | 43 | 129 | [View](exploration_layouts/seed-3.png) |
| 4 Courtyard | 38 | 110 | [View](exploration_layouts/seed-4.png) |
| 41 Ring | 40 | 125 | [View](exploration_layouts/seed-41.png) |
| 123 Branch | 40 | 111 | [View](exploration_layouts/seed-123.png) |

![Seed 1, labeled Ring](exploration_layouts/seed-1.png)
![Seed 3, labeled Branch](exploration_layouts/seed-3.png)

Five decisions account for much of the repetition.

1. In `verdigris/gen/layout/src/station_layout/structural/plan.rs` the design space is a square capped at 29 logical cells per side with a pitch of three. That gives an 88-tile planning span even on the larger canvas. The bent spine is always enabled. In `structural/raster.rs` the five shape labels come from seed modulo five. A label cannot demonstrate that a ring exists.
2. `structural/pack.rs` repeatedly partitions frontage along department halls. Changing the width of the next office leaves the experience of walking past six similar doors intact.
3. `content/generate.rs` reserves circulation and service positions, tries authored fragments and programs, then fills toward a fixture count and repairs seating. Existing motifs and access checks are worth keeping. A furnished scene can still lose the relationship between the desk, the window, the door and the person using it.
4. `generated_station_materializer.dm` paints the perimeter of every accented room. Expedition generation also disables strict room contracts. A room can lose part of its intended composition during placement. The planner preview alone cannot certify the final appearance.
5. `generated_station_objectives.dm` seeks the first suitable turf in a department or one of its rooms for several objectives. A command core, captive and officer need their own plausible locations. The encounter should influence the plan before furnishing.

## First station to build — a freight inspection depot

Start with one complete, beautiful, playable station. Reuse the current command, security, AI, medical, engineering, logistics and docking identities so the mission scripts can run. Give each only the space its job needs. For instance the AI can occupy a secure dispatch equipment room.

~~~text
                                      [dispatch office / command core]
                                            | overlooks
  [tug berth]──[customs desk]══════[freight crane and open cargo well]══[outbound lock]
                     |                   |                    |
              [security / cells]   [sorting lanes]       [tug repair shop]
                     |                   |                    |
              [triage / bunks]────[crew mess]           [power / pumps]
                     |                                        |
                 [service passage and cable trench]───────────┘
~~~

This is a relationship sketch. The office faces the well through glass. Its secure entrance is through customs. The cargo well is the main navigation landmark. Give it a projecting control booth, a recessed loading platform, a marked forklift lane, a half-loaded tug and a long exterior window. Leave a real void between the two berths so the shape is recognizable on approach.

**What a player sees.** The first airlock opens onto an inspection counter. Through the glass they can see the crane, the dispatch sign and the shutters below it. Looking left reveals the holding cells. A gurney-width painted route runs from the inspection floor to triage. The crew can infer where a prisoner went without needing an objective marker.

**What a player can do.** Go through the guarded checkpoint, cut through the loud repair shop to restore a freight shutter, or go EVA across the exposed berth to a service lock. Each choice has a different cost in detection, time or equipment. The return trip with a patient or bulky prize should favor opening a shortcut. Validate at least one viable route with the actual starting equipment.

**Where another seed differs.** A customs seizure leaves a sealed container, occupied cells, an evidence trail and an intact watch station. A failed lift leaves a tipped pallet, injuries in triage and a disabled freight lane. A hurried withdrawal leaves a tug missing, dispatch records erased and a pressure door closed at the damaged berth. Each incident changes the physical scene, a route and something recoverable. Keep the intact site playable as a baseline.

## What mappers author

Use small DMM submaps and the existing room catalog. Author complete suites including walls, flooring, lights, glazing, signs, fixtures, clutter and the geometry around them. Put generation-only markers in the editor and strip them when compiling the catalog. Keep the DMM as the single source for tile and object placement.

| Scale | Mapper decides | Generator decides |
|---|---|---|
| Site | Purpose, silhouette, arrival sightline, critical rooms, optional wings, possible routes | Which allowed wings, approach and incident fit the mission |
| Suite | Floor plan and relationship between neighboring rooms, windows, usable work fronts, empty space | Which compatible suite fits, permitted orientation and connections |
| Detail | Small alternatives such as a meal in progress, a workbench under repair or a cleaned operating bay | One consistent variant appropriate to the incident |

Start with three sizes of authored content. A landmark might occupy 20 × 16 tiles, a self-contained clinical suite 13 × 10, and an optional airlock vestibule 5 × 5. Treat those as examples. Allow irregular footprints, offsets and deliberate voids. Keep multi-tile machines, signs, floor art and directional decals together. Only rotate in approved quarter-turns. Mirror only when explicitly allowed and the directional sprites are supported.

**Example from Southern Cross.** On `maps/southern_cross/southern_cross-1.dmm`, medical reception occupies an 8 × 8 area with six seats, a central 2 × 2 table group and multiple entries. The ward repeats bed, locker, computer, locker, bed on either side of a shared middle section. Its four beds have four sheets and four curtains. Preserve those relationships as authored bays. In the depot use two beds, one care station and a clear path to the cargo lift. A bigger hospital can repeat bays around a nurses' desk. A remote relay might have only a fold-down cot in a crew cabin.

The minimum metadata for each suite is its role, permitted transforms, footprint, typed connection points, reserved clearances, and named gameplay positions. A connection has a facing, width and kind such as public, staff, service, exterior or utility. A gameplay position records the object's location, required facing and a free interaction tile. The exporter should infer footprints and existing fixture positions where possible. Mappers should only mark decisions the geometry cannot express.

## Generation order

1. Choose the mission and the site's original business. Bind required objectives to roles. Reserve a legal arrival and extraction route. Choose one of several actual site plans. A refinery can curve around tanks, a listening post can have long separated antenna arms, and a salvage yard can have independent pressurized islands.
2. Place the landmark, approach and objective suites first. Fit compatible suite footprints and openings with a bounded deterministic search. Score views from doors, useful adjacencies, believable exterior access and the length of the return journey. Protect reserved voids. Backtrack locally on failure.
3. Join unused space with short corridors, airlocks and maintenance runs. Use wide clear routes for cargo, smaller paths for staff and narrow service passages where appropriate. Seal unused sockets with authored end pieces. Avoid rows of equally spaced entrances except where that repetition makes sense, such as barracks.
4. Connect power, air, lighting, data and access through existing systems. Reserve equipment clearances before routing. Preserve authored lighting pools and sightlines. Paint floor markings where they communicate a route, hazard, threshold or working area. Stop automatically tracing every room.
5. Assign named mission locations, defender posts and patrols. Bind the prisoner to a cell or treatment bay, the officer to a staffed position, the malware upload to an accessible console and the core to a secured mount. Validate the escape route under actual door, access and pressure conditions.
6. Apply one incident to the intact station. Let existing simulation propagate power loss, smoke, pressure and alarms. Keep a bounded stabilization budget and a record of deliberately damaged systems. Reject accidental damage to the only required route. Place secondary details last, with separate deterministic seeds so a new mug cannot move a room.
7. Validate again after materialization. If an essential component fails, repair the affected suite or choose another valid plan. Only optional details can quietly disappear. Maintain the sealed emergency fallback and report when it is used.

## Implementation sequence

- [ ] **Make the comparison trustworthy.** Split the broad skip in the unit-test runner into explicit runnable groups. Recover the live catalog export first. Archive seed, catalog version, actual geometry, dropped fixtures and phase timings. Pair an overhead plan with eye-level views from approach, entry, junction, objective and exit. Compare both ordinary and emergency lighting.
- [ ] **Hand-map the depot first.** Play one intact version end to end. Review it in Dream Seeker at normal zoom. Before building a solver, confirm that someone can find dispatch, identify triage and describe a second route back without reading labels on a map.
- [ ] **Split the approved map into reusable suites.** Compile the DMM pieces to versioned catalog data at build time. Have Rust place geometry and emit suite IDs, transforms, connections and anchors. DM remains responsible for actual type paths, instance overrides and game behavior. Verify an identity placement reproduces the original map, including pixels and directions.
- [ ] **Introduce real variation.** Build three arrangements of the same depot with different approach routes, two alternative landmark suites and two incident states. Keep the existing planner available for comparison. Replace count-based filler in authored rooms. Use the Southern Cross measurements to flag suspicious results for review.
- [ ] **Check shipping quality.** Run 100 fixed seeds per plan in Rust, then materialize a smaller set covering each transform, incident and objective in RustyDream. Require no overlaps, no broken essential machinery, no inaccessible required interactions, and no missing returns to the shuttle. Record retries, fallback count, generation time and worst server tick. Compare against the existing budget before expanding the catalog.
- [ ] **Expand only after playtesting.** Add a research quarantine outpost and a refinery with their own landmarks, circulation and risks. Retire the original packing and density passes when every supported mission has a replacement and the fallback has been exercised.

The deciding test is whether two crews describe different places and different decisions after returning. A change in room count, wall tint or loot alone would fail that test.
