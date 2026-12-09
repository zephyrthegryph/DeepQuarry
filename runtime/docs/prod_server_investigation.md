# Why RustyDream is slow on the production world (2026-12-08)

This doc covers the production `fluffstation.dmb` (Southern Cross, 256x256x6, native compiler) as served by DreamDaemon 516
(DD) and by the release `explore.exe` (RD; `aot` off, replacements 0 installed / stale). Runs use `runtime/tools/server_pair.py one`
with the outputs in `data/server-pair/inv/`.

The machine was shared with other lanes throughout, so this doc reads CPU seconds and in-process accounting rather than wall time.
**Guess** marks anything not measured. The earlier pair table is in `STATUS.md` ("DreamDaemon against RustyDream as a server").

## The runs

| run | config | what it measured |
|---|---|---|
| `DDsys` / `RDsys` | `RESUME_AFTER_INITIALIZATIONS` | an unprofiled boot, then 120 s awake with no client, with `kmsystems` reset at the start and read at the end |
| `DDidle` / `RDidle` | same, `--profile-idle` | the same idle window under each server's profiler (`world.Profile` through the game's `mcprof_*` probes; RD writes stack windows) |
| `DDinit` / `RDinit` | `AUTO_PROFILE` | a profiled boot (DD `-profile`; RD `BVM_PROFILE=1`). RD's Atoms phase passed the cap, so the windows 007-010 (25-568 s) are the Atoms phase up to `initialize_atoms_finish` |

To keep DD awake without a GUI client, the runs set the game's own config flag `RESUME_AFTER_INITIALIZATIONS` (world param
`config-directory=<dir>` with a `config.txt`). With that flag the kernel leaves `world.sleep_offline` off after init
(`code/world/kernel/host.dm` `post_init_sleep_offline`), as a production config does.

The tables come from `server_pair.py profile <stacks> --windows ... --dd <mcprof json> --covered <replacements.lock>`. Host
built-ins are timed on every run. Other instructions are sampled one in 64 and scaled up, so the tool rescales each host op's
sampled time to its exact time. Without that, a rare long Verdigris call caught by a sample was charged 64x: `CallExt` showed
48.8 s sampled against 9.5 s exact.

## 1. Idle: not a RustyDream cost. Both servers do the same post-init work, and DD only looks idle because it sleeps

Both servers awake, unprofiled, over the same 120 s window after init:

| | DD | RD |
|---|---:|---:|
| process CPU, % of a core | 98.7 | 111.8 |
| ticks / world time advanced | 3 229 / 80.9 s | 5 102 / 147.2 s |
| mean tick / overruns | 28.5 ms / 499 (15 %) | 23.4 ms / 443 (9 %) |
| closet fill: closets, items, game-measured ms | 440, 5 421, 33 650 | 440, 5 426, 30 426 |
| kmsystems ms per s: native_step / sched_core / appearance_drain | 45.7 / 76.6 / 219.7 | 67.9 / 137.2 / 298.8 |
| working set start to end, MB | 1 570 to 1 714 (+143) | 3 236 to 3 665 (+429) |
| private start to end, MB | 1 576 to 1 740 (+164) | 3 560 to 4 103 (+543) |

The idle window is busy on both servers. The causes are ranked by profiled seconds out of 77 s sampled on RD (`RDidle` window 002):

1. **Closet fill, 35.1 s total.** `/datum/closet_fill/proc/fill_step` (`code/content/structures/crates_lockers/closet_fill.dm`)
   makes the 5.4 k starting items of the 440 map closets one per job step after init. Its slowest steps are
   `firstaid/o2` at about 200 ms each and `closet_collect_loose` at about 64 ms per closet. Under the inventory grid,
   `cell_grid/settle` takes 15.2 s total and `fits_at` 8.9 s.
2. **Look and draw drains and the hook change drain: `hooks_drain_changes` 10.6 s, `draw_drain` 5.1 s, `refresh_drain` 4.1 s
   total.** These are the drains of the backlog that init and the closet fill leave behind.
3. The kernel's own bookkeeping (`km_ledger`) takes about 5 s.

The same procs appear in DD's `world.Profile` over its idle window with near-equal self times: `hooks_carry_rest` 6.0 (DD) /
2.8 (RD), `fits_at` total 9.4 / 8.9, `settle` total 18.2 / 15.2, `state_changed` total 4.6 / 5.4. DD's earlier "6 % of a core"
idle figure came from `sleep_offline`. With no client connected DD does not tick at all, so this work waits until the first
player connects.

Two differences are real:

- **World time.** RD's serve loop sets world time from the wall clock (`run.rs` `serve`: `due = time0 + lag * floor(elapsed/lag)`).
  When ticks overrun, world time jumps forward. It also caught up 27 s of time lost during init, so RD ran 147 s of world time in
  120 s of wall time. DD advances one `tick_lag` per tick it runs, so it fell behind to 81 s. RD therefore ran 58 % more ticks,
  and the per-tick fixed costs (`native_step`, `sched_core`, `appearance_drain` per second) are higher for that reason. Timers
  also fire in bursts after a slow tick. This is a scheduler conformance difference, not interpreter speed.
- **Memory growth.** RD grows 3.3x DD's growth for the same objects. RD's `[live]` counters over `RDidle` show 1.018 M to
  1.122 M objects and 2.64 M to 2.82 M lists, with 3.6 M lists freed and 6.6 M reclaim passes in the window. **Guess:** the
  per-object and per-list footprint (section 3) times the closet items and their lists, plus the allocator's high-water mark
  under that churn. Whether any of it outlives the closet fill was not measured: the windows end at 120 s, about when the fill
  drains. That needs a longer awake run with `BWORLD_LIVE_EVERY` set.

### What DD does with no client (`sleep_offline`) and what RD needs

Proven on DD in task 1:

- With `world.sleep_offline = 1` and no client connected, DD runs no ticks and `world.time` stands still.
- Each incoming `Topic` wakes the world for about one tick: a poller every 10 s gave 12 ticks and 0.3 s of world time in 120 s.
- Fibers that are due stay pending.

The game sets the flag after init unless `RESUME_AFTER_INITIALIZATIONS` is on.

RD stores the variable once it is written. It reads it as 0 when unset (`host.rs`, the constant-default arm). The serve loop
never consults it.

To implement it in `Runner::serve`:

1. While `world.sleep_offline` is true and the net layer has no connected client, do not advance `now` or call `begin_tick`.
   Block on the network instead of on the next tick.
2. When a connection or a Topic arrives, run one tick.
3. Re-anchor `(wall0, time0)` on wake, so world time does not jump by the time spent asleep. That jump is the same issue as the
   world-time difference above. Moving to DD's one-`tick_lag`-per-tick rule fixes both.

The DD behaviour (ticks per Topic, world time frozen while asleep) needs a host conformance probe. It is a runner change, not
an interpreter change. **Guess:** about one day including the probe.

## 2. Init: the Atoms phase

CPU to "Initializations complete" on the same dmb (CPU seconds; wall time varies with machine load):

| run | DD | RD | RD/DD |
|---|---:|---:|---:|
| task 1, 3 runs each, median (before this lane's fixes) | 266.7 | 279.3 | 1.05 |
| `*sys` (unprofiled, today) | 190.2 | 223.8 | 1.18 |
| `*idle` (unprofiled boot, today) | 239.4 | 215.7 | 0.90 |

The run-to-run spread on one server (190 to 267 s on DD) is larger than the gap between the servers. RD is between 0.9x and
1.2x of DD on init CPU. Atoms game-wall was 139 to 258 s on DD and 176 to 319 s on RD across the runs.

This lane's fixes put the world scan back in DD's order (section 4), so the open turfs of decks 2 and 3 no longer fail their
`HasBelow` check. RD's init CPU fell from 279 s to 216-224 s. **Guess:** part of that drop is the avoided error paths and part is
machine load.

### Profiled Atoms: where RD spends more than DD

RD covers the Atoms windows 007-010 (25-568 s, 402 s in the VM). DD's `-profile` covers the whole boot, with `InitAtom` at
270.6 s total. Both profiles are inflated by their profilers (RD about 2.5x, DD about 1.6x), so compare shares, or ratios
against the same parent:

| cause (rank by RD extra seconds) | RD | DD | what |
|---|---:|---:|---|
| `alist` lookups after an insert are O(n): `draw_file` | 9.96 self (ListSet 5.2 + ListGet 4.0) | 0.38 | `GLOB.draw_filed` is an `alist` keyed by atom slot (`code/engine/change/draw_queue.dm:27`). bvm's key index (`list.rs` `position`) is valid only while the length is unchanged, and every `draw_file` adds a key, so each lookup scans or rebuilds the index over hundreds of thousands of keys. **Measured, RD-only.** The same pattern hits every growing `alist` that is read between inserts. |
| `json_encode` | `/datum/asset/json/register` 9.58 self (`op:JsonEncode` 9.68) | 0.77 self | RD's JSON encoder is about 10x DD's on the asset manifests |
| covered by the stale replacements | 45.7 self in 46 bodies | 24.6 | `entry_signature` 9.1 / 2.7, `space_appearance` 7.3 / 1.7, `InitAtomInert` 6.1 / 3.1, `look_cache_key` 4.3 / 2.2, `caps_init` 4.0 / 2.6, `boot_created_hold` 3.2 / 2.1, ... |
| `after_init_flush` / `after_init_arm` | 25.6 total | 9.2 | the after-init timer arming at the end of Atoms; not broken down further |
| `pool_release` | 7.6 self | 3.3 | |
| `vg_frame` | 8.8 self (rescaled) | 0.29 | **Profiler artifact, mostly.** The exact `frame_ffi` time over the windows is 0.75 s in 140 calls; the sampled remainder is wall time attributed to the leaf. |
| everything else: the interpreter itself | | | `GetVar` 90 s, `ListGet` 39, `SetVar` 26, `CallGlob` 25, `Ret` 18 sampled. By cause: variable access 32 %, other ops 23 %, calls and returns 18 %, list ops 17 %, host built-ins 6 % (24.5 s exact), strings 4 %. The same procs cost about 1.2-2x DD per call. |

The replacements would cover at most the covered bodies' self time: 45.7 s of 402 s profiled, or **11 %** of RD's Atoms. That
is an upper bound, since the Rust still runs.

**What remains after the replacements:**

- The general interpreter cost per op, which the leaf table shows is variable access and calls.
- The `alist` index: about 2.5 % of profiled Atoms on `draw_file` alone, plus more in the idle drains.
- `json_encode`: about 2.4 %.
- The after-init arming: about 4 % extra.

Full tables are in `data/inv/init.profile.md` (not committed). Regenerate them with the command above.

### Production against the test world

| | test world (`boot_profile.md`) | production (task 1) |
|---|---:|---:|
| Atoms DD / RD, s | 26.1 / 34.0 | 257.6 / 319.3 (median of 3) |
| RD/DD | 1.30 | 1.24 |
| turfs | 196 608 | 393 216 |

Production costs about 10x the test world on both servers, and the RD/DD ratio is the same. The extra cost is content, not an
RD effect that scales worse:

- twice the turfs, plus the non-space atoms of a full station;
- DD's profile counts 188 804 `InitAtom` and 324 413 `InitAtomInert` calls;
- 1.15 M objects at boot end on RD;
- the closets, storage and the inventory grid (`storage_start` 27.5 s RD / 43.3 s DD total).

The one RD component that does scale worse is the O(n) `alist` above. It grows with the number of atoms filed while drawing.
**Guess:** it is small on the test world because there are fewer filed atoms.

## 3. Memory: RD about 2x DD

At init end: RD 3.24 GB working set / 3.56 GB private, against DD 1.57 / 1.58 GB.

| category | RD | basis |
|---|---:|---|
| objects | 648 MB (1.15 M objects x 566 B: record 168 B, own vectors 108 MB, overrides + extras + contents 347 MB) | **measured**, `storage_report` at boot end (`data/inv/rd-base.out`) |
| one value slot | 24 B (`Value`, `bvm/src/value.rs`) | measured; DD stores 8 B per value (type plus data). **Guess** from BYOND's documented internals: every var override, list item and association costs RD 3x |
| lists | 2.64 M lists at init end; header about 120 B each (`DmList`: items `Vec`, assoc `Option<Vec>`, `vars_of`, the lazy key index, the scan counter) plus 24 B per item | count measured (`[live]`), bytes **estimated**: about 320 MB of headers plus items |
| strings, appearances, the decoded image, reclaim tables, the allocator | the rest, about 2 GB | **not measured**. RD has no byte census by category. A `[live]` bytes line (list headers and items, string arena, appearance table) is the tool needed before any of this can be ranked |

What is known: objects plus list headers explain about 1 GB. The 24-byte value against DD's 8 is the main structural factor.
The rest is unattributed.

## 4. The 18 production runtimes (Part B, fixed)

The production boot logged 18 runtimes on RD and 0 on DD:

- 16x `code/content/multiz/turf.dm:66: Assertion failed: HasBelow(z)`.
- `Shuttle "Space Bus" couldn't locate area /area/shuttle/spacebus`.
- `A shuttle with the name 'Stargazer' is already defined`.

Two server behaviours differed. Both are proven on DD by host corpus snippets:

- **`for(var/atom/A in world)` order** (`world_iter_kind_order`). DD walks mobs, then objs and other movables, then areas, then
  turfs, each kind in creation order. RD walked in creation order. SSatoms' world scan (`code/world/systems/atoms.dm`
  `CreateAtoms`) therefore initialised the open turfs of decks 2 and 3 before the `map_data` landmark on deck 3 had linked the
  z-levels (`code/content/multiz/basic.dm`). Fixed in `host.rs` `world_atoms`.
- **`locate(/area/x)` with no such area** (`locate_area_type_makes_one`). DD creates one: `New()` runs, it has no location and
  no turfs, and a second `locate` finds the same one. RD returned null, so `/datum/shuttle/New` CRASHed for the Space Bus, whose
  area no map places. That CRASH aborted `initialize_shuttles`, `shuttles_to_initialize` was left full, and Flight Operations
  re-created Stargazer. Fixed in the `LocateRef` arm of `host.rs` `builtin_vm`.

After the fix the production boot logs 0 runtimes on both servers (`RDsys`, `DDsys`).
