# Unified matter · things the crew will ask Science to make

Second design pass · 14 December 2026 · Proposal only

**The test for a new material is whether someone would cross the station to get something made from it.** A successful experiment gives someone a new move, a new way to use a familiar item or a reason to get friends together. No contract, payout or research points required.

## What I would put in the first playtest

Give Science a tray of free sample blanks, three sample materials and a short stretch of workshop floor. Pick a blank, apply a sample, and try it immediately. A first attempt should take under a minute. Give the player back the blank when they strip it. Production copies cost ordinary stock. No mandatory assay, interdepartmental order, calibration or certification.

**Start with a delivery puck.** Put a small item in it, aim down the hall and slide it. Anyone can catch it or open it. A bartender can pass a drink down the bar, a coworker can send a missing tool across a gap, and two bored scientists can play air hockey. The puck carries one small, closed item. It cannot trigger its contents, hurt anyone or bypass a closed door.

| Material behavior | Try it on the puck | Try the same behavior elsewhere |
|---|---|---|
| Springy | Bank it off a wall to reach someone around a corner. Each bounce loses speed. | A portable bumper turns a cargo sled around a bend. |
| Grippy | It sticks to the first surface it hits. Pull it off by hand. | A tool with a grippy finish stays where you put it on a hull during EVA. |
| Shape memory | A short toss leaves it flat until it reaches its destination, then it unfolds into a serving tray. | A folded stool or handcart opens where you set it down. |

The player chooses one behavior. The first build only needs the puck, springy and grippy finishes, a catch action and a regular wall. Check whether two other players start doing anything interesting with them before adding more. Keep speed, range and collision on the existing movement path. No universal item collision rewrite to ship a toy.

### Two follow-up experiments competing for the next slot

**Bottled weather.** Give the bar a small weather globe. A sample of an invented working fluid moves through a visible cycle when the globe is warmed and cooled. A mist becomes a low rolling cloud, a shower of glittering crystals or beads that climb a chilled surface. Players can give the globe a name, sell it as a furnishing or scale the same effect up in a sealed greenhouse display. A player chooses the appearance and the trigger through a pair of compatible ingredients. The chamber has two controls, warm and cool. A customer can try it immediately. Keep decorative weather in the enclosure so other players can see and play without interference. Only fund open-air transport if a project needs to leave the globe.

**A pocket room.** Build on [inflatable structures](../../../code/content/structures/inflatable.dm). Toss down a folded kit, preview the clear footprint and deploy a booth, a picnic setup or a tiny field clinic. Pick one of two skins. A clear skin gives an observation bubble. An opaque skin gives a changing room or backstage area. Players choose the layout and bring the contents. Pack the empty kit back up. Occupied spaces, exits, doors and other people's property block deployment. A portable clinic supplies a workspace, never free medical equipment. Do not let portable rooms bypass normal access or substitute for permanent housing.

## Progression through things you can do

1. **Try it.** Start with working samples and stock blanks. See the behavior in the world. A printed example and a reset button are enough instruction.
2. **Remix it.** Put the same property on a second compatible object. The recipe book shows silhouettes of compatible products and one preview animation. Incompatible choices explain why before spending anything.
3. **Invent it.** Use one optional modifier that changes the trigger or result. A puck that grips on its second contact can bank around a corner and park. A weather globe that responds to room lighting changes with the venue. Only expose combinations with explicit interactions.
4. **Share it.** Name the recipe, produce a copy or leave a sample on the lab counter. Anyone can use the product. Let repeat customers order a known design in one click. Save a favorite procedure once notebooks exist.

No timed tiers. A new player can skip straight to a published design. Rarer inputs open odd combinations. Basic ingredients should be good enough to make the most entertaining things.

## What the departments do

Chemistry chooses what a substance does. Metallurgy makes a useful form such as a springy rim or folding frame. Materials engineering decides which object gets the behavior. Atmos controls how a working fluid changes when compressed, warmed or released into a chamber. These are opportunities to collaborate. A single player can try the whole experiment with stock inputs. No four-person production chain for a first attempt.

**An ordinary pump is still one pump.** Install, power, set pressure. No new service parts, custom controller, maintenance schedule or material prerequisites. A machine gets at most one optional operation when a real use demands it, such as “match this sample” on a filter. The people operating the station should be able to ignore the expansion entirely.

## What to cut and what to measure

- Cut specialist diagnostic coatings, six-part machine assembly, compulsory material testing, progression by filling bars and routine recipes with extra steps. Give diagnostic features directly to existing tools when they solve a real usability problem.
- Retain the technical model below as reference for features that earn their place. Defer the general gas rewrite, custom thermal networks, exhaustive property migration and secondary material slots. Existing gases, pumps, medicines and recipes must keep working.
- Put the workshop near foot traffic for the playtest. Give the players no objectives. Observe time to first successful use, whether they voluntarily make a second design, whether another player asks for a copy, and whether anyone uses it outside the lab. Ask what they would miss next round. Stop expanding any feature that only gets used for a reward.
- If the puck plays well as a standard item but nobody swaps the material, ship the puck and drop that customization. If the globe only looks good once, offer it as a decoration. A useful item does not automatically justify a research system.

## Technical reference · deferred until a product needs it

## What is shared

**Substance** means one registered kind of stuff. **Composition** means measured quantities of those substances. **Structure** means how they are arranged. **Part** means a shape made from one or more portions. A tube, a powder and a plate of the same copper have the same chemical identity. An oxide and its metal have different identities. A mixture of two gases has not automatically become a compound.

One registry resolves gas IDs, reagent IDs, ores, material names and trace aliases to explicit substance IDs. Only aliases for the same substance share an ID. Never merge by display name or elemental formula. Retain isomers, the difference between an ion and its metal, and fictional materials. A known alloy is a starting composition and process preset. A custom alloy is a batch, never a new global substance for each ratio.

### Candidate shared data by application

| Record | Fields | Rules |
|---|---|---|
| Substance identity | stable ID, name, icon, color, family, supported phases, default phase, legacy aliases | Family is metal, ceramic, glass, polymer, organic, mineral, fluid or exotic. It selects defaults. Phase is separate. |
| Physical constants | molar mass in g/mol when gas-capable, solid and liquid density in g/cm³ where supported, specific heat in J/g·K per supported phase, thermal conductivity in W/m·K | Fictional values can be authored. Import existing gas heat capacities with explicit unit conversion. |
| Phase transitions | optional melting and boiling temperatures in K at reference pressure, fusion and vaporization energy in J/g, optional pressure bands for supported conversions | Only declared transitions run. Decomposition can supersede boiling. No new reaction is implied by a temperature alone. |
| Chemistry | optional existing block structure or ion pair, derived tags and formula, solvent compatibility, solubility bands, volatility band, hazard and exposure references | The existing chemistry declarations own these. No parallel hand-maintained formula. |
| Solid defaults | strength, toughness, hardness, flexibility, electrical conductivity, corrosion resistance, clarity, service temperature in K, optional trait strengths and processing response | Seven ratings from 0–100, temperature in K. Family defaults with per-substance overrides. No solid properties required for gas-only substances. |
| Composition | entries keyed by substance ID and phase with nonnegative quantity, optional reference to existing payload such as blood identity | Physical mass is the exchange basis. Bulk and traces use the same entries. Never lose a trace because it rounded to zero on the display. |
| Physical portion | composition, total thermal energy or existing authoritative heat-store reference, optional solid structure, batch ID | One thermal owner. Temperature is derived from heat capacity and energy, with transition energy accounted for. Separate phases can share a vessel. |
| Processed solid | temper 0–100, flaws 0–100, optional existing field treatments | Temper is soft to hard. Flaws combine voids, cracks and poor mixing. No independent grain, stress, porosity and crystallinity controls in v1. |
| Manufactured part | shape preset, dimensions, core, optional surface layer, optional second face and sealed fill, condition 0–100 | Each layer or fill references its own amount and composition. Scrapping recovers only what remains. Condition belongs to the item. |
| Batch record | lot ID, parent lots, contributors, operations, yield, cost, assay result, model version | Keep history outside the hot simulation. Copies share history until processed. Store actual provenance only where it matters. |
| Knowledge | observer or lab, sample or design ID, measured properties and uncertainty, saved procedure, test conditions, version | Knowledge controls what the card reveals. Scanning never changes actual quality. |

A profile describes capabilities, not a required field on every physical object. Common stock shares immutable values. Unchanged map walls, room air and individual pills do not get a new DM datum per property, particle or tile.

### Units and conservation

* Keep familiar readouts. Chemists see units and concentrations, metallurgists see sheets and mass percent, Atmos sees molar fractions and kPa. The details drawer shows the conversion. Every supported reagent has an explicit grams-per-unit conversion, every sheet a defined volume or mass, every gas a molar mass. No universal “one unit equals one sheet” conversion.
* Use one quantity per entry. Existing native atmosphere arrays stay in moles, with mass calculated for transfers. The same gas must never be stored again in a second live list. For example, 2 mol of a fictional 30 g/mol coolant corresponds to 60 g. Condensing 45 g leaves 0.5 mol in the gas. The condenser must remove the associated heat.
* Split by fraction, keeping the unrounded remainder in the source. Merge by summing each constituent and its energy. Reject incompatible stacks or keep their lots separate until explicitly remelted. Preserve different surfaces, temper, payloads and assay status.
* Physical separation moves species. A chemical reaction changes species using declared input and output yields, including residue, gas and energy. Validate mass balance, and element balance when structures support it. Keep unconverted legacy recipes behind their existing boundary until their yields balance. Vented, spilled or discarded material has a named destination. No silent conversion of an unsupported reagent to a useful solid.
* Purity always has a target. A correct two-component alloy can be 100% on specification. A contaminant is a constituent that interferes with this particular use. Carbon may be intentional in one batch and unwanted in another. Qualifying a load never deletes its impurities.

## What each discipline actually does

| Discipline | Player decisions | Normal readout | Advanced readout | Handoff |
|---|---|---|---|---|
| Chemistry | Choose route, solvent and separation. Trade speed against yield or purity. | Product, yield, biggest impurity | Structure, phase amounts, concentrations, solubility, volatility, hazard, residues, process temperatures | Purified stock, polymer feed, coatings, coolants, recovered gas |
| Metallurgy | Blend feedstock, choose furnace environment and cooling or working preset | Composition, temper, flaws | Melt range, trace effects, mass recovery, thermal history, property deltas | A reproducible bulk material with an assay |
| Materials engineering | Choose core, geometry, surface and optional fill. Test the actual part. | Two or three pinned performance results and cost | Full material card, layer contributions, failure mode, condition and operating limits | A working device, structural part or furniture design |
| Atmospherics | Separate, dry, heat, cool, compress and recover compatible gases | Pressure, temperature, leading gases and warnings | Volume, partial pressures, gas amounts, dew point for supported vapors, heat capacity and thermal load | A controlled chamber environment, dry fill or recovered process gas |

Chemistry determines what molecules exist. Metallurgy changes bulk composition and internal structure. Materials engineering changes how substances are arranged and used. Atmos determines the gas environment and exchanges heat and mass. All four can inspect the same sample. A single process owns each conversion. For example, a workshop requests a measured fill, Atmos debits the actual mixture, the workshop seals it, and only the pane owns the transferred gas from then on.

### Material properties and what the player sees

| Property | What changes in play |
|---|---|
| Strength | Load before permanent deformation. A thin frame can support more weight. |
| Toughness | Energy absorbed before cracking. A tougher pane survives a harder impact. |
| Hardness | Resistance to scratching and wear. A hard finish can still chip. |
| Flexibility | Reversible bending. Useful in seals and cables, undesirable in a rigid mount. |
| Electrical conductivity | Determines resistive loss for a given lead length and area. Insulation depends on the outer layer. |
| Thermal conductivity | Rate of heat transfer. Good for coolers, bad for insulation. |
| Specific heat | Heat needed to change temperature. A buffer can slow a temperature swing without improving steady insulation. |
| Service temperature | Highest continuous working temperature before degradation. Separate from melting point. |
| Corrosion resistance | Rate of attack by a compatible environment. The outermost intact surface is exposed first. |
| Density | Actual mass from amount and geometry. Hardening alone cannot increase mass. |
| Clarity | Visible transmission through the part. Tint and fogging affect appearance. Preserve existing gameplay sight rules until explicitly tested. |
| Optional traits | Existing effects such as luminescence, shape memory or piezoelectric response. Display only activated effects and their trigger. |

Do not add duplicate quality, brittleness, heat resistance or weight sliders. Derive failure descriptions from the properties and current use. The old weight and heat ratings can be displayed as compatibility projections during migration. An assay can always explain a number.

### A predictable starting model

Ratings are game balance values. Use current calibrated material definitions as the starting point. Bulk ratings start from mass-weighted bases. Apply authored blend effects, processing, traces and treatments, then clamp once. Each constituent participates once per effect. A trace bonus must taper into bulk behavior without a cliff. Actual mass and energy use physical quantities, never ratings. Use measured or authored transport values where available.

Proposed first tuning for a temperable metal, with neutral temper 50. Let t = (temper − 50) / 50 and f = flaws / 100. Round only the final display. Non-temperable materials ignore t.

| Rating | Proposed change from base |
|---|---|
| Strength | +12t − 20f |
| Toughness | −15t − 30f |
| Hardness | +20t − 10f |
| Flexibility | −10t − 10f |
| Electrical conductivity | −10f |
| Corrosion and clarity | Composition and surface effects specific to the material |

**Worked example.** A sample starts at strength 60, toughness 65 and hardness 50. At 10 flaws and temper 50 it reads 58 / 62 / 49. At the same flaws and temper 90 it reads 68 / 50 / 65. The harder stock meets a wear target of 60 but fails a bracket's toughness target of 55. Temper 75 yields 64 / 55 / 59. A hard surface on the tougher core offers another solution. A coating changes surface wear without making the whole part tougher.

Geometry uses simple presets. Solid mass is density times volume. For a layered pane, sum thickness divided by thermal conductivity for each layer and add a calibrated sealed-gap resistance. Heat flow equals area times temperature difference divided by that total resistance. Use an effective gap value that includes convection. The heat removed on one side enters the other. An actual cooler must have a heat sink. No per-frame finite-element simulation.

## Custom gases · architecture decision

A player-made vapor must be able to fill an otherwise empty canister, become the entire atmosphere in a chamber, travel through standard plumbing, condense back into the same substance and be recovered. Its behavior cannot depend on whether a programmer gave it a fast storage slot.

### What ships today

[Boil-off](../../../code/domains/world_model/reagents/vapour.dm) routes mapped reagents into real gas mixtures and other reagents into [chem_vapour](../../../code/world/systems/chem_vapour.dm). The second route stores units and temperature by tile. It cools, condenses, spreads to reachable neighbors, feeds breathing and handles ignition. A two-second cadence, 200-tile cap, 120-unit tile limit and small-residue cleanup suit short-lived clouds. The bookkeeping for condensed units does not itself provide a recoverable liquid. The air alarm's [trace channel](../../../code/domains/atmos/gas_reading.dm) is a separate sum of two known partial pressures.

The [gas registry](../../../verdigris/domains/gas/src/gas/ids.rs) has 24 species and explicitly tests the 24-bit DM selection limit. [Room cells](../../../verdigris/domains/gas/src/cell.rs), [pipe regions](../../../verdigris/domains/gas/src/pipes.rs) and [portable mixtures](../../../verdigris/domains/gas/src/gas/mixture.rs) use fixed-size arrays. Appending one entry per invention would multiply most of the cost across the world, including rooms that have never seen that gas.

### What a player invents

* **Blend.** Save a recipe for mixing existing species. A filter can separate them and each keeps its own phase behavior. Mixing a hundred ratios creates zero new species.
* **Compound.** A successful synthesis can produce a valid, previously unnamed structure. Start with a small fictional family of working fluids. Choose a backbone and up to two compatible groups from the existing block vocabulary extended with authored options. A backbone sets a phase envelope and heat storage range. One group tunes the condensation range and the other can add a visible response or surface affinity. Each has a cost such as reduced stability, reduced usable temperature range or a harder separation. Preview ranges in the lab. Measurements pin the result. Players choose a label and procedure, never raw coefficients or executable behavior.
* **Identity.** Validate structure, supported phase range, mass balance and bounded behavior before registering the product. Resolve a canonical structure and variant key to an immutable record. The same compound made elsewhere resolves to the same ID. Store names, contaminants, authors and assay information separately. Persist the structure and model version for notebooks, never a round-local numeric ID. Do not generate species for temperature, purity, aliases, gameplay metadata or ordinary alloys.
* **Dynamic profile.** Use the common constants plus gas heat capacity, supported saturation curve or pressure bands, latent heat, stability envelope, optical response, filter affinities, sensor classifications and declared interaction families. A small set of shared responses handles all generated species. Only approved phase transitions, products and interactions exist. Keep breathing and alarm classification explicit. Unknown samples must never silently appear as clean air.

### One atmosphere with two storage layouts

1. Keep the existing dense slots for common gases. Add an optional sorted collection of other species IDs and moles, allocated only on occupied mixtures. A custom fluid at 100% concentration uses exactly the same physics as oxygen. Sparse refers to how many kinds are present. Never promote, demote or discard a species because its concentration crossed a threshold.
2. Extend the native conserved-quantity solver itself. Total pressure uses all moles. Heat capacity sums all species. Keep one thermal energy balance. Compute a face's bulk outflow once and transport the upstream fractions. Diffuse over the union of species on both sides, including species absent at the destination. Use the same substep, limits, energy flux and commit for both layouts. Skip additional work on ordinary faces. The fixed-width field kernel is the main redesign. A parallel DM diffusion pass would diverge.
3. Carry the same composition through pipe merges and splits, portable mixtures, transfer, clone, equalization, disposal, reservoirs, heat exchange, saves and reads. Replace public numeric mask selection with compiled selectors for all, none, explicit species, exclusions or property families. Internally a selector may still use a common mask plus sparse IDs. Explicitly distinguish an empty selection from the old zero-means-all behavior. Check device scheduling, reaction gates, overlays, alarms and cache revisions for changes involving only new species.
4. Let existing chemistry drive valid synthesis. Use indexed interaction families for gas responses and partial pressure for condensation at the device surface. Return condensate to an actual receiver or film and account for heat. Do not consume input when storage is full. Start with supported devices. Until open-room phase behavior is implemented for a given product, limit it to closed experimental apparatus and label the limitation. Do not ship free venting until the space, breathing, analyzer and recovery paths agree.
5. Adapt legacy vent, breath and fire callers to one authority per substance, then retire the duplicate vapor path for migrated species. Airborne droplets and dust may remain separate non-pressure-bearing suspensions. Limit novelty at synthesis before charging inputs if benchmarks require it. Never drop mass from an accepted mixture to meet a tile budget. Test wide releases and deliberate mixtures of many distinct species before setting a launch budget.

### Existing equipment and first new behaviors

| Existing equipment | Change | New action |
|---|---|---|
| Gas analyzer and air alarm | Enumerate present species, show partial pressure, warning class and sample fingerprint. Group small readings visually only. | Match an unfamiliar reading to a sample without knowing its trade name. |
| Canister, pump, manifold, portable tank | Retain existing controls. Preserve composition through every transfer. | Move a pure custom gas with ordinary equipment. |
| Filter and scrubber | Keep presets, add a scanned specimen slot and property-family selections. | Separate a named product and return it to a recovery tank. |
| Heater, condenser and reagent vessel | Share the same transition and transfer accounting. | Collect a real liquid and reuse the recovered material. |
| Furnace and workshop | Read the connected chamber's actual composition. Apply the existing material response model to installed parts. | Change processing conditions or fabricate a part that responds without manual control. |
| Multitool and test stand | Record a before/after operational result. | Save a reproducible procedure with its test conditions. |

These are candidate integrations for future free gas transport. Keep the [material response system](../../../code/content/materials/engineering/material_responses.dm) as the home of product behaviors. The workshop prototype requires no new gas transport.

### Migration gates

- Compare unchanged standard rooms, pressure readings, pipe flow, breathing, alarms and tick cost against today's simulation. Measure memory, mean and p95 with zero, one and many extra species. No cost claims before profiling.
- Use a test twin of a standard gas with identical constants in dynamic storage. Compare pressure, heat, transport and selective filtering across containers, pipes and turf. Assert mass and energy ledgers including reservoir exchange, condensate and machine work.
- Test a pure custom gas, two identical discoveries under different names, a blend with a shared component, a split pipe, a full receiver, an empty filter, a trace-only change and a release across more than 200 tiles. Verify dilution and recovery preserve the species. A successful canister demo alone is insufficient for station release.
