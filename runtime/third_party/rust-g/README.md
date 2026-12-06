# rust-g 6.1.0 (vendored)

The unmodified source of https://github.com/tgstation/rust-g at tag `6.1.0` (`RUST_G_VERSION` in `dependencies.sh`, the
version `rust_g.dll` at the repository root is built from), MIT licensed (`LICENSE`).

Two files differ from the tag, nothing else:

* `Cargo.toml`: `crate-type` is `["rlib"]` instead of `["cdylib"]` (cargo cannot link a cdylib-only dependency, and the
  runtime calls the `byond_fn!` functions in-process), and the `[profile.release]` table is dropped (a non-root package's
  profile is ignored).
* `build.rs` is not copied: it only writes the DM API file (`target/rust_g.dm`) that this repository keeps at
  `code/defines/host/rust_g.dm`.

Used by `runtime/crates/natives-rustg`, which enables `allow_non_32bit` (the runtime is x86_64; the DLL under BYOND is i686).
To update: copy `src/` and `Cargo.toml` of the new tag again and reapply the two changes above.
