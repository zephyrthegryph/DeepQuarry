//! The host-value layer under every verdigris bind (`verdigris/README.md`, "One native code base, two hosts").
//!
//! Binds are written against [`HostValue`] and the operations on it. Which implementation that is, is chosen at build
//! time by one cargo feature:
//!
//! - `byond`: `HostValue` *is* `byondapi::value::ByondValue`, [`HostError`] is `byondapi::Error`, and every operation is
//!   the byondapi call itself. Nothing is added to the call path.
//! - `inproc`: `HostValue` is an 8-byte `Copy` handle of the same shape (number, string id, typed ref, list ref) and the
//!   reads and calls that need a world (list contents, vars, proc calls, strings, releases) go through the [`Host`]
//!   installed for the current native call with [`with_host`]. The runtime implements [`Host`] over its own values.
//!
//! With neither feature the crate is empty (a plain `cargo check --workspace` builds it); every dependent enables one.
//!
//! The operations the binds use are the whole contract: see [`Host`].

#[cfg(all(feature = "byond", feature = "inproc"))]
compile_error!("vg-host: enable exactly one of the features `byond` and `inproc`");

#[cfg(feature = "byond")]
mod byond;
#[cfg(feature = "byond")]
pub use byond::*;

#[cfg(feature = "inproc")]
mod inproc;
#[cfg(feature = "inproc")]
pub use inproc::*;

/// What a bind file imports: the value type, its type tags, the name-id macro.
pub mod prelude {
    pub use super::{HostError, HostType, HostValue, byond_string};
}
