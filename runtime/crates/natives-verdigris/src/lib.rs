//! The real verdigris binds as external natives of the runtime.
//!
//! `verdigris/ffi` is built here with its `inproc` host (`verdigris/host`): every `#[auxmacros::bind]` is a plain
//! function plus a `vg_host::NativeBind` row. [`install`] registers each row under the library and symbol DM calls
//! (`verdigris`, `byond:<fn>_ffi`) with `with_bevy_external_native`. A call converts the DM arguments to host handles,
//! installs a [`host::RuntimeHost`] over the runtime and the world for the duration of the bind, and converts the
//! result back. Nothing here is BYOND: the host operations are implemented over `DmValue`, `GeneratedRuntime::load_field`
//! and `store_field`.
//!
//! What a bind needs from the world beyond plain values (turf references, global variables, DM proc calls) comes
//! through one trait, [`WorldAccess`] (`world.rs`), that the world implements; [`EcsWorldAccess`] is the ecs runtime's.
//! A world that cannot do one of them fails the bind with a named error, never a fake result.

mod host;
mod world;

// The bind tables are linker-collected rows: reference the crates that hold them so their objects are linked.
extern crate verdigris as _verdigris;
extern crate vg_ffi as _vg_ffi;

pub use host::{HostRuntimeErrors, HostTables};
pub use world::{EcsWorldAccess, PendingProcCall, PendingProcCalls, WorldAccess, take_pending_calls};

use std::sync::Arc;

use bevy_ecs::prelude::World;
use rustydream_ecs::{DmValue, EcsVmError, GeneratedRuntime, MetadataRuntime};

/// The library name DM passes to `load_ext` (`verdigris`): the generated bindings use it for every bind.
pub const LIBRARY: &str = "verdigris";

/// Prefix of every symbol DM names (`byond:<fn>_ffi`).
pub const SYMBOL_PREFIX: &str = "byond:";

/// The symbols [`install`] registers, `(symbol, proc path, min args, max args)`, in a stable order.
#[must_use]
pub fn registered_binds() -> Vec<(String, &'static str, usize, usize)> {
    let mut rows: Vec<_> = vg_host::binds()
        .map(|b| (format!("{SYMBOL_PREFIX}{}", b.symbol), b.proc_path, b.min_args, b.max_args))
        .collect();
    rows.sort();
    rows
}

/// Calls bind `symbol` (`byond:<fn>_ffi`) directly, the way the registered native does, over any runtime.
/// This is what [`install`] registers for each row; it exists so a test or a tool can call a bind without building a full
/// `MetadataRuntime`.
pub fn call(
    runtime: &dyn GeneratedRuntime,
    access: &dyn WorldAccess,
    world: &mut World,
    symbol: &str,
    args: &[DmValue],
) -> Result<DmValue, EcsVmError> {
    let name = symbol.strip_prefix(SYMBOL_PREFIX).unwrap_or(symbol);
    let bind = vg_host::binds()
        .find(|b| b.symbol == name)
        .ok_or_else(|| EcsVmError::Unsupported(format!("no verdigris bind `{name}`")))?;
    host::invoke(runtime, access, world, bind.symbol, bind.call, args)
}

/// Registers every verdigris bind as an external native of `runtime`, over the ecs world's own turf table.
pub fn install(runtime: MetadataRuntime) -> Result<MetadataRuntime, EcsVmError> {
    install_with(runtime, Arc::new(EcsWorldAccess::default()))
}

/// [`install`] over a world that supplies its own [`WorldAccess`].
pub fn install_with(
    runtime: MetadataRuntime,
    access: Arc<dyn WorldAccess>,
) -> Result<MetadataRuntime, EcsVmError> {
    let mut runtime = runtime;
    let mut rows: Vec<&'static vg_host::NativeBind> = vg_host::binds().collect();
    rows.sort_by_key(|b| b.symbol);
    for bind in rows {
        let call = bind.call;
        let symbol = bind.symbol;
        let access = Arc::clone(&access);
        let max = if bind.max_args == usize::MAX { u16::MAX as usize } else { bind.max_args };
        runtime = runtime.with_bevy_external_native(
            LIBRARY,
            format!("{SYMBOL_PREFIX}{symbol}"),
            bind.min_args,
            max,
            move |rt: &dyn GeneratedRuntime, world: &mut World, args: &[DmValue]| {
                host::invoke(rt, access.as_ref(), world, symbol, call, args)
            },
        )?;
    }
    Ok(runtime)
}
