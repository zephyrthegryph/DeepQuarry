//! Rust functions the runtime runs in place of interpreting a game proc body; the DM stays the reference and the fallback
//! (`runtime/docs/replacements.md`). Each one is a [`Replacement`] in [`REPLACEMENTS`]; [`LOCK`] is the committed hash lock
//! (`replacements.lock`) that says which DM bodies they were written against. `rustydream_bvm::Vm::install_replacements`
//! installs those whose lock still holds.
//!
//! Rules: no built-in behaviour re-implemented here (read and write the world through `Native`), nothing that can sleep, every
//! covered DM body named in `covers`, every field declared in `fields`. After a DM edit the lock goes stale and the DM runs until
//! someone re-reads the DM, brings the Rust in line and runs `replacements <image> --update`.

use rustydream_bvm::replace::Replacement;

mod entry_signature;

/// The lock text the table was written against.
pub const LOCK: &str = include_str!("../replacements.lock");

/// The lock file's path in the source tree (the `--update` tool writes it).
pub const LOCK_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/replacements.lock");

/// The covered bodies' listings beside the lock (`--update` diffs them).
pub const BODIES_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/bodies");

/// Every game replacement.
pub static REPLACEMENTS: &[Replacement] = &[entry_signature::ENTRY_SIGNATURE, entry_signature::ENTRY_VALUE_SIGNATURE];
