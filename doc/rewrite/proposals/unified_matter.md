# Unified matter implementation

The simulation uses Verdigris ownership and field workers. Bulk pressure is
already implicit. Diffusion uses explicit donor-limited fluxes. Gas changes use
the same sorted set of present species on both paths. Quantities are moles
and joules. An evacuated volume has zero mass and pressure with a finite
temperature fallback. A numerical trace floor removes amounts too small to
simulate, with losses visible in conservation accounting. The floor introduces
no artificial source of matter. No dilute species pool is planned.

## Implementation checklist

Check items only after integration. Storage layout and timing goals are
measurement targets. An unmarked item can be partly implemented.

- [x] Profile Southern Cross idle and occupied, gas counts and actual storage.
- [x] Share canonical substance identity, immutable phase properties and
      dynamic gas ids while preserving all 24 existing ids.
- [x] Inline O2, N2 and first additional species, sorted copy-on-write overflow.
- [x] Generalize flux storage and conservation to sparse mixtures, including
      bulk flow, diffusion, source and reservoir accounting.
- [x] Normalize trace amounts and empty states without NaN or artificial gas.
- [x] Verify chunk compression, sleep/wake, geometry and rotated grid interfaces.
- [x] Adapt active breach cadence up to 60 Hz, preserve elapsed simulation time.
- [x] Validate worker publication, atomic transfers, reservations and bulk reads.
- [x] Verify native gas registration and selector checkpoint rollback, and
      expose server health metrics.
- [x] Convert pipe gas, device transfers, arbitrary custom selectors and filters.
- [x] Convert DM bindings, readings, analyzers, alarms, exposure and breathing.
- [x] Integrate structure, composition, mass conversions and manufacturing.
- [x] Compile and index reaction rules, support heat, phase changes, particles,
      deposition, residues and typed events.
- [x] Enable player discovery, synthesis and persistence with functional traits.
- [x] Integrate optical effects, light emission and client appearance reuse.
- [x] Verify large gas registries, mixed laboratory air, two full station
      runs, sustained breaches, fire and optical thresholds, ship port gas
      movement and repeated registry rollback.
- [x] Replace fixed-width transport and publish worker timings and RAM usage.

The interface between the gas domain and DM uses numeric identifiers exact
in a DM number. A legacy selector uses bits 0 through 23. Dynamic filters
use even values starting at 2^24, the first interval with a two-unit ULP.


## Native gas implementation

A gas keeps its numeric ID for the world lifetime. A second registration of
the same canonical key must have the same properties. Filters support
explicit lists, inversion and a flag selector that also matches newly
registered gases. Built-in numbers 0 and 1 address oxygen and nitrogen
directly. Every cell stores a third ID and amount inline. The fourth species
creates a sorted tail shared by pinned snapshots until a write detaches it.
Exchange walks the union of the two adjacent samples. Cost depends on the
number of species present, even in a world with thousands of recipes.

The conservation vector keeps the original 24 positions and energy in
position 24. Runtime gas *i* uses position *i + 1*. Worker chunks only carry
extra ledger entries where those gases reach a reservoir. On publication,
traces at or below 1e-6 mol leave with their proportional thermal energy.
The field ledger includes this loss, and the trace-loss counters expose it
separately. Zero pressure and a safe temperature fallback represent vacuum.
Composition watches keep the original 24 component values plus four 16-bit
words encoding the sorted custom IDs and their 0.05 mol bands. This preserves
wake masks when an equal quantity of one custom gas replaces another.

A field uses the current worker step length, including any cadence grants.
Deferred time is held in seconds through rate changes. Pressure integration
rechecks its steepest live face after each solve. At 20, 40 and 80 kPa
differentials it requests 10, 30 and 60 Hz respectively, downshifting as
the gap closes. A large network separates connected breach regions from
unrelated rooms, including rooms that happen to share a fixed reservoir.
Diffusion retains its monotone step bound. These are internal integration
rates. DM receives a coherent frame on the normal publication cadence.

Before crediting a second owner, a transfer validates all debits on scratch
values in order. Repeated references to a cell see its remaining balance.
A debit may join a worker frame in progress. Pending writes then rebase on
the owner result. Refusal leaves both owners unchanged. Ordinary sources and
non-transactional reads continue asynchronously.

## Measurement and regression checks

On x64 release the inline mole store occupies 24 bytes, down from 96 bytes
for 24 f32 lanes. A turf gas cell takes 72 bytes, a transport flux 32,
a pipe sample 56 and a main-owned mixture 40, excluding overflow allocations.
The isolated registry test uses 4,097 identities. It exercises filtering,
pipe conversion, a vacuum breach, mass and energy conservation and reset.
The worker tests cover rate changes, backlog, rebasing, conflicting transfers
and isolation across shared vacuum. Run them from verdigris with
`cargo test -p vg-gas --test custom_matter`.

Set `VG_FIELD_PROFILE=1` on a test host for per-frame solver timings and a
gas census every 60 worker steps. The census counts simulated cells by
occupancy and reports the field store's default, uniform and dense chunks.
It runs outside the reported timing interval. The storage total covers the
chunk payloads and slot table and excludes separately allocated sparse tails.

### Southern Cross measurements

A RustyDream release host with a synthetic loopback client ran the Southern
Cross production image on a separate test port. The host selected 85 matching
native replacements. An unrelated stale replacement for `hooks_carry_rest`
ran as DM. The census found 49,714 simulated non-reservoir cells. The
starting distribution was 11,037 evacuated, 38,677 with two gases and none
using heap overflow. During the round 23 of the binary cells acquired a
third gas with no extra allocation. The registered roster contained 26
species. The gas store used 6,379,232 bytes with 316 dense chunks, 11 uniform
and 65,209 implicit. Geometry added 1,505,728 bytes. Those totals exclude
worker scratch buffers, DM and process-wide overhead.

The worker spends time in two separate tasks. The solid heat path used 16
diffusion substeps, each scanning the full reserved chunk table and resolving
three reverse neighbours for each written tile. The sparse update now splits
out just the listed slots, computes incoming faces once from the live edge
list and adds crossing fluxes in the original axis order. The number of
substeps and integration interval are unchanged. The server health counters
under `world.awake.field_turf_gas_` include `bulk_steps`, `peak_bulk_hz` and
`implicit_sweeps`.

Worker elapsed milliseconds, before and after sparse substep writes. Idle
covers the first 45 and 46 frames respectively after bootstrap and before
the first login. Playing compares the first 30 frames of the active round
with one connected player. All samples used 0.5 seconds of simulated time
per worker frame.

| Task | Median before | Median after | p95 before | p95 after |
| --- | ---: | ---: | ---: | ---: |
| Gas, idle | 2.60 | 2.24 | 3.71 | 4.95 |
| Heat, idle | 19.81 | 9.12 | 25.68 | 12.71 |
| Gas, playing | 5.19 | 2.64 | 6.01 | 3.80 |
| Heat, playing | 18.79 | 7.89 | 25.12 | 10.78 |

These are wall times on workers. They cannot be added to calculate main
thread tick time. The runs used the same image, with separate round seeds,
asset cache state and concurrent compiler activity. The first all-map solve
took 80.31 and 79.19 ms for gas and 47.10 and 19.49 ms for heat respectively.
Both reached 60 Hz locally. The first run saw one reservation wait of 11.52 ms
during play. The second saw two in the lobby at 11.81 and 2.04 ms and none
in the playing sample. These waits and the cold frame remain potential costs.

A separate four-thread release soak ran 4,000 simulated steps through a
48 by 48 breached room with a continuous source in 26.64 seconds. Run
`cargo test --release -p vg-gas --lib soak_implicit_bulk_memory -- --ignored`.
The focused RustyDream gas suite passed 24 tests twice, including restoration
of the discovery archive in a fresh process. The native snapshot test records
custom gas and selector registrations to disk, clears them and restores
twice, checking identities, heat and selector membership. From runtime run
`cargo test --release -p rustydream-bworld --lib snapshot::tests::direct_catalog_restores_ids_heat_and_filters_twice`.

The tests exercise the native gas checkpoint in isolation. Neither live host
was rolled back with a player connected. The ship port and fire tests use
the native fixtures. Visual signatures and overlay construction were tested
headlessly. A camera comparison in Dream Seeker was outside this run.

## Playing with engineered mists

Use a controlled-atmosphere alloy furnace. Pour two to four ingredients, in
whole reagent units, using a reagent container. Examine the chamber to see
the predicted settling temperature and whether anyone has made this blend.
Choose **Synthesize mist**. Use **Mist discoveries** to look up known ratios.
Scaling the batch or reversing pour order preserves its identity.

- Try 10 units of water and 10 of cleaner. The chamber gains two moles.
  In a sufficiently cool room, droplets settle and wash the floor where
  there is enough cleaner. The same gas in a sealed tank stays available.
- Try water and luminol for a glowing mist. Coolant lowers the settling
  temperature, so less material drops out at room temperature.
- Try water and carbon for a furnace treatment. Fire metal sheets in
  the charged chamber. Up to six units per mist can be captured for
  the usual melt, trace, slag and evaporation rules. A lower-pressure
  tank can take a sample from the chamber for a second furnace.

The furnace accepts water, cleaner, luminol, coolant, glycerol, sugar,
sodium chloride, silicate, carbon, silicon, iron, copper and drying agent.
The supported ingredients are curated so arbitrary reagent payloads are
never reconstructed from an untrusted text name. Recipes use game balance
values. They are not real-world chemistry instructions.

The key is the sorted reagent ids with integer counts divided by their
greatest common divisor. One reagent unit supplies 0.1 mole. The average
molar mass is the weighted sum of the component masses divided by the part
count. Heat capacity uses the same weights and converts joules per unit
per kelvin to joules per mole per kelvin. Each charge draws 100 joules per
unit and carries that energy and the medium's existing temperature into the
chamber. Polar chemistry structures raise the dew point. In the open below
that temperature, one quarter settles per eligible reaction pass. A deposit
takes its sensible heat out of the gas and applies the original reagents'
surface effects. It does not create a persistent liquid pool.

## Reaction ownership and boundaries

DM transformations retain bespoke effects and declare their own wake
thresholds. Native workers index these requirements by one required
species, preferring a less common gas over oxygen or nitrogen. Actual
reaction execution rechecks the current mixture. A cell that reaches
equilibrium stays awake for a newly ready reaction or unreported visual
change, then can sleep. Deposits require an open turf. Phase recipes that
convert gases validate stoichiometric mass, preserve heat plus the declared
enthalpy change and reject impossible temperatures. Cleaner boiled without
a condenser is the built-in phase example. Its vapour becomes mist five
kelvin below its boiling point, and sealed mist revaporizes on heating.

Boiling first offers each component to nearby condensers. Only the balance
enters the air. Established mappings such as water and oxygen retain their
existing gas identity. Other reagents register an immutable vapour and
droplet pair on first release. Every later discharge reuses that pair.
The existing gas phase program indexes the pairs and the furnace formulas.
Reagent-specific heat is converted to a per-mole basis. Where the ingredient
table has no measured molar mass, both phases use 0.1 kg/mol as a gameplay
default. The two phases of a given ingredient have identical mass.

Droplets carry heat and material through the same field, devices and pipes
as gases. The AEROSOL flag excludes them from ideal gas pressure. A filter
can still collect them. A sealed container retains the condensate until it
is heated again. On open turfs, a quarter settles per eligible reaction
pass, except cleaner which retains its existing immediate deposition.
A reagent's impurities travel as their own species. This tracks chemical
ratios without copying arbitrary holder data or living references into air.
Only player discoveries persist as recipes. Older saved furnace recipes
acquire the aerosol flag when restored.

Lung and skin exposure debit the sampled breath, including air supplied
by internals. The dose is capped by actual bloodstream capacity. Rejected
mask contents return to the source environment. Ignition removes fuel
from the atmosphere before invoking hotspot effects. DM continues to
own these gameplay effects. The native phase worker decides readiness
and applies phase arithmetic when the authoritative mixture reacts.

## Airborne chemistry migration

- [x] Separate pressure from transported matter in room, mixture and pipe calculations.
- [x] Give volatile reagents a stable species pair and native phase rules.
- [x] Preserve formula ratios, contaminant quantities and surface effects.
- [x] Use filtered breaths and the gas mixture for uptake and ignition.
- [x] Retire the sparse DM tile simulation and its separate scheduling and caps.
- [x] Verify the station build, restart and check the lobby.

December 16 verification passed 117 native gas tests (two ignored) and
20 focused RustyDream tests including the ownership audit. The rebuilt
station dispatched 34 lobby commands after initialization on port 1337,
with one connected client and zero host failures at tick 1290.25.
