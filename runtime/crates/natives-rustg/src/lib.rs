//! rust-g, in process.
//!
//! The game talks to rust-g through `RUSTG_CALL(RUST_G, "symbol")(args...)` (`code/defines/host/rust_g.dm`). Here the
//! library is not loaded: `third_party/rust-g` is the source of tgstation/rust-g at the tag the game's `rust_g.dll` is built
//! from (6.1.0, `dependencies.sh`), linked as a normal crate, and each symbol DM calls is the crate's own `byond_fn!`
//! function called with the C argc/argv convention BYOND uses. Hashing, files, JSON, TOML, noise, time, URL, DMI and
//! iconforge, git, pathfinding, sound length, SQL and HTTP are rust-g's code, not a rewrite; a service that is absent or
//! unconfigured (a database that was never connected, an unreachable host) answers the way rust-g answers.
//!
//! [`install`] registers every symbol as an external native of the ecs runtime under the library names DM uses
//! (`rust_g64`, what `rust_g.dm` selects under OPENDREAM, and `rust_g`); [`call`] is the same call without a runtime, for
//! a world that dispatches natives itself.

mod table;

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};

use bevy_ecs::prelude::World;
use rustydream_ecs::{DmValue, EcsVmError, GeneratedRuntime, MetadataRuntime};

/// The library names DM passes to `call_ext` for rust-g.
pub const LIBRARIES: [&str; 2] = ["rust_g64", "rust_g"];

/// What `get_version` answers: the version of the vendored crate (`third_party/rust-g/Cargo.toml`, checked by a test).
pub const RUST_G_VERSION: &str = "6.1.0";

/// Every symbol [`call`] answers, `get_version` included.
pub fn symbols() -> impl Iterator<Item = &'static str> {
    std::iter::once("get_version").chain(table::TABLE.iter().map(|(name, _)| *name))
}

/// Why a call did not run.
#[derive(Debug, PartialEq, Eq)]
pub enum CallError {
    /// No such rust-g symbol (or the game does not call it).
    UnknownSymbol(String),
    /// An argument holds a NUL byte, which the C convention cannot carry.
    NulInArgument { symbol: String, index: usize },
    /// The rust-g function panicked.
    Panicked(String),
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CallError::UnknownSymbol(s) => write!(f, "rust-g has no symbol `{s}`"),
            CallError::NulInArgument { symbol, index } => {
                write!(f, "rust-g {symbol}: argument {index} contains a NUL byte")
            }
            CallError::Panicked(s) => write!(f, "rust-g {s} panicked"),
        }
    }
}

impl std::error::Error for CallError {}

/// A rust-g symbol found once ([`resolve`]) and called many times ([`call_symbol`]) with no name search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// The position in the symbol table; `None` is `get_version`, which the table does not hold.
    index: Option<usize>,
    name: &'static str,
}

impl Symbol {
    /// The symbol's name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }
}

/// The rust-g symbol `symbol`, when rust-g has it.
#[must_use]
pub fn resolve(symbol: &str) -> Option<Symbol> {
    if symbol == "get_version" {
        return Some(Symbol { index: None, name: "get_version" });
    }
    table::TABLE.iter().position(|(name, _)| *name == symbol).map(|i| Symbol { index: Some(i), name: table::TABLE[i].0 })
}

/// Calls rust-g's `symbol` with text arguments and returns its text answer (empty when rust-g answers nothing).
pub fn call(symbol: &str, args: &[String]) -> Result<String, CallError> {
    let sym = resolve(symbol).ok_or_else(|| CallError::UnknownSymbol(symbol.to_owned()))?;
    call_symbol(sym, args.iter().map(|a| a.as_bytes().to_vec()))
}

/// Calls a resolved symbol; each argument is its text's bytes (no NUL inside).
pub fn call_symbol(sym: Symbol, args: impl IntoIterator<Item = Vec<u8>>) -> Result<String, CallError> {
    let Some(index) = sym.index else { return Ok(RUST_G_VERSION.to_owned()) };
    let function = table::TABLE[index].1;
    let owned: Vec<CString> = args
        .into_iter()
        .enumerate()
        .map(|(index, a)| CString::new(a).map_err(|_| CallError::NulInArgument { symbol: sym.name.to_owned(), index }))
        .collect::<Result<_, _>>()?;
    let pointers: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
    // Safety: `pointers` holds `owned.len()` valid NUL-terminated strings that outlive the call; rust-g reads them and
    // returns a pointer into a thread-local buffer (or a static empty string) that stays valid until the next call on
    // this thread, which is copied out before anything else runs.
    let answer = catch_unwind(AssertUnwindSafe(|| unsafe {
        let out = function(pointers.len() as std::os::raw::c_int, pointers.as_ptr());
        if out.is_null() { String::new() } else { CStr::from_ptr(out).to_string_lossy().into_owned() }
    }));
    answer.map_err(|_| CallError::Panicked(sym.name.to_owned()))
}

/// DM's text of a number (`"[n]"`, what BYOND passes a native for a numeric argument): `%g` with six significant digits.
pub fn dm_number_text(n: f64) -> String {
    if n.is_nan() {
        return "nan".into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "inf" } else { "-inf" }.into();
    }
    if n == 0.0 {
        return "0".into();
    }
    let scientific = format!("{n:.5e}"); // d.ddddde[-]x
    let (mantissa, exponent) = scientific.split_once('e').expect("{:e} has an exponent");
    let exponent: i32 = exponent.parse().expect("exponent is an integer");
    if !(-4..6).contains(&exponent) {
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        return format!("{mantissa}e{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.abs());
    }
    let decimals = (5 - exponent).max(0) as usize;
    let fixed = format!("{n:.decimals$}");
    if fixed.contains('.') { fixed.trim_end_matches('0').trim_end_matches('.').to_owned() } else { fixed }
}

fn text_of(value: &DmValue) -> Result<String, EcsVmError> {
    Ok(match value {
        DmValue::Null => String::new(),
        DmValue::Number(n) => dm_number_text(*n),
        DmValue::String(s) | DmValue::TypePath(s) | DmValue::ResourcePath(s) => s.clone(),
        other => {
            return Err(EcsVmError::Unsupported(format!(
                "a {other:?} cannot be passed to rust-g (it takes text)"
            )));
        }
    })
}

/// Registers every rust-g symbol as an external native of `runtime`, under each name in [`LIBRARIES`].
pub fn install(runtime: MetadataRuntime) -> Result<MetadataRuntime, EcsVmError> {
    let mut runtime = runtime;
    for library in LIBRARIES {
        for symbol in symbols() {
            runtime = runtime.with_bevy_external_native(
                library,
                symbol,
                0,
                usize::from(u16::MAX),
                move |_: &dyn GeneratedRuntime, _: &mut World, args: &[DmValue]| {
                    let args = args.iter().map(text_of).collect::<Result<Vec<_>, _>>()?;
                    call(symbol, &args)
                        .map(DmValue::String)
                        .map_err(|e| EcsVmError::Unsupported(e.to_string()))
                },
            )?;
        }
    }
    Ok(runtime)
}
