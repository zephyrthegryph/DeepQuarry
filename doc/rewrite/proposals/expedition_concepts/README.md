# Exploration stations built around work and play

[Open the interactive studies](index.html) · [Shipbreaking yard](yard.svg) · [Clinic](clinic.svg) · [Diner](diner.svg)

These are tile-scale, hand-designed targets for a new planner. They test routes through furnished spaces. They are not generated samples. They omit utility runs, lighting, live interactions and some airlock detail. Each tile is one game tile. The examples represent small sites or a central complex within a larger site.

## What changes

Start a fresh planner with a blank field of space. Delete the assumption of seven departments, the three-tile planning lattice, the common spine, recursive bay subdivision, per-room fixture targets and automatic assignment of a utility package to every room. No fallback to that geometry. The 160 × 160 field is an upper bound. A two-person service post should be small.

Keep the expedition seed, async job, cancellation and paging, catalog of real fixture types, DMM and MapStudio tooling, materializer, existing simulation and host-side tests. The new planner needs a versioned output contract. The current frontage spine, mandatory department graph, room envelope and occupancy validations would otherwise reintroduce old assumptions. Replace them with occupied footprints, pressure boundaries, traversable connections, service endpoints and scenario checks. Departments become optional ownership tags. One workplace can span several rooms, and several jobs can share one room.

The hand-mapped fuel depot at maps/overmap/space/fueldepot.dmm is a useful reference. Its operating equipment extends into space, a compact crew area sits beside it, and the shape is legible even when all room names are hidden.

## Three walk-throughs

| Site | First read | Player decision | Ordinary / alternate walk |
| --- | --- | --- | --- |
| The Shears | A crane cab looks across empty vacuum between two arms | Reopen the cutting line or carry tools around through the cab. Salvage leaves by the separate lower loading lane. | 37 / 37 |
| Wintergarden | See a patient through glass long before reaching the bed | Use the short intake link or work around the sealed ward via the clean side. A breach should make the shortcut risky. | 32 / 46 |
| Last Orders | A diner with more equipment and power draw than it should have | Trace the concealed pantry door or suit up and cross an exposed truss to reach the recordings. | 45 / 57 |

These are example route lengths in cardinal steps, with fixture tiles treated as occupied. The alternate route visits the marked service area and excludes the closed door. Equal length can still give a useful choice. The player needs reasons to value time, cover, atmosphere, carrying capacity or surprise. Verify those differences in the game.

## How a seed becomes a station

1. **Pick an operation and a history.** Determine purpose, workers per shift, traffic, construction era, optional second business and a later incident. The operation defines a sequence of actual activities. A salvage crew receives hulls, makes them safe, strips parts, sorts valuable assemblies and sends material away. Map every salvageable reward to one of these steps. Decide what the explorers need and where they could first learn about it.
2. **Buy capabilities.** Reserve arrival, return and the mission objective. Choose compatible sets of activities under a hard budget. Each purchase provides a task, working footprint, staffing, service demand and a few possible ways to build it. Buy a real pharmacy only if the site can support one. Otherwise a locked medicine cabinet at intake can supply a small ward. A salvage office can handle manifests without a separate command department. A business can own zero exclusive rooms.
3. **Pick the physical constraint.** For a yard, place the incoming vessel and its clearance. For a clinic, place the garden, isolation boundary and view from the nurses' desk. For a listening station, place the antenna field, receiver and public cover business. Reserve required vacuum, sightlines, approach paths and exclusion zones. Treat these as immutable geometry. This is how a recognizable silhouette survives later growth.
4. **Compose the important spaces first.** Choose mapper-built suites with fitting ports or build a workplace around its largest machine. Place the station's main attraction, arrival and destination relative to one another. One must be visible or clearly signposted from the approach. Add a public path, staff path, and freight or service route only where the operation needs them. A route can cross a room directly.
5. **Attach supporting rooms.** Grow from compatible doors and work surfaces on the one-tile grid. Try building directly against an existing wall, wrapping around an existing room, forming a courtyard, connecting via a bridge, or making an outboard pod. Permit nonrectangular footprints and detached equipment. Leave unneeded space outside. A later expansion can have a distinct paint line, patched wall or redundant exterior door.
6. **Route the remaining connections.** Use a clearance-aware path search. Prefer a shared threshold, then short existing routes, then a new passage. Charge every added square of circulation and every turn. Reject sightlines through private rooms and routes that turn a secure lab into a public shortcut. Keep clear paths through working rooms distinct from hall floor.
7. **Finish the workplace.** Every furnishing has an activity or a named occupant. Check machine frontages, seats, reachable controls, removable equipment and paths before adding incident dressing. A wall edge can remain empty. Run actual power, air, disposal and data connections to consumers, grouping by service and pressure zone. Put shutoffs where a technician can operate them and place windows where someone benefits from seeing through them.
8. **Simulate a short history.** Build and validate the intact site first. Choose an event with a cause, physical change, downstream system consequences and evidence. Reuse the game's own broken, unpowered, vented and locked states. Validate an achievable recovery route with the tools an arriving crew actually has. Keep optional shortcuts for specialists.
9. **Review competing candidates.** Explore a bounded set of distinct assembly decisions. Try 12 coarse arrangements, keep four distinct viable ones, then furnish the best two. Cache static port and clearance masks. Backtrack locally on a failed attachment. Use stable ordering and independent random streams for structure, props and incident. Respect job cancellation and measure costs before tuning these starting limits. If everything fails, use a tested small authored site for that purpose and record the failed rules.

## A concrete ledger

Prototype planning credits pay for whole working packages. Physical fit, available workers and power capacity are separate hard constraints. Costs below are initial design figures for a medium shipbreaker.

| Purchase | Credits | Physical effect |
| --- | ---: | --- |
| Arrival and pressure safety | 10 | Entry, suit supply, safe return |
| Utilities | 12 | Plant, isolation controls, service route |
| Berth and crane | 22 | Clearance for a hull, visible operating cab |
| Cutting and decontamination | 14 | Hot cell with local isolation |
| Receiving and outbound | 12 | Staging, manifests, high-clearance loading gate |
| Tool recovery | 9 | Strip bench and return route |
| Crew provision | 6 | Mess and washing facilities |
| Specialty | 12 | Rebuild bench and parts test stand |
| Reserve | 3 | Unspent |
| **Total** | **100** | |

On a poor site, replace the crane berth with an external tow clamp, outsource hot cutting and receive pre-cut assemblies. On a rich site add a dry dock with an independent pressure cycle. A different 100-credit operator could trade the rebuild bench for a secured auction room and viewing gallery. Those exchanges alter the traffic graph, rewards and silhouette. The mockups illustrate the core layouts rather than every purchase.

To select packages, enumerate mandatory alternatives first. Among affordable optional combinations, prefer useful workflow coverage, a player choice, plausible staffing and underrepresented layouts. Charge a shared capability once. Return a failed package's credits before substituting another. Export selected, substituted and unspent amounts alongside what was actually placed.

## Hallways and equipment

Draw a passage at its final width exactly once. A one-tile service crawl, two-tile crew passage or three-tile marked freight lane carries its clearance through corners. A crossing may flare locally. Anything wider needs a named job, such as a trolley turn, patient transfer or staging apron, with its required swept area. Flood-fill circulation after rasterization. Flag any uninterrupted 4 × 4 square outside a justified intersection or activity area. Long narrow runs should lead somewhere visible or offer a choice. Rework a 12-tile blank straight stretch before approval. Avoid fixing this by sprinkling props down a hallway.

For pulled cargo, test states of the mover and load together, including turns, transitions through doors, pulling space at the destination and a clear return. For patient transport test the actual stretcher rules. A one-person flood fill cannot stand in for either. The old room/door counts are useful diagnostics and poor generation goals.

| Workstation | Required relationships | Optional evidence |
| --- | --- | --- |
| Nurse station | Faces ward through glass, charts reachable from seat, stretcher lane behind | One abandoned chart matching a bed |
| Diner booth | Opposed seats facing a shared table, exit on aisle side | A half-finished order and a receipt |
| Sorting bench | Intake on one end, inspection surface, tagged output bins, clear approach | A rejected part matching a damaged machine |
| Crane cab | Operator faces berth, controls within reach, maintenance access behind | Shutdown key or last tow manifest |

Author DMM scenes at three scales, furniture group, complete room and multi-room suite. A suite owns its walls, windows, doors, internal floors, machinery, wire runs and deliberate empty tiles. Use editor-only markers for public, freight, maintenance, EVA and utility sockets, inward normals, width, pressure class and gameplay anchors. Export exact masks and supported transforms ahead of time. Rotate directions, pixel offsets, connector normals, pipe ends and linked machine IDs together. Forbid mirroring on handed equipment. Reject unsupported atoms at export. Seal unused optional ports with authored caps. Never carve into a protected footprint or silently discard a signature machine to get a fit. Existing expedition DMM patches work as the smallest scale only.

## What would convince me to ship it

- Hand-map the three studies as playable reference sites first. Walk the ordinary and damaged routes, pull an actual crate, move a patient, restore power and verify that each objective makes sense without developer labels.
- Build one vertical slice for shipbreaking. Require an open jaw yard, a sealed dry dock and a scattered tow field from the same purpose. Each should support at least two different incidents. A rotated copy cannot count.
- Review same-purpose seed sheets without room labels. Compare exterior silhouettes after rotation and reflection, route graph, landmarks, repeated furniture groups and the first three decisions from arrival. Reject near-duplicates before dressing. Ask another player to identify the business and navigate back without a map.
- Test 100 seeds per purpose and budget tier offline. Report failures, fallbacks, build time, peak memory, inaccessible workstations, door counts, excess passage widths, utility continuity and reachable objectives. Keep the failing seed and plan for replay.
- Review textured plans and inspect representative materialized sites in RustyDream. Compare actual powered sprites, light, air, access and interactions against the plan. Switch production only after these checks pass.
