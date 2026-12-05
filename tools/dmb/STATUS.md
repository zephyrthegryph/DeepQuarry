# Native compiler status

Updated 2026-11-30. History through 2026-10-12: `archive/STATUS_through_20261012.md`; the October lanes,
cohort numbers and plan live there and in `bench/receipts/`, `phase0/*.json`. This file is a current-state
summary and stays short.

## What exists

- `dmbc` is the compiler of every local build and of CI (`AGENTS.md` §4). One binary holds the compiler,
  the resident daemon (`dmbd` is a small launcher, `crates/dmbc/src/bin/dmbd.rs`) and the analysis engine
  (`dmbc analyze`, `tools/analyze` linked in). The shared binary is published per version under
  `E:/fluff-cache/dmb-bin`; its cache key is derived from the build graph (`tools/build/lib/dmbc_inputs.ts`).
- The request pipeline (`request_runner::run_build_with_host`) runs the same stages for the CLI, the one-shot
  host and the daemon; `doc/incremental_core.md` and `doc/retained_frontend.md` are its lane logs (append-only, not a design statement).
- Retained sessions keep frontend revisions, owner artifacts, lowered procedures and maps across edits; the
  disk cache (`dm-cache` segments) and `PairStore` back the one-shot path.
- Workspace: `byond-dmb` (DMB/RSC codec), the `dm-*` pipeline crates, `dmbc` (driver, daemon, analysis host),
  `dmb-equiv` (world equivalence for the DreamMaker cross-check) and `dmb-opendream` (the old OpenDream
  translator and `dmb-inspect`, used by `DM_COMPILER=shadow`; no compiler crate depends on it).

## How it is checked

- CI: `.github/workflows/dm_compiler_invariants.yml` runs `cargo test` for every compiler crate (library
  crates and `dmbc` as separate jobs) and the compiler cache key tests. `run_compile_checks.yml` compiles the
  production world with `dmbc`; the DreamMaker cross-check (`tools/ci/dm_equiv.sh`) compares both compilers'
  worlds (`doc/rewrite/native_compiler_issues.md` lists open differences).
- No CI job compares a daemon incremental build with a cold build, and none runs the `*_VERIFY` oracle modes.
- Known failing tests: none (all library crates passed on 2026-11-30, Windows).

## Source shape

31 Rust files are over 1,000 lines (largest: `crates/dmbc/src/daemon/service.rs`, `crates/dmb-equiv/src/canon.rs`,
`crates/dmbc/src/request_runner.rs`). `check_source_shape.py` reports them; no gate runs it.

## Commands

```
cargo test --manifest-path tools/dmb/Cargo.toml --profile dev-fast -p dmbc
cargo run --manifest-path tools/dmb/Cargo.toml -p dmbc -- compile fluffstation.dme --workers 8 -DCITESTING=1 --progress
cargo run --manifest-path tools/dmb/Cargo.toml -p dmb-opendream --bin dmb-inspect -- structural-diff EXPECTED.dmb ACTUAL.dmb REPORT.json ID
```

Wrap every cargo build or test on this machine with `tools/machine_slots.sh run cargo`.
