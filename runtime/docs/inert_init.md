# Inert init in Rust

The inert path is `SSatoms.InitAtomInert()`, the init the game gives an atom type whose plan is `CTOR_INERT`. On the test
world 184,711 of the 202,274 atoms scanned take it, and 184,361 of those are `/turf/space`.
`crates/game-fast/src/inert_init.rs` runs it, and every proc it calls that matters, as Rust through the replacement table
(`docs/replacements.md`). The DM is unchanged: DreamDaemon runs it, and the runtime falls back to it per atom whenever the
Rust does not reproduce a case.

## What it replaces

Nine Effectful entries. Each one mirrors its compiled listing (`crates/game-fast/bodies/<name>.txt`) step by step, and the
lock pins every listing.

| Entry | Proc | Falls back to the DM when |
|---|---|---|
| `init_atom_inert` | `/datum/system/atoms/proc/InitAtomInert` | the boot phase timers are on; the plan bits are not a number; there is no argument list |
| `atom_table_initialize` | `/atom/proc/table_initialize` | the boot phase timers are on |
| `caps_init` | `/proc/caps_init` | the boot phase timers are on; there is no holder |
| `type_look_stamped` | `/proc/type_look_stamped` | never |
| `boot_created_hold` | `/proc/boot_created_hold` | never |
| `turf_instance_setup` | `/turf/proc/turf_instance_setup` | the turf has contents, or `contents` is not a list |
| `ctor_setup_rows` | `/proc/ctor_setup_rows` | a `name_prefix` row, or a row that is not a list |
| `open_air_start` | `/turf/open/proc/open_air_start` | not a map load |
| `space_appearance` | `/turf/space/proc/space_appearance` | never |

- **Generic.** Nothing is special to space tiles: each entry replaces one DM definition, whatever the atom.
- **Per-instance procs are their own entries.** `space_appearance` and `open_air_start` are examples.
- **DM work stays DM.** What the Rust does not inline (the starlight config read, the skybox tables, hooks, notices,
  `engine_holder_init`, the per-type table builders) is called as the DM, through `Native::call`/`call_def`. A config
  such as starlight is therefore read by the DM itself on every atom, never cached by the Rust.
- **Writes.** The Rust makes the same raw writes the DM body makes (`flags`, `datum_flags`, `edge`, `appearance`). A
  tracked var the body writes through a setter is written through the same setter.

Counters (always on, printed at the end of the boot report):
- `native <entry>: N in Rust; as DM: <count> <reason>, ...` for each entry.
- `inert atoms initialized in Rust: N of T types (...)`, broken down by type.

Debug flag: `BWORLD_NATIVE_AB=1` (below). `BWORLD_REPLACE=0` turns every replacement off for comparison.

## Step 0: where the time per inert atom goes

### Method

The machine is shared, so single boots are not comparable. Two in-process measurements were used:

1. **Sampled profile.** `BVM_PROFILE=1` with `BVM_PROFILE_STACKS`, folded by `tools/inert_profile.py`, gives every
   proc's inclusive time under `InitAtomInert` per atom type. It separates the once-per-type builders.
2. **Exact alternating A/B.** `BWORLD_NATIVE_AB=1` alternates DM and Rust on each outermost call of an inert entry in
   the same boot, timed with `Instant`, so both sides see the same load. It reports:
   - the time per outermost call;
   - the inclusive time of every call;
   - the time per `InitAtomInert` call, by type.

### Sampled profile (DM only, before)

`/turf/space`: 81.8 us per atom inclusive under `InitAtomInert`. On top of that, 6.15 s of once-per-type builders (see
B4 below).

| Proc under InitAtomInert (space) | us/atom, inclusive | Per-instance or per-type |
|---|---:|---|
| `/turf/table_initialize` | 31.9 | per instance (flags, holder, enrolment) around per-type lookups |
| `space_appearance` | 26.1 | per instance (edge and dust index from x, y, z); the 25 dust and edge appearances are per type (skybox tables) |
| `/atom/table_initialize` | 25.6 | per instance; the plan (`CTOR_PLAN_FOR`) is per type |
| `ctor_setup_rows` / `open_air_start` | 23.9 | rows are per type; running them is per instance (air registration by z) |
| `caps_init` | 22.6 | per-instance holder init and rx enrolment; own table, derived flags, verbs and enrolment lists are per type (cached) |
| `boot_created_hold` | 15.6 | per instance (the hold bucket of its turf) |
| `materialization_host` | 7.5 | per type (one host) |
| `turf_instance_setup` | 5.4 | per instance (lighting, glow, multi-z) |
| `type_look_stamped` | 1.4 | per type check, per instance stamp |
| `ready`, `starlight_value`, `register_open_air`, `frame_running`, `is_initialized` | 0.7 to 1.9 each | per type answers asked per instance |

The sampler put a few costs on single instructions, and these concentrations look like aliasing on a uniform loop:
- 3.75 s on one `GLOB.air_bulk_levels["[z]"]` index;
- 1.33 s on one global read in `materialization_host`;
- 2.1 s on the `appearance` write.

The exact A/B below is the measurement to trust.

### Exact A/B (same boot, alternating)

Two figures per entry, from boot `ab1`:
- **outermost**: the time of the replacement called on its own, timed as a whole;
- **inclusive**: the time of every call, nested ones included.

| Entry | DM, outermost (us) | Rust, outermost (us) | DM, inclusive (us) | Rust, inclusive (us) |
|---|---:|---:|---:|---:|
| `InitAtomInert` | 67.33 | 44.11 | 67.33 | 44.11 |
| `atom_table_initialize` | 29.57 | 22.69 | 22.30 | 14.27 |
| `caps_init` | 271.67 | 272.25 | 33.74 | 26.52 |
| `space_appearance` | 17.42 | 14.97 | 17.30 | 15.06 |
| `turf_instance_setup` | 28.07 | 29.38 | 15.33 | 15.09 |
| `type_look_stamped` | 15.79 | 14.27 | 11.89 | 10.21 |
| `ctor_setup_rows` | 11.65 | 9.84 | 10.08 | 6.92 |
| `boot_created_hold` | n/a | n/a | 6.91 | 4.76 |
| `open_air_start` | 4.39 | 3.65 | 3.21 | 2.13 |

`InitAtomInert` by type:

| Type | DM (us per atom) | Rust (us per atom) |
|---|---:|---:|
| `/turf/space` | 67.25 (92,185 atoms) | 43.96 (92,176 atoms) |
| `/turf/open/fixed/wall` | 89.41 | 57.01 |

The handful of inert `/obj/structure` types run a few calls each. Their figures are dominated by the first call's table
builds, so they say nothing about speed.

What this says:
- **The Rust saves 23.3 us per space turf.** That is 35 % of the per-atom path, about 4.3 s of CPU over 184k space turfs.
- **What is left is the DM the entries call.** The skybox and starlight procs, `engine_holder_init`, notices, and the
  lighting and multi-z procs in `turf_instance_setup`. `turf_instance_setup` gains nothing (15.1 vs 15.3 us): its cost is
  the DM procs it calls.
- **The next gains are per-type answers asked per instance.** `starlight_value()`, `ready()`, `is_initialized()` and
  `has_dynamic_lighting()` return one value per type or per world for the whole Atoms phase. A replacement may not cache
  them unless the cache is proven invisible, so each one needs its own replacement, through the table.

## Verify

1. **Effectful proof.** `tools/digest_pair.sh` boots one image with replacements off and on, from the same saved round
   state. The script restores `data/persistent` before each side, because a boot's round end writes filth (with its age)
   that the next boot loads.
   - It compares every global, every live object's vars and every list at the end of init.
   - Result: 1,228,014 digest lines compared; every object exists in both runs, in the same creation order, and every
     var, list, queue, rx record and appearance is equal. The two kinds of difference that remain are explained below.
   - **Clock readings.** Log timestamps, `init_time_ms`, and the per-step timing tables in milliseconds.
   - **Ref numbering, 154 lines.** These are text values that embed an object's `\ref` number:
     - `/obj/machinery/power/apc.pushed_cell_ref`, 6 APCs;
     - the `appearance_changer_[0x...]_map` names of one mirror's tgui module and its screen objects.

     In every case the object named is the same one by creation index (the APC's `cell` var is equal on both sides).
     Only its heap slot number differs.
     Since 2026-12-08 the compare checks this itself: each dumped point writes `NNN_refs.txt`, and a ref text is named by
     the object it resolves to (`docs/replacements.md`, "Effectful").
   - **Cause of the ref numbering.** The interpreter reclaims garbage only at nest 0 (`bvm/src/lifetime.rs`, `reclaim`).
     DM code that a replacement calls runs nested, so the garbage made during an inert init is freed when the
     replacement returns, not at the DM's own instruction boundaries. Freed slots then come back in a different order,
     and a later `new` gets a different slot number. That number is runtime allocation policy: DreamDaemon numbers
     references by its own scheme, which the runtime does not follow either.
   - **Reproduce.** First run each side separately: `DUMP=1 SIDE=off|on bash runtime/tools/digest_pair.sh
     data/ex-new/explore.exe <image> <out> "" "test-focus=data/runtime-boot/focus12.txt&staleness=bounded"`.
     Then run the same command with `SIDE=compare`.
   - Without the round-state restore, a second off boot differs from the first in filth (count and `age`), because it
     loads the first boot's round-end save.
2. **Parity.** `init_inert_parity` checks that the inert path and the full `InitAtom()` path leave the same state, for
   every inert type the map load initialized. It runs at the end of both digest boots (focus list
   `data/runtime-boot/focus12.txt`): with replacements on, the inert path is the Rust.
   - It passes on both sides, comparing 8 types: `/turf/space`, `/turf/open/fixed/wall`, and the inert shuttle engine,
     sign, bedsheet bin and coat rack.
   - `table_initialize`, `caps_init` and the rest are replaced for every atom, so the full path also runs them as Rust.
     This test therefore checks `InitAtomInert` against `InitAtom`. The digest is what checks the Rust against the DM.
3. **Test runs.** The A/B boot and the digest boots logged 0 runtime errors. In the A/B boot, the 11 focused tests pass.

## Boot before and after (paired)

Setup:
- `runtime/tools/pair_boot.sh inert1 data/ex-new data/ex-new 3`: one build, with the two sides booted at the same time,
  3 pairs.
- Side A: `PAIR_ENV_A="BWORLD_REPLACE=entry_signature|entry_value_signature"`, the replacements master already had.
  Side B: every replacement.
- Test world, `focus11` list. Seconds as the game reports them.

| | Atoms (s) | Init complete (s) | Atoms CPU (s) |
|---|---:|---:|---:|
| A (inert as DM), pairs 1/2/3 | 30.26 / 29.24 / 30.31 | 48.35 / 47.89 / 47.82 | 29.18 / 28.22 / 29.28 |
| B (inert as Rust), pairs 1/2/3 | 28.19 / 26.43 / 27.59 | 45.70 / 43.42 / 45.19 | 27.14 / 25.80 / 26.73 |
| median A to B | 30.26 to 27.59 (-2.67) | 47.89 to 45.19 (-2.70) | 29.18 to 26.73 (-2.45) |
| per-pair change | -2.07, -2.81, -2.72 | -2.65, -4.47, -2.63 | -2.04, -2.42, -2.55 |

All 11 tests pass on every boot.

The gain is a little more than the 23 us times 184k space turfs that the A/B gives (4.3 s of A/B-timed work, about 2.5 s
of interpreter CPU without the timing overhead). The reason is that `table_initialize`, `caps_init`, `type_look_stamped`,
`ctor_setup_rows` and `space_appearance` are also replaced for the atoms that take the full `InitAtom()` path: 315k
`table_initialize` calls in all.

## Deferred turf materialisation

**Idea.** Leave a default space turf uninitialized until something reads it. Initialize it on first touch, or once a
chunk is published.

**Upper bound.** After this change an inert space turf costs 44 us. At 184,361 turfs that is 8.1 s of CPU, which is
about 6 s of the Atoms phase at the wall/cpu ratio of these boots. Deferral would save at most that, minus the cost of
every turf something touches.

**What makes it hard.** Every effect of a space turf's init is read by something other than the turf:
- its appearance, by the map snapshot sent to clients;
- its air registration, by SSair's bulk levels;
- its `created` notice, by listeners on the location;
- its hold bucket, by the boot hold release;
- its rx enrolment, by the reaction tables;
- its `flags`, by `is_initialized` checks in any proc.

**What invisibility would need.** A read barrier on every way DM code can reach a turf: `locate()`, `block()`,
`range()`/`view()`, `get_step()`, `contents` and `loc` walks, `world` iteration, and the map stream. On each such read,
the turf would have to be materialised first, in DM order, so that later effects (notice listeners, rx order) happen in
the same sequence as a full init. The conformance tests would have to show, for every one of those paths, that the state
seen is the state the eager init leaves.

**Decision: not built.**
- The ceiling passes the 2 s bar.
- Invisibility cannot be proven with conformance tests in this lane. The barrier touches the interpreter's hottest
  paths (every turf read), and the order of notices and enrolments would change, which the digest would flag.
- The number is reported above instead: at most about 6 s of Atoms, before barrier costs.

## What the shared chunk grid should offer init

No shared chunk grid has landed. Net lane 2 (`feat/runtime-net-2`, paused) has a 16x16 chunk snapshot for the map
stream (`crates/bworld/src/mapnet.rs`), keyed by position, rebuilt from dirty marks. For init it should offer:
1. **A run of same-type default turfs as one unit.** A chunk, or a run inside one, records "N turfs of type T, every
   var at its type default". Init can then do the per-type work once and the per-instance work as a tight loop: the
   edge and dust index, the air level, the hold bucket.
2. **A per-chunk "all default" flag.** Set while no turf in the chunk has been written since the map load. Cleared by
   the same write points `mapnet.rs` marks (an appearance var, `relocate`, `replace_turf`). That is the precondition
   deferral would need, and the snapshot can send such a chunk from the type's appearance without reading 256 turfs.
3. **One grid.** The map stream and init both index by chunk. The grid belongs in `World` (one owner), not in the net
   code, so init does not build a second one.

## B4: per-type table builders

### Where the time is

Per-type table builds, from the sampled profile of the boot to init complete (290 sampled s in all; the unprofiled boot
is about 52 s of CPU, so multiply by about 0.18 for real time):

| Builder (inclusive, every call) | Sampled s |
|---|---:|
| `static_entries_build` | 45.2 |
| `table_build` (`table_build_chain`, `table_compile`, `table_validate`) | 29.9 |
| `stat_type_build` | 22.2 |
| `build_own_table` | 17.0 |
| `op_index_build` / `op_plan_build` | 14.6 / 14.4 |
| `op_validate_table` | 18.6 |
| `op_clash_candidates` | 3.7 (`sortTim` 3.4) |
| `rules_for_type` | 3.2 |

These are trees of DM procs, each tens of procs deep. Two things limit a direct port of one of them to Rust:
- a port must reproduce every list and datum the tree builds, in the same order;
- most of the time is spent in shared helpers the trees call.

The first step was therefore the shared helper with the clearest measured cost.

### `sortTim()` (`crates/game-fast/src/sort_tim.rs`)

The boot sorts 46,349 lists with `sortTim()`. Nearly all of them use `cmp_text_asc` (`sorttext(b, a)`) or
`cmp_numeric_asc` (`a - b`), for example every type table's op clash pairs.

What the DM costs: TimSort makes a DM comparator call per comparison.

What the Rust does:
- Sorts the list in place with a stable sort under the same comparator: `x - y`, or the interpreter's own `sorttext`.
- Leaves `GLOB.sortInstance` as `timSort()` leaves it: `L`, `cmp`, `associative`, and the `runBases`/`runLens` lists
  (empty, or one run of `n` from 32 items up). On that path `minGallop` is reset to 7.

When it falls back to the DM, by reason (each counted):
- another comparator (the reason names it);
- `associative`;
- a sub-range;
- an item that is not a finite number or not text, for the comparator in use;
- an alist, a `vars` list, or a list with associations.

The covered bodies pin the comparators and every `/datum/sort_instance` proc.

A first try replaced `op_clash_candidates()` itself, as a Pure entry. Pure verify refused it: its `sortTim()` call writes
`GLOB.sortInstance`. Replacing `sortTim()` instead takes the same cost and every other sort with it.

| | Calls | Taken in Rust | DM (us per call, A/B) | Rust (us per call, A/B) |
|---|---:|---:|---:|---:|
| `sortTim` | 46,349 | 22,762 of 23,180 timed on the Rust side; the rest are other comparators (166 `cmp_xform_asc`, 71 `cmp_type_text_asc`, 50 `cmp_behaviour_id`, ...), 49 associative, 29 lists with associations | 31.3 | 6.0 |

Verify: three digest boots from the same round state:
1. replacements off;
2. every replacement but `sort_tim`;
3. every replacement.

Comparing 2 with 3 isolates `sort_tim`. The 1,228,014 digest lines are equal except clock readings: no ref numbering
difference, because `sortTim()` calls no DM.

Paired boots. Side A runs every replacement but `sort_tim`; side B runs all of them.

| Run | Pair | Atoms change (s) | Init complete change (s) | Init CPU change (s) |
|---|---:|---:|---:|---:|
| Before the master merge | 1 | -0.42 | -0.34 | 0.00 |
| Before the master merge | 2 | -0.95 | -0.76 | -0.09 |
| Before the master merge | 3 | +0.26 | +0.73 | +0.77 |
| After the master merge | 1 | -0.75 | -0.98 | -0.80 |
| After the master merge | 2 | -0.63 | -0.87 | -0.84 |

Medians after the merge:
- Atoms: 27.05 to 26.37 s.
- Init complete: 44.87 to 43.95 s.
- Init CPU: 49.07 to 48.25 s.

Four of the five pairs gain. The gain is small, under 1 s, and it was first parked under the low-gain rule. Landed once
that rule was withdrawn.

### Getters (`crates/game-fast/src/getters.rs`)

Eight small DM procs that the init path asks per atom and that only read one variable. Each call into DM costs a frame;
these answer from the variable. All are Pure (checked by `BWORLD_REPLACE_VERIFY=1`: 0 failures). Each runs its DM for
the case where it would do more than read (a system not yet initialized, a value still null), counted by reason.

| Replacement | DM proc | Calls in a boot | As DM |
|---|---|---:|---|
| `lighting_is_initialized` | `/datum/system/lighting/proc/is_initialized` | 327,765 | 0 |
| `atoms_booting` | `/proc/atoms_booting` | 327,688 | 0 |
| `materialization_host` | `/proc/materialization_host` | 329,777 | 1, no host yet |
| `skybox_ready` | `/datum/system/skybox/ready` | 315,336 | 1, not initialized yet |
| `starlight_value` | `/datum/system/skybox/proc/starlight_value` | 315,336 | 1, not read from the config yet |
| `dust_appearance_index` | `/datum/system/skybox/proc/dust_appearance_index` | 310,263 | 0 |
| `system_ready` | `/datum/system/proc/ready` | 12,275 | 4, not initialized yet |
| `mapedge_appearance` | `/datum/system/skybox/proc/mapedge_appearance` | 5,074 | 0 |

Counts from the digest boot (`native <entry>` lines).

Verify. Digest of every replacement but the getters against every replacement, both from one round state
(`data/digest/g`): 1,227,989 lines.
- Equal except clock readings, the checkout revision (origin/master moved between the two boots: another lane landed) and
  312 ref-numbering values.
- **All 312 resolve to the same object on both sides** (`NNN_refs.txt`, `docs/replacements.md` "Effectful"): the screen
  objects' `assigned_map`/`screen_loc` (96 plane masters and 100 more screens), 20 APC `pushed_cell_ref`, 4
  `map_name`, 4 list lines. The getters remove a DM frame per call, which moves the moment a reclaim pass runs at nest 0,
  so freed ids come back in another order. No `stale` ref, no other difference.
- `init_inert_parity` passes on both sides.

Paired boots (`pair_boot.sh getters1 data/ex data/ex 3`; A runs every replacement but the getters, B all). The machine was
loaded by three other lanes (pair 3 most), so wall seconds swing; the interpreter thread's CPU is the steadier number.

| Pair | Atoms (s) A to B | Init complete (s) A to B | Atoms CPU (s) A to B | Init CPU (s) A to B |
|---:|---:|---:|---:|---:|
| 1 | 33.91 to 29.71 | 56.30 to 53.98 | 28.92 to 27.20 | 54.61 to 51.92 |
| 2 | 33.35 to 28.25 | 54.31 to 50.18 | 28.63 to 25.63 | 53.16 to 50.19 |
| 3 | 57.90 to 47.66 | 86.54 to 76.38 | 32.08 to 29.83 | 59.53 to 56.33 |
| median | 33.91 to 29.71 | 56.30 to 53.98 | 28.92 to 27.20 | 54.61 to 51.92 |

B gains in every pair: init CPU -2.69, -2.97, -3.20 s. All 11 tests pass on every boot.

### `look_cache_key()` (`crates/game-fast/src/look_key.rs`)

The appearance cache's key of an atom's next draw (`code/engine/present/look_cache.dm`): the type, then each var the
type's draw reads as a key part, then the base vars no look has set. Where the boot spends it (profiled boot, sampled
seconds): 5.77 s in the window that ends at "Initializations complete" (4.51 s under `boot_created_release()`, which
settles every atom the boot held back; 1.03 s under `refresh_look()`) and 3.67 s after it. In the test build the type's
var list is read through the shared cache's `guarded()`, which counts the lookup and checks the list against its
build-time snapshot; that check was 1.21 s of it.

What the Rust does:
- reads `look_cache_vars_of` for the type as `guarded()` does, compares the list with its snapshot, then counts the lookup
  (`guard_lookups`);
- builds the key text: `look_key_part()` per value (null `_`, a number or path as text, text `t...`, a file `f...`, `\`
  and `|` escaped as `look_key_escape()` escapes them), the base vars or `~` for each one `look_set_bits` marks, joined
  with `|` as `jointext()` joins them.

When it runs the DM (before anything is written), by reason: the type not in the cache yet (its builder runs), the
cache's store not resolved, a list that differs from its snapshot, a holder with activations (`look_cache_granted()`),
a holder with capability data, a value the key does not model (a primitive or proc path).

Counts in the digest boot: 334,108 calls, 332,677 in Rust; as DM 854 type not in the cache yet, 477 activations,
99 capability data, 1 store not resolved.

Verify. Digest of every replacement but `look_cache_key` against every replacement (`data/digest/c2`): 1,225,085 lines,
equal except clock readings (no ref numbering: the Rust frees nothing the DM would not). `init_inert_parity` and the
other 11 focused tests pass on both sides.

Paired boots (`pair_boot.sh c2a data/ex2 data/ex2 3`; A runs every replacement but `look_cache_key`, B all):

| Pair | Atoms (s) A to B | Init complete (s) A to B | Atoms CPU (s) A to B | Init CPU (s) A to B |
|---:|---:|---:|---:|---:|
| 1 | 26.08 to 24.88 | 44.04 to 39.48 | 24.66 to 23.74 | 47.97 to 44.05 |
| 2 | 25.72 to 24.08 | 43.14 to 40.92 | 24.77 to 23.48 | 46.94 to 41.97 |
| 3 | 24.22 to 23.17 | 39.88 to 37.23 | 23.03 to 22.45 | 43.41 to 41.19 |
| median | 25.72 to 24.08 | 43.14 to 39.48 | 24.66 to 23.48 | 46.94 to 41.97 |

B gains in every pair: init complete -4.56, -2.22, -2.65 s; init CPU -3.92, -4.97, -2.22 s. Most of it is after Atoms
(`boot_created_release()`). All 11 tests pass on every boot.

### What the inert Rust still ran as DM (`frame_running`, `turf_table_initialize`)

A profiled boot with every replacement on (`boot_profile_run.sh prof1 data/ex profile`) shows which DM the Rust inert
path still enters. Per space turf there were two DM frames left; everything else it calls is Rust:
- `/turf/table_initialize()`, the turf override the table path calls: `..()` then `turf_instance_setup()`, both
  replaced. 2.04 s sampled, nearly all of it the two Rust calls it makes; the frame itself is what goes.
- `/datum/materialization_host/frame_running()` (the library's override of the engine's stub):
  `!isnull(SSatoms?.active_batch)`, asked by `boot_created_hold()` per atom. 0.27 s sampled.

What it does not still run: `engine_holder_init()` is not entered for an inert type (its plan has no engine step); for
other types its 5.3 s sampled is the capability hooks themselves, 3.9 s of it the chemistry system's one-time build
(`chem_blocks_build()`, reached through `/datum/system/proc/ready` from a reagent holder's preinit), which is a tree of
DM builders, not a port. Notices, lighting and multi-z: the notice check, `SSlighting.is_initialized()` and
`atoms_booting()` are already Rust, and `HasAbove()`/`HasBelow()` are not reached while the map loads.

The two replacements:
- `frame_running` (Pure, `crates/game-fast/src/getters.rs`): verify boot 221,448 calls, 221,448 verified, 0 failures.
- `turf_table_initialize` (Effectful, `crates/game-fast/src/inert_init.rs`): calls the parent definition with the call's
  arguments and `turf_instance_setup()` by name, as the DM does. 315,661 calls in Rust, none as DM.

Verify: digest of every replacement but these two against every replacement (`data/digest/t2a`): 1,225,085 lines, equal
except clock readings and the checkout revision (origin/master moved between the boots). No ref numbering.

Paired boots (`pair_boot.sh t2a data/ex3 data/ex3 3`; A runs every replacement but these two, B all). Three other lanes
were loading the machine, so wall seconds swing by several seconds within a side; the interpreter thread's CPU is the
number to read.

| Pair | Atoms (s) A to B | Init complete (s) A to B | Atoms CPU (s) A to B | Init CPU (s) A to B |
|---:|---:|---:|---:|---:|
| 1 | 37.69 to 37.01 | 58.58 to 54.58 | 27.22 to 26.16 | 50.39 to 48.58 |
| 2 | 30.88 to 31.70 | 47.58 to 51.17 | 27.83 to 27.06 | 50.47 to 49.50 |
| 3 | 30.59 to 28.44 | 47.93 to 45.73 | 28.26 to 26.91 | 50.70 to 49.61 |
| median | 30.88 to 31.70 | 47.93 to 51.17 | 27.83 to 26.91 | 50.47 to 49.50 |

CPU gains in every pair: Atoms CPU -1.06, -0.77, -1.35 s; init CPU -1.81, -0.97, -1.09 s. Wall time is within the
noise (pair 2 lost 3.6 s of wall with 0.97 s less CPU). All 11 tests pass on every boot.

### `sortTim()`: two more comparators

Of the 874 sorts a boot still ran as DM, 475 were `cmp_xform_asc` (331) and `cmp_type_text_asc` (144), nearly all from
`xform_build()`: 0.57 s sampled of the 0.89 s the DM TimSort still took (the rest is under 0.05 s per comparator).
`sortTim()` now sorts by both:
- `cmp_type_text_asc`: `cmp_text_asc("[a]", "[b]")`, so each item's text (a path or text) compared by `sorttext()`;
- `cmp_xform_asc`: by `priority`, then `order`, both finite numbers of a `/datum/xform` (else the DM runs).

Counts in the digest boot: 46,848 sorts, 46,449 in Rust (was 45,974); 399 as DM, by reason: 102 `cmp_behaviour_id`,
102 associative, 69 `cmp_job_datums`, 46 lists with associations, 46 `cmp_slot_decl_order`, 18
`cmp_filter_data_priority`, and single sorts of a dozen other comparators. None of those shows in the profile.

Verify: a cross-build digest (`digest_pair.sh` with `OFF_EX`/`OFF_IMG`: the off side boots the build with the old
`sortTim()`, the on side the new one, the same 21 replacements on both (`OFF_REPLACE`, `REPLACE`), one round state):
1,225,085 lines, equal except clock readings.

Paired boots (`pair_boot.sh st1 data/ex2 data/ex3 3`: A the build with the old `sortTim()`, B the new one, both with the
same 21 replacements):

| Pair | Static entries (s) A to B | Atoms (s) A to B | Init complete (s) A to B | Init CPU (s) A to B |
|---:|---:|---:|---:|---:|
| 1 | 4.56 to 3.59 | 30.62 to 29.09 | 50.61 to 47.40 | 46.41 to 45.42 |
| 2 | 3.35 to 3.07 | 25.45 to 24.77 | 39.04 to 39.67 | 42.53 to 42.72 |
| 3 | 4.41 to 3.23 | 27.98 to 27.82 | 44.98 to 42.88 | 47.72 to 46.91 |
| median | 4.41 to 3.23 | 27.98 to 27.82 | 44.98 to 42.88 | 46.41 to 45.42 |

Static entries, where `xform_build()` sorts, gains in every pair (-0.97, -0.28, -1.18 s). Init CPU -0.99, +0.19,
-0.81 s: a small gain, about the 0.3 to 0.5 s the profile gives it, at the edge of the noise. All 11 tests pass.

### The four builders: no clean port (2026-12-08)

Own time against callee time through init complete (sampled profile `prof1`, inclusive of every call):

| Builder | Total (s) | Own (s) | Where the rest goes |
|---|---:|---:|---|
| `table_build` | 5.30 | 0.03 | `table_build_chain` 4.15 (compile, validate, merge), `declared_entries` of each type |
| `build_own_table` | 5.21 | 0.62 | `table_of` 1.31, `table_own_entries` 0.70, `link_entries_for` 0.58, `table_hook_flags_cached` 0.58, `own_validate_table` 0.43, `table_start_entries` 0.41 |
| `stat_type_build` | 2.88 | 1.58 | `stat_index_inputs` 0.74, `stat_defs_declared_under` 0.19, `stat_contrib_from` 0.11 |
| `static_entries_build` | 6.54 | 0.91 | `static_compile` 2.38, the engines' `static_built` (transformation 1.28, type_trait 0.60, loot 0.26), `declared_static_blocks` 0.73 |

- `table_build` and `build_own_table`: almost all of the time is in the DM trees they call, which create datums and lists
  per type (a port must make every one, in order, for the digest serials). Porting the frame alone gains nothing.
- `static_entries_build`: its own 0.91 s is mostly the `typesof()` list walk; the rest is per-engine `static_built()`
  procs that each build datums of their own. No single clean piece.
- `stat_type_build`: the one with real own time. The candidate was a fast path for a type with no stats and no
  contributions (the DM allocates an info and nine lists, finds them empty and records FALSE). It was written and boot
  counted, and it never applies: stats are declared on `/datum` and `/atom` (`STAT(/datum, ...)`, `STAT(/atom, ...)`), so
  every one of the 3,807 types built at boot has declared stats (3,807 of 3,809 calls fell back for that reason; 2 because
  the index was not built yet) and the DM builds a full info for each. A port would be the whole proc (stat defs,
  formula reads, ranks, `stat_check_contribs`, `stat_untracked_propagate`), not a clean one. Not landed.

What would move these: making the per-type work lazier in the DM (a type's info built when a stat is first read rather
than for every type at boot), which is a DM design change outside this lane's rule.
