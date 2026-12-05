# /tg/ atmospherics vendor

Vendored from [tgstation/tgstation](https://github.com/tgstation/tgstation) and
adapted to FluffStation. This is now the **live and only** atmos engine (LINDA);
the migration is complete and the old FLUFF/ZAS/XGM engine has been deleted.

> **Status note:** the historical framing below ("gated behind `USE_LINDA_ATMOS`",
> "default builds unaffected", "does not yet build", auxmos handling ~1/3 of the
> gas procs at boot) is **obsolete**. There is no `USE_LINDA_ATMOS` gate, the code
> compiles and runs unconditionally from `fluffstation.dme`, and gas math runs in
> **pure DM** — the Rust auxmos backend is vendored but not wired (see `README.md`).
> The provenance/vendoring tables below remain accurate and are kept for
> upstream-tracking.

## Pinned commit

- **Repo**: https://github.com/tgstation/tgstation
- **Commit**: `5121e01bec7bdc1d9309cfb88e97e3397999b8bb` (master HEAD at vendor time)
- **Vendored**: 2026-05-23

## What was vendored

| Source path in /tg/ | Destination in FluffStation |
|---|---|
| `code/__DEFINES/atmospherics/*` (7 files, 805 LOC) | `code/__defines/atmospherics_linda/` |
| `code/modules/atmospherics/gasmixtures/*` (5 files, ~3,000 LOC) | `code/ATMOSPHERICS/gasmixtures/` |
| `code/modules/atmospherics/environmental/*` (3 files, 1,393 LOC) | `code/ATMOSPHERICS/environmental/` |
| `code/modules/atmospherics/machinery/**/*` (65 files, ~16,000 LOC) | `code/ATMOSPHERICS/machinery/` |
| `code/controllers/subsystem/air.dm` (935 LOC) | `code/ATMOSPHERICS/SSair.dm` |

**Total**: ~81 files, ~22,000 lines at vendor time. Now compiled unconditionally
from `fluffstation.dme` (no `USE_LINDA_ATMOS` gate) and substantially adapted since
— this is the live engine, not an untouched vendor snapshot.

## What was NOT vendored

- TGUI interfaces (`tgui/packages/tgui/interfaces/{AirAlarm,AtmosControlConsole,Canister,GasAnalyzer,common/AtmosHandbook}*.tsx`).
  Deferred — needs the project's TGUI workspace configured to scan modular folders.
- /tg/'s `code/__HELPERS/`, `code/datums/`, signal/component infrastructure that
  the vendored atmos files reference. Per-call-site adaptation against FLUFF
  equivalents is required.
- /tg/'s `code/_globalvars/`, `code/modules/asset_cache/` etc. that the TGUI
  files would need.

## FluffStation-specific additions

- `auxmos_init_bridge.dm` — hand-written auxmos FFI routes into the combined
  Verdigris library.
- `xgm_compat.dm` — forwarding-proc shim providing XGM-style
  signatures on top of LINDA's `/datum/gas_mixture` for FLUFF consumers that
  haven't been migrated yet. See file header for scope and limits.

## Updating the vendor

1. Note the old commit hash in this file.
2. Clone /tg/ at the new commit (sparse): `git clone --depth 1 --filter=blob:none --sparse https://github.com/tgstation/tgstation.git`, then `git sparse-checkout set code/modules/atmospherics code/__DEFINES/atmospherics code/controllers/subsystem/air.dm`.
3. `rsync -a --delete` the vendored folders, preserving our FluffStation-specific files.
4. Update the commit hash above.
5. Rebuild and run the unit-test boot (`bin/test.cmd`); reconcile any drift against
   the live, adapted files (this is no longer a clean vendor — expect conflicts to
   resolve by hand).

## Why this provenance is kept

The original vendor was a snapshot of /tg/'s LINDA atmos at the pinned commit; the
files have since been adapted against FLUFF's infrastructure and are now the live
engine. This document is retained so a future vendor bump can diff against the
known upstream baseline rather than guessing what diverged.
