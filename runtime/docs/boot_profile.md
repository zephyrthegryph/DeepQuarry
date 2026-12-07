# Boot profile: where the boot goes, and what could be native

Lane `feat/runtime-boot-profile-1`, 2026-12-07. One world: the test image of `pair_boot.sh` (`fluffstation.test.dmb` of
master 0add05071c, the 256x256 test world, `focus11` params, `staleness=bounded`). This is the world every speed lane has
measured; Southern Cross (`--full-map`) was not profiled.

## How it was measured

- **Profile:** `BVM_PROFILE=1 BVM_PROFILE_STACKS=<dir>` (new, bvm `stackprof.rs`, bworld `stackdump.rs`). One instruction in 64
  is timed (as before); each timed instruction is now charged, less the synchronous nested calls it made, to its whole call
  stack (procs of the fibers below a nested `call_sync` included) with a leaf naming the opcode and whether its decoded form
  or the generic path ran it, and to the type of the outermost frame whose `src` is an atom. Host-class opcodes are timed on
  every run (exact totals and calls). Verdigris and rust-g calls are timed per function, argument/result conversion apart
  from the work inside. A window is written at every `System X initialized` line, after the global initializer, after the
  map load, at `Initializations complete` and at exit. Tables: `python3 runtime/tools/boot_profile.py`; runs:
  `runtime/tools/boot_profile_run.sh` (one boot, plain or profiled), `runtime/tools/boot_pair_dd.sh` (our boot started
  when a DreamDaemon focused run spawns its world, both at normal priority).
- **Clock bias:** Windows' clock ticks at 100 ns, so an empty interval reads 0 ns; a `now()`+`elapsed()` pair costs 64 ns,
  about one clock read (32 ns) of which falls inside each timed interval. The tables take 32 ns off each timed instruction
  (`--timer-bias-ns`). Proc and opcode totals below are sampled VM time ("sampled s"); to read them as unprofiled seconds,
  multiply by about **0.6** (Atoms: 34.0 s plain against 50.2 s sampled in the profiled run; boot to init complete: 49.4 s
  against 85.6 s).
- **Machine:** shared. Other lanes' test worlds and a game the user was playing ran throughout; one binary's Atoms moved
  between 24.6 s and 38.1 s across plain runs. Ours-against-DreamDaemon numbers are therefore **paired** (the two worlds booting
  at the same moment, 3 pairs, medians). DreamDaemon below-normal priority (the harness default) made it lose to ours under
  load; every DreamDaemon run here used `BUILD_PRIORITY=normal`.

**Paired boots** (seconds, medians of 3; ours = `explore.exe` of this lane, plain):

| | Static entries | Atoms | Init complete |
|---|---:|---:|---:|
| ours (38.11 / 33.96 / 26.99 Atoms) | 4.08 | 33.96 | 49.38 |
| DreamDaemon 516 (31.27 / 22.05 / 26.10 Atoms) | 3.76 | 26.10 | 40.04 |
| ratio | 1.09 | 1.30 | 1.23 |

**Profile overhead:** profiled boots (same binary) Atoms 62.9 / 64.9 / 76.2 s and init complete 91.3 / 93.1 / 113.8 s against
the plain median 34.0 / 49.4 s: about **2x** (the per-instruction counter, allocation counting, the stack copy before every
instruction that may nest, and the exact timing of every host-class opcode). Shares between procs are what the profile gives;
absolute seconds come from the plain runs. DreamDaemon's own profiler (`-profile`, `boot_profile=1`) slows it too: Atoms 41.65 s
profiled against 26.10 s plain (about 1.6x).

## Answer in one paragraph

The boot is not a few heavy procs. **About 72 % of the sampled VM time (61.3 of 85.6 s) is the decoded simple instructions themselves**
(field reads 18 s, field writes 7 s, statement markers 7 s, list index 7 s, branches and tests 9 s, calls/returns 5 s of 85.6 s
sampled), spread over 7 700 procs: the top 10 procs hold 26 % of own time, the top 60 hold 56 %, and procs each under 0.1 % of the
boot hold **23 %**. Only a faster interpreter moves that part. What a native fast path can take is listed below: in all about
**8-10 s of the 49 s boot** (unprofiled), most of it in four boot-time table builders (static entries, chemistry, research,
the per-type declare tables) and two per-turf procs over the 184 361 space turfs. The largest single item, InitAtom's own
per-atom work (30 us each), is class C.

## Ranked candidates

Seconds: "sampled" is the profiled VM time (whole boot to init complete, the proc's total with everything it calls);
"≈ plain" is sampled x 0.6; "saved" assumes the Rust does the data work in a tenth of the time and keeps the DM objects and
callbacks it must still create or run. Fit: the coordinator's design `_briefs/runtime_replace_table_design.md` (lane
`feat/runtime-replace-1`): kind, the procs it would need in `covers`, whether it writes a var with a generated setter, whether
anything it calls can sleep.

### Class B: game procs that are pure data work (movable into Rust as a replacement; DreamDaemon keeps the DM)

| Rank | Proc (file) | sampled s | calls | ≈ plain s | saved s | What it does | Reads / writes | Fit to the replacement design |
|---:|---|---:|---:|---:|---:|---|---|---|
| B1 | `/datum/system/chemistry/proc/initialize_chemical_reagents` -> `chem_blocks_build`, `chem_routes_build`, `chem_routes_install` (`code/domains/world_model/reagents/blocks/structure.dm`) | 4.25 | 1 | 2.5 | 2.0 | builds the reagent structure index and the reaction routes from the declared structures | reads `GLOB.chem_declared_structures` and the reagent prototypes; writes `GLOB.chem_structures`, `chem_structure_index`, route tables (new datums) | **Effectful.** covers: `chem_blocks_build`, `chem_routes_build`, `chem_routes_install`, `/datum/chem_process/condense/chem_variants`, `/datum/chem_structure/proc/has_group`, `sortTim` with `cmp_text_asc`. Writes globals, no generated setter seen (to confirm with the tracked list). No sleep on the path read. Runs lazily inside the first fuel tank's `Initialize` (`add_reagent`), so in the Atoms window it shows as one fueltank costing 4.3 s. |
| B2 | `/proc/static_entries_build` (`code/engine/declare/static_entries.dm`) | 5.23 | 1 | 3.1 | 1.5 | compiles every `STATIC_ENTRY` block into type tables, groups them, tells each static engine | reads the declared blocks (`declared_static_blocks`, 1.25 s), `typesof`; writes `SSstatic_entries` vars, creates `/datum/type_table` and entry datums, calls `engine.static_built()` per kind | **Effectful**, large: covers `declared_static_blocks`, `static_compile`, `static_table_groups`, `static_find`, `entry_signature`, `entry_value_signature`, `datum_signature`, `sortTim`, `cmp_numeric_dsc`, `cmp_type_text_asc`; the per-kind `static_built()` stays DM (`n.call`). The datums must still be DM objects (their consumers are DM), so half the time (object creation, list building) remains. No sleep seen. |
| B3 | `/datum/system/research/initialize` (techweb designs) | 4.36 | 1 | 2.6 | 1.0 (plus A2) | builds the design and node tables | writes design datums' `materials` through the generated `remove_materials()` (1 381 calls, 1.64 s: see A2) | **Effectful**; writes a tracked list through a generated setter (`/datum/design_techweb/proc/remove_materials`, `tracked_changed`): the setter must be in `covers` and reproduced, or called through `n.call` (then little is saved). Fix A2 first; then re-measure. |
| B4 | per-type declare tables: `/proc/table_build` (5 965 types, 4.64 s), `build_own_table` (4 464, 4.23 s), `stat_type_build` (3 629, 2.26 s), `plan_reader_type_build` (2 275, 0.55 s), `type_trait_table_build` (25, 0.45 s) (`code/engine/declare/`, `code/engine/refs/table.dm`, `code/engine/stats/contributes.dm`, `code/engine/change/plan.dm`) | ~8 (overlapping trees) | per type, on first use | ~4.5 | 2.0 | compile a type's CAPABILITIES entries into its tables on the first instance | reads the type's declared entries; writes per-type caches (`shared_cache`), new table datums | **Effectful**, per call (one type each), so it fits the per-proc table as is; covers the table compiler's helpers (`table_compile`, `compiled_entries`, `link_entries_for`, `own_validate_table`, `xform_compile`, `entry_make`, the signature procs). Large surface: a second or third replacement, not the first. The test build wraps every cache in `shared_cache/guarded` checks (below) that production does not run. |
| B5 | `/proc/entry_signature` + `entry_value_signature` + `datum_signature` (`code/engine/declare/entries.dm`, `type_lists.dm`) | 2.26 + 0.57 + 0.31 | 82 530 + 98 617 + 30 574 | 1.7 | **1.4** | the text key that tells two entries apart (kind, key, every argument by value) | reads its arguments, entry datums' `sig`, a datum's signature vars; writes nothing for leaf, entry and list values; for an atom or plain datum it may assign a shared-cache uid and fill `signature_vars_of`'s per-type cache | **Pure for the values seen at boot (numbers, text, paths, entries, lists, alists, capabilities)**; an atom or datum argument reaches `SHARED_CACHE_UID` / `signature_vars_of` (writes). Either cover `datum_signature` and `signature_vars_of` as Effectful, or declare Pure and let the replacement call the DM `datum_signature` for those values (`n.call`). No setter, no sleep. Smallest, cleanest first real replacement: self-contained, high call count, its output is a text the verify mode compares directly. |
| B6 | `/proc/rx_type_enrols` (`code/engine/actions/work.dm`) | 1.14 | 14 765 | 0.7 | 0.7 | "does this type declare every() work", meant to be cached per type | the cache `GLOB?.rx_enrol_cache` does not exist yet during Atoms, so every instance walks `rx_boot_flags()` (76 us each) | **Not a replacement:** a one-line game fix (make the cache exist before Atoms, or cache in a static). DreamDaemon pays it too (0.50 s self). |

### Class A: runtime-internal (no game change)

| Rank | Where | sampled s | calls | ≈ plain s | saved s | What | Note |
|---:|---|---:|---:|---:|---:|---|---|
| A1 | the decoded instruction loop (`fastcode.rs`) | 61.3 | ~770 M | ~37 | (interpreter work) | every simple instruction: GetVar 18.2 s (168 M), SetVar 7.3, DbgLine 7.3 (193 M), ListGet 4.7, Test/Jz/Not 8.9, CallGlob/Ret/End 7.5 | the thin-spread part; the speed lanes' target, not a replacement's |
| A2 | `list -= x` in the generated `/datum/design_techweb/proc/remove_materials` | 1.64 | 1 381 | 1.0 | 0.9 | 1.1 ms per call removing from a small assoc list | DreamDaemon: not in its top 60 (under 0.2 s). Suspected slow path in list removal (to trace with a host snippet). |
| A3 | `for(var/turf/T in area)` in `/proc/get_area_turfs` (`code/host/helpers/area_queries.dm`) | 0.84 | 46 | 0.5 | 0.4 | each call walks an area's contents (196 608 turfs in the world) | DreamDaemon: under 0.2 s. An area's turf list built per loop (IterLoad snapshot); a cached per-area turf list in the host is the fix. |
| A4 | generic-path opcodes | IterNext 1.31, IterLoad 1.12, Format 1.08, CallParent 0.94, Call 0.91, Length 0.70, CallName 0.56, GetVar (generic) 1.57 | 13.6 M, 2.7 M, 2.7 M, 0.75 M, 1.5 M, 4.0 M, 0.54 M, 8.7 M | ~4.9 | ~1.5 | instructions with no decoded form yet | decoded forms for iteration, `..()`, `call()`, `length()` |
| A5 | `x.vars` read as a list (inside `look_cache_key`, `datum_signature`) | (in C3) | 202 k | | | builds a vars list per read | a `vars[name]` read straight from the slot would cut most of C3 |
| A6 | `new` | 0.41 (host, exact) | 256 125 | 0.25 | small | object creation itself, nested `New()` excluded | small at boot |
| A7 | Verdigris and rust-g calls | crossing 0.02 s in all; work 1.36 s | 33 711 | | none | the FFI crossing is negligible; the work is `hook_register_world_turfs` (0.89 s, one call, same on DreamDaemon: 0.88 s) | nothing to gain |

### Class C: per-element DM shapes (only worth moving if the per-element work moves)

| Rank | Proc | sampled s (total) | calls | ≈ plain s | saved s if moved | What would have to change | Fit |
|---:|---|---:|---:|---:|---:|---|---|
| C1 | `/turf/space/proc/space_appearance` (`code/content/turfs/space/space.dm`) + its `CONFIG_GET(number/starlight)` per turf | 4.26 (+0.70 config `Get`) | 184 361 | 2.9 | **2.0** | nothing in the game: per turf it reads x, y, z, `world.maxx/maxy`, two skybox tables and writes `edge` and `appearance` | **Effectful**, per call (fits the table as is): covers `space_appearance`, `/datum/controller/configuration/proc/Get` (or read the config value once), `SSskybox.ready()` via `n.call` (cheap), `mapedge_appearance`, `dust_appearance_index`. `appearance =` goes through the host's own write (no reimplementation). `edge` has no generated setter (none in `code/engine/_generated/`). `update_starlight()` only when the starlight config is on (call it through DM). No sleep. The remaining cost is the host `appearance` write (about 4 us a turf). |
| C2 | `/proc/look_cache_key` (`code/engine/present/look_cache.dm`) | 4.09 | 202 245 | 2.5 | 1.8 | per atom: a text key of the type's draw vars and base vars | **Pure apart from its per-type cache** (`CACHED_KEY(look_cache_vars_of, ...)`): covers `look_cache_key`, `look_key_part`, `look_key_escape`, `look_cache_granted` (rare path: call DM); reads `A.vars[name]` (slots through `FieldKey` by name: the vars differ per type, so a key per (type, name) resolved on first use). No setter, no sleep. |
| C3 | `/datum/system/atoms/proc/InitAtom` own work | 6.23 self (47.3 total) | 203 578 | 3.7 | ~2 if the plan becomes data | per atom: plan lookup, flags, phase steps, `ctor_setup_rows`, `caps_init` (9.1 total), `table_initialize` (3.4), `turf_instance_setup` (4.5) | the per-atom DM chain (Initialize overrides, setup rows) must still run per atom; only a Rust loop over atoms whose plan says "defaults only" (most of the 184 k space turfs) could skip the interpreter. Needs the ctor plan as data the runtime can read and every skipped step proven a no-op. Not a first candidate. |
| C4 | the look pipeline at the end of Atoms: `refresh_settle_created` 6.24, `draw_drain` 5.91, `boot_created_release` 5.06, `type_look_stamped` 4.05 (401 k calls), `state_changed` 6.15 | overlapping, ~10 | per atom / per change | ~6 | unknown | each draw is DM (`draw()` procs of each type) | per element DM by design |

**Not candidates.** `shared_cache/guarded`, `verify`, `shared_cache_snapshot_matches`, `shared_cache_snapshot` (`code/tests/engine/test_only_defs.dm`): **3.5 s sampled self (about 2 s plain) of test-build checks** that the production build does not compile; a production-build profile would be that much lighter. `InitAtom` under `boot_phase_timers=1` on DreamDaemon pays `boot_phase_add` (3 s profiled): that param was off in every timing here.

**Recommended first real replacement:** B5 (`entry_signature` and its value helpers): self-contained, pure for boot's values, a
text result the pure verify compares, 180 k calls. Then C1 (`space_appearance`, effectful but small and per call), then B1
(chemistry), then B2.

## The tables (profiled run prof4; section 1 from the 3 paired plain boots)

Generated by `python3 runtime/tools/boot_profile.py data/boot-profile/prof4/stacks --ours data/boot-profile/prof4/run.out --ours-plain <3 paired run.out> --dd <3 paired DreamDaemon log dirs> --dd-profile <DreamDaemon profiled log dir>`. Ours in sampled seconds (x 0.6 for plain); DreamDaemon's profile in its own profiled seconds.

### 1. Per system (87 systems)

| # | System | ours s | ours profiled s | DreamDaemon s | ours / DD |
|---:|---|---:|---:|---:|---:|
| 1 | Atoms | 33.96 | 76.21 | 26.10 | 1.30 |
| 2 | Static entries | 4.08 | 7.08 | 3.76 | 1.09 |
| 3 | Atmospherics | 2.22 | 3.88 | 1.88 | 1.18 |
| 4 | Research | 0.96 | 3.63 | 1.01 | 0.95 |
| 5 | Mapping | 0.39 | 1.05 | 0.40 | 0.97 |
| 6 | Planets | 0.34 | 1.46 | 0.30 | 1.13 |
| 7 | Lighting | 0.26 | 0.51 | 0.24 | 1.08 |
| 8 | Radio | 0.23 | 0.44 | 0.22 | 1.05 |
| 9 | Early Assets | 0.15 | 0.14 | 0.26 | 0.58 |
| 10 | Robot Sprites | 0.11 | 0.34 | 0.08 | 1.38 |
| 11 | Contracts | 0.07 | 0.19 | 0.06 | 1.17 |
| 12 | Machines | 0.07 | 0.14 | 0.07 | 1.00 |
| 13 | Supply | 0.06 | 0.13 | 0.04 | 1.50 |
| 14 | Xenoarch | 0.06 | 0.18 | 0.05 | 1.20 |
| 15 | Shuttles | 0.04 | 0.11 | 0.04 | 1.00 |
| 16 | Flight Operations | 0.04 | 0.08 | 0.03 | 1.33 |
| 17 | Admin Verbs | 0.02 | 0.04 | 0.01 | 2.00 |
| 18 | Events | 0.02 | 0.04 | 0.01 | 2.00 |
| 19 | Access | 0.01 | 0.02 | 0.01 | 1.00 |
| 20 | Job | 0.01 | 0.02 | 0.01 | 1.00 |
| 21 | Wiki | 0.01 | 0.01 | 0.00 | - |
| 22 | Antag Job | 0.01 | 0.04 | 0.01 | 1.00 |
| 23 | Pai | 0.01 | 0.01 | 0.01 | 1.00 |
| 24 | native | 0.00 | 0.00 | 0.00 | - |
| 25 | Character Setup | 0.00 | 0.00 | 0.00 | - |
| 26 | Shuttle Star Movement | 0.00 | 0.00 | 0.00 | - |
| 27 | Solars | 0.00 | 0.00 | 0.00 | - |
| 28 | Turf Cascade | 0.00 | 0.00 | 0.00 | - |
| 29 | Chem Vapour | 0.00 | 0.00 | 0.00 | - |
| 30 | Garbage | 0.00 | 0.00 | 0.00 | - |
| 31 | Server Tasks | 0.00 | 0.00 | 0.01 | 0.00 |
| 32 | Profiler | 0.00 | 0.00 | 0.00 | - |
| 33 | Runechat | 0.00 | 0.00 | 0.00 | - |
| 34 | Vis contents overlays | 0.00 | 0.00 | 0.00 | - |
| 35 | power | 0.00 | 0.00 | 0.00 | - |
| 36 | Sensing | 0.00 | 0.00 | 0.00 | - |
| 37 | Sight | 0.00 | 0.01 | 0.00 | - |
| 38 | Pathing | 0.00 | 0.00 | 0.00 | - |
| 39 | Jobs | 0.00 | 0.00 | 0.00 | - |
| 40 | Requests | 0.00 | 0.00 | 0.00 | - |
| 41 | Explosions | 0.00 | 0.00 | 0.00 | - |
| 42 | Mail | 0.00 | 0.00 | 0.00 | - |
| 43 | Motion Tracker | 0.00 | 0.00 | 0.00 | - |
| 44 | UI Push | 0.00 | 0.00 | 0.00 | - |
| 45 | Asset Loading | 0.00 | 0.00 | 0.00 | - |
| 46 | Inactivity | 0.00 | 0.00 | 0.00 | - |
| 47 | Stat Panels | 0.00 | 0.00 | 0.00 | - |
| 48 | Blackbox | 0.00 | 0.00 | 0.00 | - |
| 49 | Watched bands | 0.00 | 0.00 | 0.00 | - |
| 50 | Metrics | 0.00 | 0.01 | 0.00 | - |
| 51 | Mobs | 0.00 | 0.00 | 0.00 | - |
| 52 | Lobby Art | 0.00 | 0.00 | 0.00 | - |
| 53 | Persist | 0.00 | 0.00 | 0.00 | - |
| 54 | Periodic Player Tips | 0.00 | 0.00 | 0.00 | - |
| 55 | Radiation | 0.00 | 0.00 | 0.00 | - |
| 56 | Chat | 0.00 | 0.00 | 0.00 | - |
| 57 | Ping | 0.00 | 0.00 | 0.00 | - |
| 58 | Vote | 0.00 | 0.00 | 0.00 | - |
| 59 | e0 night | 0.00 | 0.00 | 0.00 | - |
| 60 | system | 0.00 | 0.00 | 0.00 | - |
| 61 | Database | 0.00 | 0.00 | 0.00 | - |
| 62 | Database path | 0.00 | 0.00 | 0.00 | - |
| 63 | Time Tracking | 0.00 | 0.00 | 0.00 | - |
| 64 | Media Tracks | 0.00 | 0.01 | 0.00 | - |
| 65 | Input | 0.00 | 0.00 | 0.00 | - |
| 66 | Behaviours | 0.00 | 0.00 | 0.00 | - |
| 67 | SQLite | 0.00 | 0.00 | 0.00 | - |
| 68 | nerdle | 0.00 | 0.00 | 0.01 | 0.00 |
| 69 | Overlay | 0.00 | 0.00 | 0.00 | - |
| 70 | Proximity | 0.00 | 0.00 | 0.00 | - |
| 71 | Projectile steps | 0.00 | 0.00 | 0.00 | - |
| 72 | Point steps | 0.00 | 0.00 | 0.00 | - |
| 73 | Throw steps | 0.00 | 0.00 | 0.00 | - |
| 74 | Priority status effects | 0.00 | 0.00 | 0.00 | - |
| 75 | Fast status effects | 0.00 | 0.00 | 0.00 | - |
| 76 | Status effects | 0.00 | 0.00 | 0.00 | - |
| 77 | Ticker | 0.00 | 0.00 | 0.00 | - |
| 78 | Expedition | 0.00 | 0.00 | 0.00 | - |
| 79 | Transcore | 0.00 | 0.00 | 0.00 | - |
| 80 | HoloMiniMaps | 0.00 | 0.00 | 0.02 | 0.00 |
| 81 | Persistence | 0.00 | 0.01 | 0.02 | 0.00 |
| 82 | Emergency Shuttle | 0.00 | 0.01 | 0.00 | - |
| 83 | Points of Interest | 0.00 | 0.00 | 0.00 | - |
| 84 | Night Shift | 0.00 | 0.00 | 0.00 | - |
| 85 | Assets | 0.00 | 0.00 | 0.00 | - |
| 86 | tgui | 0.00 | 0.00 | 0.00 | - |
| 87 | Transfer | 0.00 | 0.00 | 0.00 | - |
| | **sum** | 43.13 | 95.80 | 34.66 | 1.24 |

### 2. Per DM proc, whole boot to "Initializations complete" (85.57 s sampled in the VM)

Top 60 by self time (own instructions; built-ins it ran in their own column):

| # | Proc | self s | built-ins s | total s | calls | self us/call |
|---:|---|---:|---:|---:|---:|---:|
| 1 | `/datum/system/atoms/proc/InitAtom` | 6.227 | 0.133 | 47.337 | 203578 | 30.59 |
| 2 | `/turf/space/proc/space_appearance` | 3.305 | 0.000 | 4.255 | 184361 | 17.92 |
| 3 | `/datum/shared_cache/proc/guarded` | 2.118 | 0.000 | 7.001 | 323051 | 6.56 |
| 4 | `/proc/look_cache_key` | 2.055 | 0.000 | 4.087 | 202245 | 10.16 |
| 5 | `/proc/entry_signature` | 1.697 | 0.000 | 2.263 | 82530 | 20.57 |
| 6 | `/datum/design_techweb/proc/remove_materials` | 1.563 | 0.000 | 1.642 | 1381 | 1131.44 |
| 7 | `/proc/ctor_setup_rows` | 1.304 | 0.000 | 3.068 | 186750 | 6.98 |
| 8 | `/datum/New` | 1.195 | 0.310 | 3.360 | 234302 | 5.10 |
| 9 | `/proc/refresh_sweep_track` | 1.172 | 0.000 | 1.317 | 15721 | 74.53 |
| 10 | `/proc/stat_type_build` | 1.139 | 0.000 | 2.259 | 3629 | 313.78 |
| 11 | `/proc/caps_init` | 1.131 | 0.000 | 9.097 | 203203 | 5.57 |
| 12 | `/proc/rx_type_enrols` | 1.128 | 0.000 | 1.136 | 14765 | 76.39 |
| 13 | `/proc/boot_created_hold` | 1.068 | 0.145 | 1.508 | 201390 | 5.30 |
| 14 | `/proc/type_look_stamped` | 1.042 | 0.000 | 4.053 | 401038 | 2.60 |
| 15 | `/proc/state_changed` | 0.927 | 0.000 | 6.153 | 77008 | 12.04 |
| 16 | `/datum/system/atoms/proc/CreateAtoms` | 0.873 | 0.059 | 48.029 | 1 | 873236.74 |
| 17 | `/atom/proc/table_initialize` | 0.864 | 0.000 | 3.351 | 184712 | 4.68 |
| 18 | `/proc/get_area_turfs` | 0.839 | 0.000 | 0.839 | 46 | 18237.61 |
| 19 | `/proc/pool_release` | 0.829 | 0.000 | 0.913 | 20608 | 40.20 |
| 20 | `/proc/static_entries_build` | 0.806 | 0.026 | 5.229 | 1 | 805674.75 |
| 21 | `/proc/shared_cache_snapshot_matches` | 0.783 | 0.000 | 0.783 | 276433 | 2.83 |
| 22 | `/turf/proc/turf_instance_setup` | 0.758 | 0.000 | 4.459 | 196608 | 3.85 |
| 23 | `/turf/open/proc/open_air_start` | 0.744 | 0.000 | 0.915 | 196608 | 3.78 |
| 24 | `/datum/controller/configuration/proc/Get` | 0.696 | 0.000 | 0.696 | 185024 | 3.76 |
| 25 | `/datum/shared_cache/proc/verify` | 0.634 | 0.000 | 1.417 | 296337 | 2.14 |
| 26 | `/proc/boot_created_release` | 0.604 | 0.000 | 5.058 | 1 | 604012.80 |
| 27 | `/proc/build_own_table` | 0.580 | 0.000 | 4.226 | 4464 | 129.96 |
| 28 | `/proc/plan_reader_type_build` | 0.550 | 0.000 | 0.550 | 2275 | 241.73 |
| 29 | `/proc/compiled_entries` | 0.531 | 0.000 | 0.531 | 40907 | 12.97 |
| 30 | `/proc/change_needs_baseline` | 0.498 | 0.000 | 0.498 | 71368 | 6.98 |
| 31 | `/proc/link_entries_for` | 0.438 | 0.000 | 0.467 | 4464 | 98.17 |
| 32 | `/proc/stat_table_needs_init` | 0.426 | 0.000 | 0.475 | 1320 | 323.01 |
| 33 | `/proc/entry_value_signature` | 0.419 | 0.000 | 0.565 | 98617 | 4.25 |
| 34 | `/proc/slot_datum` | 0.380 | 0.043 | 0.423 | 183542 | 2.07 |
| 35 | `/proc/hooks_change_baseline` | 0.353 | 0.000 | 1.486 | 14155 | 24.97 |
| 36 | `/proc/own_validate_table` | 0.347 | 0.001 | 0.371 | 4464 | 77.64 |
| 37 | `/proc/list_state_of` | 0.346 | 0.000 | 0.347 | 50041 | 6.92 |
| 38 | `/proc/type_trait_table_build` | 0.339 | 0.000 | 0.453 | 25 | 13565.80 |
| 39 | `/proc/adjacency_recompute` | 0.336 | 0.000 | 1.435 | 13496 | 24.91 |
| 40 | `/proc/own_guard` | 0.333 | 0.000 | 0.333 | 32162 | 10.36 |
| 41 | `/proc/type_trait_of` | 0.329 | 0.000 | 0.480 | 65031 | 5.06 |
| 42 | `/proc/link_patch_table` | 0.310 | 0.000 | 0.310 | 72412 | 4.28 |
| 43 | `/datum/look/proc/apply_to` | 0.306 | 0.015 | 0.698 | 15695 | 19.51 |
| 44 | `/proc/datum_derive_flags` | 0.305 | 0.000 | 0.351 | 33073 | 9.24 |
| 45 | `/proc/own_field_changed` | 0.299 | 0.000 | 3.448 | 25964 | 11.52 |
| 46 | `/proc/table_hook_flags` | 0.299 | 0.000 | 0.902 | 1320 | 226.14 |
| 47 | `/proc/ctor_plan_of` | 0.296 | 0.000 | 3.645 | 203578 | 1.45 |
| 48 | `/proc/datum_signature` | 0.290 | 0.000 | 0.308 | 30574 | 9.50 |
| 49 | `/datum/shared_cache/proc/miss` | 0.287 | 0.000 | 7.718 | 31179 | 9.20 |
| 50 | `/proc/entry_flatten` | 0.281 | 0.000 | 0.281 | 58346 | 4.81 |
| 51 | `/proc/rx_readers` | 0.280 | 0.000 | 2.075 | 61081 | 4.58 |
| 52 | `/proc/params_preinit` | 0.273 | 0.000 | 0.762 | 13116 | 20.81 |
| 53 | `/proc/plan_reader_bits` | 0.266 | 0.000 | 2.004 | 90099 | 2.95 |
| 54 | `/proc/static_find` | 0.259 | 0.000 | 0.259 | 31043 | 8.35 |
| 55 | `/proc/table_of` | 0.251 | 0.000 | 4.893 | 148774 | 1.69 |
| 56 | `/proc/setup_run_hooks` | 0.251 | 0.000 | 6.013 | 15612 | 16.07 |
| 57 | `/proc/handle_turf_key` | 0.250 | 0.000 | 0.250 | 19241 | 13.00 |
| 58 | `/proc/link_store` | 0.249 | 0.000 | 0.260 | 446 | 558.50 |
| 59 | `/proc/xform_compile` | 0.245 | 0.008 | 0.836 | 5587 | 43.82 |
| 60 | `/datum/chem_process/condense/chem_variants` | 0.238 | 0.000 | 1.444 | 507 | 469.66 |

Top 60 by total time (every sample with the proc on the stack):

| # | Proc | total s | self s | calls | total us/call |
|---:|---|---:|---:|---:|---:|
| 1 | `/datum/controller/kernel/proc/boot_systems` | 80.101 | 0.001 | 1 | 80100528.1 |
| 2 | `/proc/kernel_boot_system` | 67.422 | 0.001 | 87 | 774969.9 |
| 3 | `/datum/system/atoms/initialize` | 53.205 | 0.000 | 1 | 53204638.5 |
| 4 | `/datum/system/atoms/proc/InitializeAtoms` | 52.469 | 0.000 | 1 | 52468984.3 |
| 5 | `/datum/system/atoms/proc/CreateAtoms` | 48.029 | 0.873 | 1 | 48029027.6 |
| 6 | `/datum/system/atoms/proc/InitAtom` | 47.337 | 6.227 | 203578 | 232.5 |
| 7 | `/atom/proc/Initialize` | 14.074 | 0.132 | 18491 | 761.1 |
| 8 | `/atom/movable/Initialize` | 11.681 | 0.022 | 6541 | 1785.8 |
| 9 | `/obj/Initialize` | 11.560 | 0.022 | 6234 | 1854.4 |
| 10 | `/proc/caps_init` | 9.097 | 1.131 | 203203 | 44.8 |
| 11 | `/proc/lifecycle_decls_init` | 8.221 | 0.043 | 14285 | 575.5 |
| 12 | `/datum/shared_cache/proc/miss` | 7.718 | 0.287 | 31179 | 247.5 |
| 13 | `/datum/shared_cache/proc/guarded` | 7.001 | 2.118 | 323051 | 21.7 |
| 14 | `/turf/Initialize` | 6.474 | 0.021 | 11925 | 542.9 |
| 15 | `/proc/refresh_one` | 6.421 | 0.053 | 15755 | 407.5 |
| 16 | `/proc/refresh_boot_drain` | 6.361 | 0.000 | 1 | 6360928.0 |
| 17 | `/proc/refresh_one_inner` | 6.336 | 0.210 | 15755 | 402.2 |
| 18 | `/proc/refresh_settle_created` | 6.236 | 0.042 | 1 | 6236113.4 |
| 19 | `/proc/state_changed` | 6.153 | 0.927 | 77008 | 79.9 |
| 20 | `/proc/setup_run` | 6.137 | 0.052 | 15612 | 393.1 |
| 21 | `/proc/refresh_run` | 6.061 | 0.179 | 15578 | 389.1 |
| 22 | `/proc/setup_run_hooks` | 6.013 | 0.251 | 15612 | 385.2 |
| 23 | `/proc/draw_drain` | 5.913 | 0.225 | 1 | 5912968.4 |
| 24 | `/proc/engine_holder_preinit` | 5.789 | 0.053 | 14123 | 409.9 |
| 25 | `/proc/engine_holder_init` | 5.633 | 0.033 | 15751 | 357.6 |
| 26 | `/proc/engine_holder_init_planned` | 5.535 | 0.136 | 15751 | 351.4 |
| 27 | `/datum/capability/proc/run_holder_hook` | 5.453 | 0.007 | 2015 | 2706.3 |
| 28 | `/proc/tracked_changed` | 5.294 | 0.048 | 56426 | 93.8 |
| 29 | `/proc/static_entries_build` | 5.229 | 0.806 | 1 | 5228523.3 |
| 30 | `/datum/system/static_entries/initialize` | 5.229 | 0.000 | 1 | 5228523.3 |
| 31 | `/proc/rel_set` | 5.139 | 0.214 | 22291 | 230.5 |
| 32 | `/proc/boot_created_release` | 5.058 | 0.604 | 1 | 5058204.2 |
| 33 | `/datum/system/proc/ready` | 5.001 | 0.087 | 195539 | 25.6 |
| 34 | `/proc/table_of` | 4.893 | 0.251 | 148774 | 32.9 |
| 35 | `/proc/table_build` | 4.643 | 0.027 | 5965 | 778.4 |
| 36 | `/proc/refresh_look` | 4.602 | 0.078 | 15723 | 292.7 |
| 37 | `/turf/table_initialize` | 4.558 | 0.204 | 184683 | 24.7 |
| 38 | `/datum/capability/lib/reagents/on_holder_preinit` | 4.469 | 0.003 | 188 | 23771.3 |
| 39 | `/turf/proc/turf_instance_setup` | 4.459 | 0.758 | 196608 | 22.7 |
| 40 | `/datum/reagents/proc/add_reagent` | 4.454 | 0.006 | 196 | 22724.2 |
| 41 | `/datum/system/atoms/proc/initialize_atoms_finish` | 4.440 | 0.000 | 1 | 4439888.1 |
| 42 | `/datum/system/research/initialize` | 4.357 | 0.000 | 1 | 4357126.9 |
| 43 | `/turf/space/proc/space_appearance` | 4.255 | 3.305 | 184361 | 23.1 |
| 44 | `/datum/system/chemistry/ready` | 4.251 | 0.012 | 11143 | 381.5 |
| 45 | `/datum/system/chemistry/initialize` | 4.250 | 0.000 | 1 | 4250002.9 |
| 46 | `/datum/system/chemistry/proc/initialize_chemical_reagents` | 4.250 | 0.003 | 1 | 4249588.7 |
| 47 | `/proc/build_own_table` | 4.226 | 0.580 | 4464 | 946.6 |
| 48 | `/proc/own_table_of` | 4.186 | 0.169 | 99444 | 42.1 |
| 49 | `/proc/chem_blocks_build` | 4.148 | 0.003 | 1 | 4148379.4 |
| 50 | `/atom/New` | 4.148 | 0.224 | 203579 | 20.4 |
| 51 | `/proc/look_cache_key` | 4.087 | 2.055 | 202245 | 20.2 |
| 52 | `/proc/type_look_stamped` | 4.053 | 1.042 | 401038 | 10.1 |
| 53 | `/datum/system/research/proc/initialize_all_techweb_designs` | 4.038 | 0.031 | 1 | 4038357.5 |
| 54 | `/world/New` | 3.863 | 0.001 | 1 | 3863129.6 |
| 55 | `/datum/design_techweb/proc/InitializeMaterials` | 3.788 | 0.034 | 1346 | 2814.5 |
| 56 | `/proc/ctor_plan_of` | 3.645 | 0.296 | 203578 | 17.9 |
| 57 | `/proc/table_build_chain` | 3.554 | 0.084 | 5965 | 595.7 |
| 58 | `/proc/own_field_changed` | 3.448 | 0.299 | 25964 | 132.8 |
| 59 | `/proc/refresh_look_draw` | 3.429 | 0.137 | 16727 | 205.0 |
| 60 | `/datum/New` | 3.360 | 1.195 | 234302 | 14.3 |

Spread: the top 10 procs hold 26.1 % of own time (self + built-ins), the top 60 56.2 %, the top 200 79.3 %; procs each under 0.1 % of the boot hold 22.7 % (7687 procs sampled).

DreamDaemon `world.Profile` at suite start (`boot_profile=1`, `-profile` from launch, normal priority; that run's Atoms took 41.65 s against the 26.10 s plain median, so its profiler costs about 1.6x):

| # | Proc | self s | total s | calls |
|---:|---|---:|---:|---:|
| 1 | `/datum/system/atoms/proc/InitAtom` | 3.802 | 40.527 | 203577 |
| 2 | `/proc/entry_signature` | 2.265 | 2.924 | 82479 |
| 3 | `/proc/look_cache_key` | 1.746 | 3.615 | 202241 |
| 4 | `/turf/space/proc/space_appearance` | 1.330 | 1.982 | 184361 |
| 5 | `/proc/vg_hook_register_world_turfs` | 1.199 | 1.202 | 1 |
| 6 | `/datum/shared_cache/proc/guarded` | 1.115 | 4.434 | 318236 |
| 7 | `/proc/REF` | 1.067 | 1.067 | 56716 |
| 8 | `/proc/caps_init` | 1.008 | 8.463 | 203202 |
| 9 | `/proc/entry_make` | 0.931 | 3.618 | 63363 |
| 10 | `/proc/boot_created_hold` | 0.852 | 1.035 | 201413 |
| 11 | `/proc/state_changed` | 0.829 | 4.146 | 71689 |
| 12 | `/proc/ctor_setup_rows` | 0.824 | 2.185 | 186750 |
| 13 | `/datum/system/atoms/proc/CreateAtoms` | 0.778 | 38.263 | 1 |
| 14 | `/datum/New` | 0.728 | 2.006 | 230006 |
| 15 | `/proc/rx_type_enrols` | 0.681 | 0.689 | 12691 |
| 16 | `/proc/change_needs_baseline` | 0.675 | 0.678 | 71375 |
| 17 | `/proc/type_look_stamped` | 0.639 | 3.210 | 401081 |
| 18 | `/proc/stat_type_build` | 0.637 | 1.548 | 2706 |
| 19 | `/turf/open/proc/open_air_start` | 0.602 | 0.761 | 196608 |
| 20 | `/datum/shared_cache/proc/verify` | 0.591 | 1.028 | 295628 |
| 21 | `/turf/proc/turf_instance_setup` | 0.576 | 1.056 | 196608 |
| 22 | `/proc/type_list_purity_check` | 0.498 | 0.512 | 24345 |
| 23 | `/proc/entry_value_signature` | 0.494 | 0.872 | 98598 |
| 24 | `/atom/proc/table_initialize` | 0.466 | 2.374 | 184712 |
| 25 | `/proc/build_own_table` | 0.456 | 3.073 | 3064 |
| 26 | `/proc/plan_reader_type_build` | 0.432 | 0.432 | 2064 |
| 27 | `/proc/boot_created_release` | 0.419 | 3.916 | 1 |
| 28 | `/proc/shared_cache_snapshot_matches` | 0.418 | 0.432 | 275706 |
| 29 | `/proc/static_entries_build` | 0.403 | 6.052 | 1 |
| 30 | `/proc/type_trait_table_build` | 0.360 | 0.488 | 25 |
| 31 | `/turf/table_initialize` | 0.353 | 3.427 | 184683 |
| 32 | `/proc/pool_release` | 0.333 | 0.375 | 27984 |
| 33 | `/datum/entry_engine/loot/static_built` | 0.328 | 0.485 | 1 |
| 34 | `/datum/entry/part/proc/describe` | 0.316 | 0.317 | 29063 |
| 35 | `/datum/controller/configuration/proc/Get` | 0.313 | 0.322 | 184898 |
| 36 | `/proc/hooks_change_baseline` | 0.303 | 1.466 | 13764 |
| 37 | `/proc/datum_signature` | 0.303 | 0.768 | 30558 |
| 38 | `/datum/look/proc/apply_to` | 0.295 | 0.819 | 15695 |
| 39 | `/proc/look_key_part` | 0.294 | 0.446 | 301708 |
| 40 | `/proc/op_plan_fold` | 0.292 | 0.860 | 8024 |
| 41 | `/atom/New` | 0.290 | 4.373 | 203579 |
| 42 | `/proc/link_patch_table` | 0.286 | 0.292 | 71552 |
| 43 | `/proc/setup_run_hooks` | 0.279 | 5.516 | 15612 |
| 44 | `/proc/adjacency_recompute` | 0.271 | 1.106 | 13496 |
| 45 | `/proc/asset_cache_build_key` | 0.271 | 0.272 | 1 |
| 46 | `/proc/own_validate_table` | 0.268 | 0.279 | 3064 |
| 47 | `/datum/shared_cache/proc/put` | 0.266 | 0.403 | 25290 |
| 48 | `/datum/entry_engine/map_resolver/static_built` | 0.265 | 0.316 | 1 |
| 49 | `/proc/adjacency_recompute_handles` | 0.264 | 0.593 | 13496 |
| 50 | `/proc/chem_structure_make` | 0.262 | 1.091 | 14156 |
| 51 | `/proc/xform_compile` | 0.261 | 0.813 | 5587 |
| 52 | `/proc/compiled_entries` | 0.256 | 0.256 | 39300 |
| 53 | `/proc/capability_data` | 0.246 | 0.389 | 234459 |
| 54 | `/proc/static_find` | 0.244 | 0.247 | 31043 |
| 55 | `/datum/chem_structure/proc/derive_tags` | 0.244 | 0.403 | 14156 |
| 56 | `/proc/_own_entry` | 0.243 | 0.250 | 10707 |
| 57 | `/proc/own_field_changed` | 0.240 | 2.756 | 24910 |
| 58 | `/proc/refresh_run` | 0.238 | 4.871 | 15582 |
| 59 | `/proc/params_preinit` | 0.237 | 0.705 | 13115 |
| 60 | `/proc/refresh_look_draw` | 0.225 | 2.838 | 16725 |

DreamDaemon top 60 by total:

| # | Proc | total s | self s | calls |
|---:|---|---:|---:|---:|
| 1 | `/proc/kernel_boot_system` | 54.689 | 0.002 | 78 |
| 2 | `/datum/system/atoms/initialize` | 41.635 | 0.000 | 1 |
| 3 | `/datum/system/atoms/proc/InitializeAtoms` | 41.195 | 0.000 | 1 |
| 4 | `/datum/system/atoms/proc/InitAtom` | 40.527 | 3.802 | 203577 |
| 5 | `/datum/system/atoms/proc/CreateAtoms` | 38.263 | 0.778 | 1 |
| 6 | `/atom/proc/Initialize` | 13.875 | 0.098 | 18490 |
| 7 | `/atom/movable/Initialize` | 11.621 | 0.026 | 6539 |
| 8 | `/obj/Initialize` | 11.461 | 0.020 | 6233 |
| 9 | `/proc/caps_init` | 8.463 | 1.008 | 203202 |
| 10 | `/proc/lifecycle_decls_init` | 7.685 | 0.033 | 13892 |
| 11 | `/datum/system/static_entries/initialize` | 6.063 | 0.011 | 1 |
| 12 | `/proc/static_entries_build` | 6.052 | 0.403 | 1 |
| 13 | `/proc/ctor_plan_of` | 5.896 | 0.209 | 203577 |
| 14 | `/proc/engine_holder_init` | 5.713 | 0.059 | 15751 |
| 15 | `/proc/setup_run` | 5.607 | 0.052 | 15612 |
| 16 | `/proc/engine_holder_init_planned` | 5.603 | 0.109 | 15751 |
| 17 | `/proc/engine_holder_preinit` | 5.531 | 0.076 | 13730 |
| 18 | `/proc/setup_run_hooks` | 5.516 | 0.279 | 15612 |
| 19 | `/datum/shared_cache/proc/miss` | 5.414 | 0.186 | 25673 |
| 20 | `/datum/capability/proc/run_holder_hook` | 5.125 | 0.016 | 2015 |
| 21 | `/proc/refresh_boot_drain` | 5.007 | 0.000 | 1 |
| 22 | `/proc/table_of` | 4.936 | 0.187 | 138615 |
| 23 | `/proc/refresh_run` | 4.871 | 0.238 | 15582 |
| 24 | `/proc/refresh_one` | 4.803 | 0.036 | 15756 |
| 25 | `/datum/system/proc/ready` | 4.769 | 0.091 | 195534 |
| 26 | `/proc/table_build` | 4.737 | 0.041 | 4564 |
| 27 | `/proc/refresh_one_inner` | 4.730 | 0.145 | 15756 |
| 28 | `/proc/draw_drain` | 4.603 | 0.102 | 1 |
| 29 | `/proc/refresh_settle_created` | 4.514 | 0.019 | 1 |
| 30 | `/datum/shared_cache/proc/guarded` | 4.434 | 1.115 | 318236 |
| 31 | `/atom/New` | 4.373 | 0.290 | 203579 |
| 32 | `/datum/capability/lib/reagents/on_holder_preinit` | 4.272 | 0.003 | 188 |
| 33 | `/datum/reagents/proc/add_reagent` | 4.249 | 0.006 | 195 |
| 34 | `/proc/state_changed` | 4.146 | 0.829 | 71689 |
| 35 | `/proc/rel_set` | 4.137 | 0.125 | 22166 |
| 36 | `/datum/system/chemistry/ready` | 4.078 | 0.013 | 11142 |
| 37 | `/datum/system/chemistry/proc/initialize_chemical_reagents` | 4.056 | 0.004 | 1 |
| 38 | `/datum/system/chemistry/initialize` | 4.056 | 0.000 | 1 |
| 39 | `/proc/chem_blocks_build` | 4.003 | 0.001 | 1 |
| 40 | `/proc/refresh_look` | 3.941 | 0.117 | 15721 |
| 41 | `/proc/boot_created_release` | 3.916 | 0.419 | 1 |
| 42 | `/proc/tracked_changed` | 3.758 | 0.096 | 55733 |
| 43 | `/proc/entry_make` | 3.618 | 0.931 | 63363 |
| 44 | `/proc/look_cache_key` | 3.615 | 1.746 | 202241 |
| 45 | `/proc/table_build_chain` | 3.483 | 0.076 | 4564 |
| 46 | `/turf/table_initialize` | 3.427 | 0.353 | 184683 |
| 47 | `/proc/table_compile` | 3.348 | 0.150 | 673 |
| 48 | `/turf/Initialize` | 3.320 | 0.038 | 11925 |
| 49 | `/proc/type_look_stamped` | 3.210 | 0.639 | 401081 |
| 50 | `/proc/own_table_of` | 3.088 | 0.087 | 88127 |
| 51 | `/proc/build_own_table` | 3.073 | 0.456 | 3064 |
| 52 | `/datum/system/atoms/proc/initialize_atoms_finish` | 2.932 | 0.000 | 1 |
| 53 | `/proc/entry_signature` | 2.924 | 2.265 | 82479 |
| 54 | `/proc/refresh_look_draw` | 2.838 | 0.225 | 16725 |
| 55 | `/proc/own_field_changed` | 2.756 | 0.240 | 24910 |
| 56 | `/proc/rel_view_set` | 2.481 | 0.190 | 16003 |
| 57 | `/atom/proc/table_initialize` | 2.374 | 0.466 | 184712 |
| 58 | `/datum/system/air/initialize` | 2.289 | 0.000 | 1 |
| 59 | `/proc/_rel_attach` | 2.249 | 0.139 | 17808 |
| 60 | `/proc/ctor_setup_rows` | 2.185 | 0.824 | 186750 |

### 3. Built-ins and host operations, whole boot to init complete

| # | Operation | own s | calls / runs | with nested DM s | how measured |
|---:|---|---:|---:|---:|---|
| 1 | `GetVar (decoded)` | 16.898 | 167730432 | 16.898 | decoded form, sampled; runs estimated |
| 2 | `SetVar (decoded)` | 6.609 | 50326272 | 6.609 | decoded form, sampled; runs estimated |
| 3 | `ListGet (decoded)` | 5.268 | 20371776 | 5.268 | decoded form, sampled; runs estimated |
| 4 | `CallGlob (decoded)` | 4.096 | 10385728 | 4.096 | decoded form, sampled; runs estimated |
| 5 | `Ret (decoded)` | 3.512 | 11718720 | 3.512 | decoded form, sampled; runs estimated |
| 6 | `ListSet (decoded)` | 3.374 | 1535552 | 3.374 | decoded form, sampled; runs estimated |
| 7 | `Test (decoded)` | 3.012 | 63701312 | 3.012 | decoded form, sampled; runs estimated |
| 8 | `DbgLine (decoded)` | 2.712 | 192621504 | 2.712 | decoded form, sampled; runs estimated |
| 9 | `Inc` | 2.114 | 1745755 | 2.114 | core, generic path, sampled |
| 10 | `CallExt` | 2.008 | 33688 | 2.012 | host, timed every run |
| 11 | `AugBor` | 1.969 | 1392998 | 1.969 | core, generic path, sampled |
| 12 | `GetVar` | 1.617 | 8716537 | 1.617 | core, generic path, sampled |
| 13 | `Jz (decoded)` | 1.540 | 78348224 | 1.540 | decoded form, sampled; runs estimated |
| 14 | `Not (decoded)` | 1.487 | 23305920 | 1.487 | decoded form, sampled; runs estimated |
| 15 | `End (decoded)` | 1.452 | 5065728 | 1.452 | decoded form, sampled; runs estimated |
| 16 | `CallStatement (decoded)` | 1.392 | 2057088 | 1.392 | decoded form, sampled; runs estimated |
| 17 | `Format` | 1.375 | 2698384 | 1.375 | core, generic path, sampled |
| 18 | `IterLoad` | 1.328 | 2696343 | 1.328 | core, generic path, sampled |
| 19 | `IterNext` | 1.210 | 13610073 | 1.210 | core, generic path, sampled |
| 20 | `CallParent` | 1.171 | 749013 | 1.171 | core, generic path, sampled |
| 21 | `Call` | 1.053 | 1528736 | 1.053 | core, generic path, sampled |
| 22 | `FindText` | 1.016 | 285051 | 1.016 | core, generic path, sampled |
| 23 | `Call (decoded)` | 0.931 | 1349760 | 0.931 | decoded form, sampled; runs estimated |
| 24 | `Band (decoded)` | 0.919 | 7774976 | 0.919 | decoded form, sampled; runs estimated |
| 25 | `IsType (decoded)` | 0.879 | 7983936 | 0.879 | decoded form, sampled; runs estimated |
| 26 | `AugAdd (decoded)` | 0.846 | 2250368 | 0.846 | decoded form, sampled; runs estimated |
| 27 | `Length` | 0.840 | 4035081 | 0.840 | core, generic path, sampled |
| 28 | `CallName` | 0.819 | 542686 | 0.819 | core, generic path, sampled |
| 29 | `PushInt (decoded)` | 0.804 | 25210432 | 0.804 | decoded form, sampled; runs estimated |
| 30 | `JmpAnd (decoded)` | 0.723 | 16037504 | 0.723 | decoded form, sampled; runs estimated |
| 31 | `IsNull (decoded)` | 0.683 | 11254848 | 0.683 | decoded form, sampled; runs estimated |
| 32 | `Pop (decoded)` | 0.671 | 11812480 | 0.671 | decoded form, sampled; runs estimated |
| 33 | `JoinText` | 0.625 | 429753 | 0.625 | core, generic path, sampled |
| 34 | `PushVal (decoded)` | 0.621 | 14910656 | 0.621 | decoded form, sampled; runs estimated |
| 35 | `JmpOr (decoded)` | 0.564 | 9985344 | 0.564 | decoded form, sampled; runs estimated |
| 36 | `Teq (decoded)` | 0.535 | 6845568 | 0.535 | decoded form, sampled; runs estimated |
| 37 | `New` | 0.512 | 256130 | 0.542 | host, timed every run |
| 38 | `AugAdd` | 0.490 | 871065 | 0.490 | core, generic path, sampled |
| 39 | `PushVal` | 0.489 | 8842047 | 0.489 | core, generic path, sampled |
| 40 | `NewList` | 0.434 | 1660394 | 0.434 | core, generic path, sampled |

Native library calls (FFI crossing = argument and result conversion; work = inside the bind):

| # | Function | calls | crossing s | work s | crossing us/call |
|---:|---|---:|---:|---:|---:|
| 1 | `verdigris:hook_register_world_turfs_ffi` | 1 | 0.0000 | 1.5486 | 0.60 |
| 2 | `rust_g:hash_file` | 6 | 0.0000 | 0.1240 | 0.00 |
| 3 | `verdigris:adjacency_place_ffi` | 13496 | 0.0055 | 0.0883 | 0.41 |
| 4 | `verdigris:adjacency_seen_ffi` | 13496 | 0.0037 | 0.0678 | 0.28 |
| 5 | `rust_g:rg_git_revparse` | 2 | 0.0000 | 0.0618 | 0.00 |
| 6 | `rust_g:file_write` | 15 | 0.0000 | 0.0383 | 0.00 |
| 7 | `verdigris:file_size_ffi` | 188 | 0.0003 | 0.0293 | 1.39 |
| 8 | `verdigris:verdigris_log_append_ffi` | 826 | 0.0020 | 0.0151 | 2.38 |
| 9 | `rust_g:rg_git_commit_date` | 1 | 0.0000 | 0.0133 | 0.00 |
| 10 | `rust_g:formatted_timestamp` | 832 | 0.0000 | 0.0100 | 0.00 |
| 11 | `verdigris:glow_corner_view_ffi` | 128 | 0.0001 | 0.0096 | 0.59 |
| 12 | `verdigris:configure_world_ffi` | 2 | 0.0000 | 0.0066 | 0.80 |
| 13 | `verdigris:glow_corner_draw_ffi` | 7 | 0.0000 | 0.0061 | 0.70 |
| 14 | `rust_g:dmi_read_metadata` | 7 | 0.0000 | 0.0042 | 0.00 |
| 15 | `verdigris:hook_register_turfs_bulk_ffi` | 1 | 0.0000 | 0.0040 | 1.00 |
| 16 | `verdigris:verdigris_cleanup_ffi` | 1 | 0.0000 | 0.0036 | 1.30 |
| 17 | `verdigris:glow_corner_sample_ffi` | 72 | 0.0000 | 0.0033 | 0.44 |
| 18 | `verdigris:verdigris_init_ffi` | 1 | 0.0000 | 0.0030 | 0.80 |
| 19 | `verdigris:read_mixtures_ffi` | 200 | 0.0000 | 0.0029 | 0.22 |
| 20 | `verdigris:register_gasmixture_hook_ffi` | 363 | 0.0002 | 0.0025 | 0.61 |
| 21 | `rust_g:file_exists` | 14 | 0.0000 | 0.0027 | 0.00 |
| 22 | `verdigris:return_temperature_hook_ffi` | 293 | 0.0002 | 0.0025 | 0.60 |
| 23 | `verdigris:component_bind_ffi` | 141 | 0.0001 | 0.0024 | 0.80 |
| 24 | `verdigris:heat_body_temperature_ffi` | 882 | 0.0004 | 0.0021 | 0.42 |
| 25 | `verdigris:heat_body_couple_ffi` | 218 | 0.0001 | 0.0019 | 0.32 |
| 26 | `verdigris:heat_body_create_ffi` | 219 | 0.0001 | 0.0017 | 0.37 |
| 27 | `rust_g:unix_timestamp` | 823 | 0.0000 | 0.0017 | 0.00 |
| 28 | `verdigris:pipe_upsert_list_ffi` | 1 | 0.0000 | 0.0016 | 26.00 |
| 29 | `verdigris:checked_arena_id_ffi` | 440 | 0.0002 | 0.0010 | 0.38 |
| 30 | `rust_g:time_milliseconds` | 95 | 0.0000 | 0.0010 | 0.00 |

### 4. Atoms phase split (50.17 s sampled in the VM)

| Part | s | % | top procs (self) |
|---|---:|---:|---|
| declare layer: per-instance entry setup and change tracking | 24.58 | 49.0 | `/proc/caps_init` 1.12, `/proc/pool_release` 0.74, `/datum/New` 0.61, `/proc/change_needs_baseline` 0.50 |
| atoms loop itself (InitAtom, CreateAtoms, ctor rows) | 11.64 | 23.2 | `/datum/system/atoms/proc/InitAtom` 6.30, `/proc/ctor_setup_rows` 1.29, `/atom/proc/table_initialize` 0.86, `/turf/proc/turf_instance_setup` 0.75 |
| appearance and look | 6.99 | 13.9 | `/turf/space/proc/space_appearance` 3.27, `/proc/boot_created_hold` 1.20, `/datum/controller/configuration/proc/Get` 0.68, `/datum/materialization_host/frame_running` 0.20 |
| declare layer: per-type tables (built on first use) | 4.75 | 9.5 | `/proc/entry_signature` 0.82, `/proc/compiled_entries` 0.41, `/proc/build_own_table` 0.31, `/proc/type_trait_of` 0.30 |
| test-build checks (UNIT_TESTS code, absent in production) | 1.04 | 2.1 | `/datum/shared_cache/proc/guarded` 0.36, `/proc/shared_cache_snapshot_matches` 0.29, `/datum/shared_cache/proc/verify` 0.20, `/proc/shared_cache_snapshot` 0.10 |
| other | 0.97 | 1.9 | `/datum/system/atoms/proc/CreateAtoms` 0.92, `/datum/system/atoms/proc/after_init_flush` 0.02, `/proc/power_bind_cables` 0.00, `/obj/structure/cable/proc/power_shape` 0.00 |
| object creation (`new` itself) | 0.21 | 0.4 | `/datum/New` 0.17, `/atom/New` 0.00, `/datum/roller/New` 0.00, `/datum/reagent/New` 0.00 |
| game Initialize/New chains, root /datum | 0.00 | 0.0 | `/datum/log_entry/New` 0.00, `/proc/sense_heat` 0.00, `/datum/rule_type_table/New` 0.00, `/proc/sense_band` 0.00 |
| game Initialize/New chains, root /atom | 0.00 | 0.0 | `/atom/New` 0.00 |

By the atom being set up (outermost frame whose `src` is an atom), grouped by root type:

| Root | s | % |
|---|---:|---:|
| `(no atom on the stack)` | 14.57 | 29.0 |
| `/turf/simulated` | 9.67 | 19.3 |
| `/turf/space` | 9.58 | 19.1 |
| `/obj/structure` | 6.94 | 13.8 |
| `/obj/machinery` | 6.91 | 13.8 |
| `/obj/item` | 1.75 | 3.5 |
| `/mob` | 0.27 | 0.5 |
| `/obj/effect` | 0.24 | 0.5 |
| `/area` | 0.12 | 0.2 |
| `/obj/mecha` | 0.09 | 0.2 |
| `/turf/open` | 0.02 | 0.0 |
| `/obj/vehicle` | 0.01 | 0.0 |
| `/atom` | 0.00 | 0.0 |
| `/obj/fiftyspawner` | 0.00 | 0.0 |

Per atom type (samples under a frame whose `src` is an atom, outermost such frame; instances = live objects of the exact type at the window end):

| # | Type | total s | instances | mean us |
|---:|---|---:|---:|---:|
| 1 | `-` | 14.566 | 0 | 0.0 |
| 2 | `/turf/space` | 9.577 | 184361 | 51.9 |
| 3 | `/obj/structure/reagent_dispensers/fueltank` | 4.266 | 1 | 4266034.2 |
| 4 | `/turf/simulated/floor/beach/sand` | 2.419 | 4556 | 530.9 |
| 5 | `/turf/simulated/floor/tiled` | 1.809 | 1330 | 1360.1 |
| 6 | `/turf/simulated/mineral` | 0.894 | 2656 | 336.4 |
| 7 | `/obj/structure/window/reinforced` | 0.726 | 845 | 859.6 |
| 8 | `/obj/machinery/light` | 0.543 | 108 | 5028.3 |
| 9 | `/turf/simulated/floor/tiled/dark` | 0.521 | 147 | 3546.4 |
| 10 | `/turf/simulated/floor/tiled/techmaint` | 0.477 | 113 | 4222.4 |
| 11 | `/turf/simulated/floor` | 0.433 | 244 | 1775.6 |
| 12 | `/turf/simulated/floor/tiled/techfloor` | 0.389 | 63 | 6180.3 |
| 13 | `/obj/structure/closet/crate/engineering` | 0.338 | 2 | 168973.2 |
| 14 | `/turf/simulated/wall/r_wall` | 0.334 | 257 | 1298.1 |
| 15 | `/obj/machinery/atmospherics/pipe/simple/heat_exchanging` | 0.326 | 208 | 1568.1 |
| 16 | `/turf/simulated/floor/tiled/eris/cafe` | 0.296 | 70 | 4232.1 |
| 17 | `/mob/living/simple_mob/animal/space/carp` | 0.274 | 11 | 24952.3 |
| 18 | `/turf/simulated/floor/water` | 0.270 | 762 | 354.4 |
| 19 | `/obj/machinery/power/apc` | 0.232 | 20 | 11587.5 |
| 20 | `/obj/item/storage/pill_bottle/dexalin_plus` | 0.205 | 3 | 68176.2 |
| 21 | `/obj/structure/cable` | 0.201 | 231 | 871.1 |
| 22 | `/obj/machinery/alarm` | 0.197 | 19 | 10354.8 |
| 23 | `/obj/machinery/atmospherics/pipe/simple/hidden/scrubbers` | 0.193 | 165 | 1171.8 |
| 24 | `/obj/machinery/door/firedoor/glass` | 0.190 | 51 | 3728.5 |
| 25 | `/turf/simulated/floor/wood` | 0.186 | 125 | 1490.9 |
| 26 | `/turf/simulated/floor/airless` | 0.178 | 218 | 816.0 |
| 27 | `/obj/machinery/atmospherics/pipe/simple/hidden/supply` | 0.175 | 163 | 1071.3 |
| 28 | `/obj/machinery/power/smes/buildable/engine_default` | 0.173 | 2 | 86564.2 |
| 29 | `/obj/machinery/pda_multicaster/prebuilt` | 0.160 | 1 | 159941.1 |
| 30 | `/turf/simulated/floor/plating` | 0.160 | 78 | 2050.3 |
| 31 | `/obj/machinery/chemical_dispenser/full` | 0.159 | 1 | 159027.7 |
| 32 | `/turf/simulated/floor/water/deep` | 0.151 | 444 | 339.7 |
| 33 | `/turf/simulated/wall/iron` | 0.149 | 134 | 1111.0 |
| 34 | `/turf/simulated/shuttle/floor/voidcraft/light` | 0.146 | 7 | 20829.7 |
| 35 | `/obj/item/storage/firstaid/regular` | 0.145 | 1 | 144830.0 |
| 36 | `/obj/item/geiger/wall/west` | 0.144 | 8 | 18022.9 |
| 37 | `/obj/machinery/door/airlock/external` | 0.140 | 12 | 11639.3 |
| 38 | `/obj/machinery/atmospherics/binary/pump/high_power` | 0.131 | 2 | 65521.8 |
| 39 | `/obj/item/storage/toolbox/electrical` | 0.129 | 2 | 64523.9 |
| 40 | `/turf/simulated/wall/wood` | 0.124 | 100 | 1236.4 |
| 41 | `/turf/simulated/floor/outdoors/rocks` | 0.123 | 208 | 592.1 |
