# Runtime status

One line per landed step: what works, what is next, how to reproduce.

- bvm step 1 (semantics table): `runtime/crates/bvm/src/ops.rs` has a row for every opcode of `tools/dmb/src/opcodes.txt`; `runtime/docs/byond_ops.md` is generated from it. Next: the interpreter core. Reproduce: `cd runtime && cargo test -p rustydream-bvm ops` (`UPDATE_DOCS=1` regenerates the doc).
