//! Metadata + lifecycle binds: version, features, allocator diagnostics,
//! init and cleanup.
use vg_host::prelude::*;
use const_format::formatcp as const_format;
use eyre::Result;

// bosion can fail to resolve git state in some environments (shallow clone, git
// worktrees, missing git binary). Fall back to literal placeholders so the build
// stays green — verdigris_version()/verdigris_features() are diagnostics, not
// load-bearing.
const GIT_HASH: &str = match option_env!("BOSION_GIT_COMMIT_SHORTHASH") {
    Some(h) => h,
    None => "unknown",
};
const CRATE_FEATURES: &str = match option_env!("BOSION_CRATE_FEATURES") {
    Some(f) => f,
    None => "",
};
const VERSION_STRING: &str = const_format!(
    "{name} v{version} ({git_hash})",
    name = "verdigris",
    version = env!("CARGO_PKG_VERSION"),
    git_hash = GIT_HASH,
);

// `#[auxmacros::bind]` wraps each body in catch_unwind so a panic surfaces to
// DM as a runtime instead of unwinding across the FFI boundary and aborting
// DreamDaemon.
/// @dm-signature () -> text
#[auxmacros::bind("/proc/verdigris_version")]
fn verdigris_version() -> Result<HostValue> {
    Ok(crate::held::Held::new_str(VERSION_STRING)?.leak())
}

/// The library's bind-set hash. Side-effect free: the generated bindings call
/// it on first use, before any other bind, and refuse a DLL from another bind
/// set (compiled-map atoms call in before `world/New()` runs `verdigris_init`).
/// @dm-signature () -> text
#[auxmacros::bind("/proc/verdigris_abi")]
fn verdigris_abi() -> Result<HostValue> {
    Ok(crate::held::Held::new_str(crate::abi::ABI)?.leak())
}

/// @dm-signature () -> text
#[auxmacros::bind("/proc/verdigris_features")]
fn verdigris_features() -> Result<HostValue> {
    Ok(crate::held::Held::new_str(CRATE_FEATURES)?.leak())
}

/// @dm-health returns list
/// @dm-signature () -> list
#[auxmacros::bind("/proc/verdigris_allocator_diagnostics")]
fn verdigris_allocator_diagnostics() -> Result<HostValue> {
    let (current, peak) = crate::allocator::diagnostics();
    let values = [current, peak]
        .into_iter()
        .map(|value| HostValue::from(value as f32))
        .collect::<Vec<_>>();
    Ok(crate::held::hand_list(&values)?)
}

/// One-time global state init and the version handshake. DM calls this in
/// `/world/New()` before any other verdigris call, passing its generated
/// `VERDIGRIS_ABI`. Returns the library's ABI string; DM stops the boot when it
/// differs (a DLL and a DM build from different bind sets).
/// @dm-signature (dm_abi: text) -> text
#[auxmacros::bind("/proc/verdigris_init")]
fn verdigris_init(dm_abi: HostValue) -> Result<HostValue> {
    let dm_abi = dm_abi.get_string().unwrap_or_default();
    if dm_abi != crate::abi::ABI {
        eyre::bail!(
            "verdigris ABI mismatch: library {} vs DM {:?}; rebuild the DLL and the DM from the same tree",
            crate::abi::ABI,
            dm_abi
        );
    }
    vg_core::panic_site::install();
    // A soft reboot ran `world/Del()` (vg_world_shutdown) but kept the DLL.
    crate::world::revive()?;
    crate::entity::reset_all()?;
    crate::adjacency::reset();
    Ok(crate::held::Held::new_str(crate::abi::ABI)?.leak())
}

/// Drop transient Rust-side state for a clean `/world/New()`
/// (`rust_bindings.md` §4: "world start ... resets every Rust store"). Every
/// registered entity domain (§1) drops its components and the entity table
/// itself is rebuilt, so no `vg_entity` handle survives into a new round.
/// @dm-signature () -> null
#[auxmacros::bind("/proc/verdigris_cleanup")]
fn verdigris_cleanup() -> Result<HostValue> {
    crate::entity::reset_all()?;
    crate::adjacency::reset();
    Ok(HostValue::null())
}
