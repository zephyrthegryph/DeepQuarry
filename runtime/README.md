# runtime

FluffStation's own server runtime: RustyDream, a server-only reimplementation of BYOND's DreamDaemon whose compatibility target is an unmodified DreamSeeker client. It is imported unchanged from the standalone project (crate names `rustydream-*` and the workspace layout are kept so diffs against the original stay readable).

The kept execution path is `boot-open-dream-ecs`: compiler output is lowered to MIR, run by a Cranelift JIT with an interpreter fallback, on a Bevy ECS world.

## Build and test

```console
cd runtime
cargo build --release
cargo test --workspace
```

Cargo's target directory is `runtime/target` (gitignored).

## Boot a game

The command needs an absolute path to the game's OpenDream compiler JSON:

```console
target/release/rustydream boot-open-dream-ecs E:/path/to/game.json \
  --bind 127.0.0.1:7788 --stage-timeout-seconds 900 \
  --probe-skip-missing-externals --exit-after-ready
```

Other commands: `serve`, `query`, `import-open-dream-json`, `run-ir`, `dump-open-dream-mir`, `report-open-dream-native`, `decode-open-dream-bytecode`, `generate-open-dream-ecs`, `run-open-dream-mir-ecs`, `probe-open-dream-constructor`. See `docs/NATIVE_INVERSION_HANDOFF.md` for the history of the boot path and `AGENTS.md` here for the live-BYOND safety rules that still apply.

## OpenDream input is temporary

`crates/compiler-opendream` (the OpenDream JSON/MIR adapter) and the 32-line `crates/compiler` facade exist because `ecs` and `engine` depend on the adapter. They stay until the dmbc compiler (`tools/dmb`) feeds the runtime with its own output stage, at which point the adapter goes.

## What was dropped from the original

- Crates `aot-rust`, `aot-runtime`, `aot-bevy-ecs`, and the CLI command `generate-open-dream-rust` with its cache, build and run helpers: translating the whole game to Rust took 12-19 minute builds, so that route was rejected.
- `captures/` (314 MB of recorded sessions), `target/`, build logs, runtime `data/logs`, and the `resource_*_probe.*` files in the root.
