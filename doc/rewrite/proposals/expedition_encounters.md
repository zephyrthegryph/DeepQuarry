# Visitors, intruders and the last shuttle out

## Playable station encounters

Flight Ops reserves one of four expedition slots per freshly seeded planet for trade. The eight specialties rotate without replacement. Fly a vessel with expedition and landing capability to the first deck. Follow the blue line to the terminal. Inspect a case to see its contents. Click the attendant with an empty hand to open the exchange. You can browse without a bank account.

| Stop | Examples | Paid service |
|---|---|---|
| Propellant depot | Pressurized phoron, long-haul hull welders, shuttle control boards, jetpacks, platinum, vintage laser guns | Fit a fresh phoron tank for 105 credits to an empty or partially depleted port on the assigned shuttle while docked |
| Battery exchange | Supercells, hypercells, insulated gloves, analyzers, diamond | Charge the held cell for 18 credits or repair damaged equipment for 30 |
| Wayfarer canteen | Coffee, sandwiches, meat pies, mushroom soup, steaks, lunchboxes, kitchenware | Food and supplies only |
| Outpatient clinic | Defibrillation and rescue kits, peridaxon, rezadone, alkysine, surgical instruments | Treat cuts and burns for 35 credits, critical care for 165 or eligible resuscitation for 420. Pull an incapacitated patient beside the attendant for treatment. |
| Frontier outfitter | Tasers, ion rifles, armor, helmets and weapons | Equipment sales and buybacks |

**Arrival.** The outer airlock and the pad directly inside define the approach axis. The shuttle origin is offset by its station-facing edge. Flight Ops checks occupancy and the translated footprint before arrival. On resident ports the first free approach moves the landing reference to the incoming hull offset. An occupied or leased berth stays put. A failed fit restores the old reference, and departure releases the assignment for the next vessel. The inner pad remains the crew entrance and objective reference. Full-size terminals extend the pier with a three-cell chamber between interlocked pressure doors. An ordinary cycle closes the opposing leaf, resolves the current grid neighbor and transfers gas until the near and far sides differ by at most 5 kPa. An absent berth fails closed. Forced EVA opening bypasses this protection.

**Buying.** Wear a working bank-linked ID. Search the stock list and select a price to buy one unit. Enter a PIN if the account requires one. If both hands are occupied, look at your feet. A price change during checkout requires a fresh order. Two units in stock give the base price. The last unit costs 15% more before rounding. Surplus stock brings the price down.

**Selling.** Select Wanted goods, hold an intact matching item in the active hand and check the offer at the bottom. Split material stacks into singles. The merchant needs enough cash and a working stockroom. The price starts at 65% of base when sold out and drops by 12 percentage points per unit held. At four units the merchant stops buying that product. The actual item goes back on sale.

**Supply and theft.** Each attendant starts with 650 credits. The three cases and bonded stockroom hold real goods. After a purchase the attendant schedules a stock check five minutes later. Each of up to three paid shipments can replenish one unit of up to four sold-out products from another counter with at least two units at 65% of its regional price, or from external supply at 70% of the buyer’s regional price. A regional sale increases the price of that product by three percentage points and a buyback decreases it by three, capped at ±30%. Every ten minutes the imbalance moves one unit toward equilibrium. Normal persistence saves this balance at shutdown. Individual merchandise, tills and active orders belong to the round. The goods arrive directly in the stockroom. Destroying the cabinet stops deliveries and buybacks. Breaking a case spills the remaining goods and summons a patrol. A port guard who witnesses the first pickup of spilled merchandise can report the thief.

Flight Ops advertises the situation before departure. Service visits have open counters and no contract payout. A raid locks down the interior, a derelict has no station staff, an outage needs 100 charge from a cell to start each terminal, and a takeover sends an armed boarder toward the port. A freight handler can bring a spare cell if the route is clear. The orange stripe marks the staff checkpoint. A guard who can still see a visitor beyond it after five seconds can order an interception. Operational cameras can report restricted-area contacts. An assault on the attendant also alerts the guard detail.

Crews use local departments. A medic can spend supplies treating a retreating colleague who reaches them. An engineer can patch a damaged controller with steel. The handlers and engineers have melee weapons and guards have ranged weapons. Missions share a situation across decks. Patrols and responses are local to a deck.

### How generation shares the simulation

Flight plans and admin visits submit work and return. Verdigris plans layouts on a worker. RustyDream owns the live map, object identities and VM. Placement, activation, pressure checks, stock and crew creation run as resumable jobs there. The blocking helpers exist for callers such as integration tests that explicitly require a result before returning.

An expedition can reuse a released contiguous set of levels. A RustyDream session with the default space substrate prepares fresh turf records on a worker through a bounded channel. The loader schedules constructor slices with a 2 ms target and a 1,024-cell ceiling, then publishes the complete level, extends the sight index and registers atmosphere. Direct world size changes, custom defaults and blocking tests retain synchronous growth. The headless runner enables staged growth with \`rustydream-map-levels=1\`. The \`[map-level]\` trace measures growth only. Read the expedition timing and materialization telemetry separately for vacuum initialization, commissioning and phase peaks.

### Shared station execution

A single RustyDream world owns all decks. The optional world parameter `station-workers=fuel,clinic` commissions resident ports in that world. Fuel, food, clinic, power, armory, inn, workshop and foundry use the existing expedition capacity and contiguous reservation rules. Boot and map tables are shared. A live flight uses the same scheduled builder as a resident port.

Verdigris jobs compute spatial plans and utility paths from data snapshots. Each materializer owns its outstanding route handle, applies results in pages and retires the handle on completion or destruction. The native field solver runs active chunks across the shared frame pool. RustyDream dispatches compiled DM crew routines and guard movement scores to persistent threads keyed by the site's first deck. The world gathers tactical observations while shifts run, then publishes shifts while guards score moves. It joins each batch before publishing its effects in order. Shift transactions change hunger, fatigue, trust, evacuation and announcement state on the agent. Each guard transaction considers up to four open squares, advances its search step once and returns an engagement or movement choice. The VM validates and publishes each write set before calling movement, speech or combat hooks. Object construction and arbitrary host calls remain serial. No separate station image or listener is used.

## Port implementation checklist

- [x] Align bulkheads, service hatches, boarding collars, lounges, shafts and inspection galleries from one stack profile.
- [x] Vary vendor frontage and work islands by service. Preserve seats, display positions and working faces.
- [x] Route a sealed maintenance chase around the checkpoint with repair bays and additional hull walks.
- [x] Audit quiet approach, closed-gate isolation, open-gate access, pressure boundaries and stock on every generated deck.
- [x] Add pressure interlocks and an outside-facing boarding tunnel.
- [x] Schedule roles, rest, hunger, partner interactions and evacuation in the site poll.
- [x] Split intercept assignments, search around the last sighting and let vulnerable defenders stand down.
- [x] Place incident notes, a damaged work tool and a recoverable badge along the secured route.
- [x] Transfer physical surplus against merchant funds and persist regional price pressure.
- [x] Stage fresh level creation in the shared runtime and yield during light placement.

### Verification

Run the RustyDream test world with `rustydream-map-levels=1` to measure the staged path. Compare the `[map-level]` record, `load_new_z timing`, materialization telemetry and total commissioning time separately. The first measures turf record construction and publication. It excludes template initialization, machinery and crew. The synchronous fixture runner deliberately performs blocking work and should never be used to estimate live tick latency.

The scheduled generator advances one construction cursor at a time. It stages nested stock privately until a kit is complete. Power notification yields between machine callbacks and publishes once per area. After the last structural slice, commissioning builds one utility device at a time, extends connected pipe networks in groups of twelve and advances each ordered atmospheric pass eight floor cells at a time. Only a fully commissioned site enters the flight registry.

Run the focused `expedition_parallel_gameplay` test with `rustydream-map-levels=1&rustydream-stations=1`. The default trio is fuel, clinic and power. Append `&station-trade-test=1` for inn, workshop and foundry. Check `PORT STOCK` for physical inventory, `commissioning peak` for the slowest callback and `PORT BENCH` for average microseconds across 32 shifts at each station count. Stages 1–7 cover site setup, utilities, strategic controls, air and relays, access, roster setup and staffing. A peak measures one uninterrupted operation. The test advances scheduler time manually and includes teardown, so its whole-test tick counters do not measure normal gameplay frames. Use `BWORLD_STATION_TRACE=1` separately to verify concurrent execution because tracing adds timing and output costs.

The integrated tests exercise trade and resale, paid redistribution of a specific object with conservation of funds, guard assignments, power and air networks, vertical cargo movement, sealed collar placement, reservation failure and lease cleanup. Live checks still needed include two different hulls using one resident pier in succession, pressure cycling against a docked cabin, and a crew evading moving guards.

The Last Light Inn provides two free cabins with beds and storage, an innkeeper and a breakfast counter. The workshop sells replacement components and bluespace tools and handles repairs. The materials exchange buys single sheets and sells stock from copper to durasteel. Maintenance routes can branch into longer loops between existing passages. New branches use maintenance sockets so they cannot open new entrances directly into restricted rooms.

Generated lockers, countertop supplies and merchant inventory share the closet fill cursor. Each builder owns the unfinished kit until it is ready to publish. A cabinet must drain before advancing to the next fixture. Slow constructors and supply steps are logged under `WORKPLACE_COST`.

The optional `expedition_parallel_gameplay` integration benchmark needs the test world parameter `rustydream-stations=1`. It commissions a depot, a clinic and a power exchange in a shared world. Set `station-trade-test=1` to run the same workload with the inn, machine shop and materials exchange. Each population size runs 32 accelerated shifts, comparing each return value and all six updated fields with serial execution. Compare snapshot, serial, parallel and application costs separately. Set `BWORLD_STATION_TRACE=1` to inspect worker IDs and concurrent execution intervals in a separate run. Tracing adds synchronous output to the measured call.

Service galleries have two doors along one maintenance route. The native generator chooses a footprint and fittings from different sets. The preview uses the floor decal sprites for junctions and worn edges. To reproduce the visual checks, run the vg-layout expedition example with an output directory, 12 seeds and the decks argument. Give that directory to tools/mapstudio/audit_workplaces.py, then run tools/mapstudio/workplace_review.py with the input directory, a gallery directory and decks.

The reference audit checks clearance from the initial post, not detection by moving patrols. Budget 70 unstaffed outposts retain their compact arrival. A common service frame extends into different industrial footprints on each deck. Only the regional price history persists between rounds.

## Further design

The scenarios below describe proposed extensions, including negotiated access and mission-specific dialogue.

## A first visit to the listening post

The pilot hails a repair business. Its operator quotes a fee for repairs, warns that the rear workshop is staff only and asks for a replacement transformer. The player can read the public floor plan and leave. Docking, looking around and buying supplies are worthwhile even without an expedition objective.

A job aboard the players' ship calls for a recording of a missing convoy. In the diner a driver remembers the convoy's departure time. The repair docket lists an antenna service visit at the same time. Through the kitchen window the crew can see a second power cable disappearing into the hull.

* Deliver the part. A technician escorts the crew to the switchboard. Restore the receiver and convince the operator to release a copy, with the informant's name redacted. The client pays for proof of the convoy's fate.
* Use the suit locker and cross the truss. Kill the relay, then take a recorder from the archive. If the post loses power, an employee comes to investigate. Copying the recording takes longer than grabbing the original, but leaves no obvious missing item.
* Force the workshop. A nearby guard challenges the party while a clerk shuts the evidence room. A second guard moves to the truss exit if the squad actually knows it is being used. Taking the department control releases one lock. The crew can extract under pressure or surrender the stolen property.

The clean contract pays reliably. The original contains a second lead worth pursuing, and its owner can identify it if it turns up for sale. There is no mandatory final wave.

## Start with the business

| Site | Visitors can | Staff task | Restricted prize | Complication |
| --- | --- | --- | --- | --- |
| Yard | Inspect lots, bid, buy salvage | Get the stalled crane running | Black box in bonded cargo | An incoming auction crowd can witness theft. A crate needs a pressurized return or an EVA tow. |
| Clinic | Seek treatment, donate supplies, find relatives | Stabilize an isolation patient | Culture freezer and protected records | A powerless freezer threatens the sample. Opening both locks risks contaminating the ward. |
| Listening post | Repair gear, eat, ask for directions | Replace a failed amplifier | Unedited signal archive | The operator can rotate the active receiver or take the evidence to a secure drop. |

Each seed rolls one situation separately from architecture. For normal operations use staffed shifts and limited passes. Under quarantine admit a rescue team, restrict cross-contamination and let medical staff challenge unsafe entry. During a takeover place two factions with different goals and leave witnesses to rescue. At an abandoned station keep logs and dormant machines, with no living reinforcements. Decide and signal the situation before docking. Do not spawn an ambush in a cleared room.

## Access is a property of routes

Give each mapped room an access class, its staff role, and any equipment it requires. Make the door between zones the checkpoint. Public paths lead from berth to reception and one useful service. Staff paths reach ordinary workstations. Controlled areas require a specific job pass, escort or override. A secure vault has a physical boundary, an alarm and a distinct secondary approach. Public, staff and secure routes should be legible from floor stripes, signs, reader lights and windows. An absent security department uses a named duty officer.

Run a flood for each clearance after all bridges and utility installation. Reject a public route that crosses a restricted room or a shortcut that bypasses a secure boundary for free. Provide a protected public route back to dock, a costed second way into the objective and an emergency release from inside. A maintenance hatch may skip a credential only with a real cost such as a noisy cut, vacuum exposure or local power isolation. Never require a key behind its own door. Put visitors near the berth before admitting ambient staff.

Allocate security separately from construction. A small depot might employ one multitasking foreman with a radio. A major yard can afford a booth, patrol pair, relief officer and powered shutters. Spend on coverage of valuable locations and alternative access, avoiding guards in each enclosure. Author a staffed booth, equipment cage and muster point as the first new encounter modules. Roll the budget before granting capabilities, so a phantom security department cannot dispatch a squad.

## What NPCs know

Current hooks include area entry and sensor reports in generated_station_defenders.dm, relays in generated_station_infrastructure.dm, the director's report and order tables, and physical department controls in generated_station_runtime.dm. Today the area entry hook asks a relay to report a non-defender as hostile. A confirmed sensor contact sets red immediately. Coordinated dispatch looks up security-1 even if it has no physical squad. Several compact-site departments are supplied administratively. Resolve this mismatch before adding visitors.

1. Have observers submit observations. Include last seen tile, time, witness, source, confidence, apparent identity and witnessed conduct. Retain direct target tracking only while perceived. A noise creates an investigation location. A missing item alone identifies no thief.
2. Evaluate clearance, escort, current task and observed acts locally. A public visitor remains welcome. An accidental crossing produces a visible warning, a highlighted exit and time to comply. A stolen badge can satisfy a reader until reported. Display the reason for any escalation.
3. Staff call for help through a powered relay or radio, or run to a colleague. Severing comms isolates reports. A damaged camera loses its view. Adjacent departments learn only what was transmitted. A friendly player standing elsewhere is not automatically guilty.
4. Reuse bounded squad orders. Select the nearest capable, reachable team with a fallback to local responders. Keep a physical roster. Count guards, loaded weapons, spare magazines and medics at generation. A reserve enters from a reachable muster point and stays spent. Routine staff return to their jobs when safe.
5. Keep background activity cheap. Sleep unloaded crews. Door events, alarm changes, damage and proximity wake local groups. Bound perception and pathfinding per update. Invalidate a route when a relevant door, pressure boundary or hazard changes. Use actual sight, hearing, movement, injury and interaction rules.

## Counterplay during combat

| State | NPC response | Player choices |
| --- | --- | --- |
| Suspicious | Look toward the sound, ask for a pass, hold a checkpoint | Leave, explain, show the work order, distract |
| Confirmed trespass | Shadow the suspect, call a partner, guard sensitive exits | Comply, bribe a willing witness, take a service path |
| Theft or sabotage | Secure the affected room, pursue last sighting, attempt detention | Return goods, jam local comms, disable a shutter, escape |
| Lethal threat | Take cover, warn civilians, return fire with a clear lane | Retreat, negotiate a ceasefire, suppress, flank or surrender |
| Lost contact | Check the last known position and likely exits, then reduce the search | Hide, change route, help casualties, extract |

A squad assigns one guard to hold a useful corner and one to investigate or flank along an independently reachable path. Do not move both through a single doorway under fire. Check friendly obstruction, ammunition, pressure and cover before advancing. Telegraph lockdown and give a door warning before closure. A medic drags wounded to cover. Engineers attempt local repairs when safe. Civilians seek a safe room and may help a rescuer. Wounded or outnumbered staff can withdraw, negotiate or surrender. Avoid infinite pursuit and shooting through unseen walls.

## Ship in playable slices

1. Start with Last Orders. Build a public diner, service-pass job, archive checkpoint and extraction. Prove a visitor can complete a useful visit without combat. Log actual access decisions and the chain of reports.
2. Add one guard pair, one technician and one operator. Test the same seed with cooperation, covert entry, overt assault and surrender. Test severed power, disconnected cameras, a dead duty officer, and a guard seeing only a teammate.
3. Extend the encounter roles to a movable salvage objective and a clinic rescue. Test carrying the patient, pulling a loaded crate, opening emergency exits from inside, and leaving without the objective.
4. Run all clearance floods on the seed corpus. Play blind with other players and record where they lose the exit, encounter an unexplained alarm, get stuck behind a lock or find a dominant route. Profile large-site wakeups and simultaneous searches before increasing populations.
