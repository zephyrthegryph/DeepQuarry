//! The legacy `/datum/gas_mixture` binds: DM's gas API over [`mix`]'s
//! handles (every bind loads, changes and stores through `with_mix*`).

use crate::held::HeldRead;
use vg_host::prelude::*;
use eyre::Result;
use vg_gas::gas::constants::{GAS_MIN_MOLES, MINIMUM_MOLES_DELTA_TO_MOVE};
use vg_gas::gas::{self, Mixture, constants, gas_idx_from_string};
use vg_gas::power_budget;
use vg_heat::GasCoupling;
use vg_heat::components::gas_kind;

use super::mix::{self, MixRef, with_mix, with_mix_mut, with_mixes_mut, with_mixes2};
use super::parser;

/// Reads a `GAS_ID_*` `HostValue`, then defers to the pure lookup
/// (`gas/types.rs`'s own docs, `rust_architecture.md` step 6 decision 1):
/// this thin wrapper is the only reason `react_hook`'s callers below still
/// need `byondapi` at all for gas indices, pending `lib.rs`'s own move to
/// `ffi/src/gas.rs`.
fn gas_idx_from_value(value: &HostValue) -> Result<gas::GasIDX> {
    let raw = value
        .get_number()
        .map_err(|_| eyre::eyre!("gas IDs are numbers (GAS_ID_*), got {value:?}"))?;
    gas::gas_idx_from_value(raw)
}

/// Values per `auxmos_batch_transfer` operation.
const BATCH_TRANSFER_STRIDE: usize = 5;

/// Binds a gas mixture datum to a pipe region's gas (the handle from
/// `vg_pipe_upsert`/`vg_pipe_commit`, `verdigris/ffi/src/pipes.rs`). The
/// datum's own slot is freed.
/// @dm-signature (src_ref: /datum/gas_mixture, handle: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/__bind_handle")]
fn bind_handle(mut src: HostValue, handle: HostValue) -> Result<HostValue> {
    let Some(target) = MixRef::from_f32(handle.get_number()?) else {
        eyre::bail!("invalid gas handle {handle:?}");
    };
    if !matches!(target, MixRef::Pipe(_)) {
        eyre::bail!("only pipe region handles can be bound");
    }
    if let Ok(MixRef::Main(slot)) = MixRef::of(&src) {
        mix::free(slot);
    }
    target.store(&mut src)?;
    Ok(HostValue::null())
}

/// Args: (ms). Runs callbacks until time limit is reached. If time limit is omitted, runs all callbacks.
/// @dm-signature (remaining: num) -> num
#[auxmacros::bind("/proc/process_atmos_callbacks")]
fn atmos_callback_handle(remaining: HostValue) -> Result<HostValue> {
    auxcallback::callback_processing_hook(remaining)
}

/// Gives a new `/datum/gas_mixture` a main-owned slot sized from its
/// `initial_volume`, and writes the handle into it.
/// @dm-signature (src_ref: /datum/gas_mixture) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/__gasmixture_register")]
fn register_gasmixture_hook(mut src: HostValue) -> Result<HostValue> {
    let volume = src.read_number_id(byond_string!("initial_volume"))?;
    let slot = mix::alloc(Mixture::from_vol(volume))?;
    MixRef::Main(slot).store(&mut src)?;
    Ok(HostValue::null())
}

/// Frees every main-owned slot whose datum is not in `mixtures` (a list of
/// every live `/datum/gas_mixture`); `/world/New()` calls it once. Returns
/// the number of slots freed. See [`mix::retain`].
/// @dm-signature (mixtures: list(/datum/gas_mixture)) -> num
#[auxmacros::bind("/proc/gas_retain_mixtures")]
fn gas_retain_mixtures(mixtures: HostValue) -> Result<HostValue> {
    let keep: std::collections::HashSet<u32> = mixtures
        .held_pairs()?
        .iter()
        .filter_map(|(m, _)| match MixRef::of(m) {
            Ok(MixRef::Main(slot)) => Some(slot),
            _ => None,
        })
        .collect();
    #[allow(clippy::cast_precision_loss)]
    Ok((mix::retain(&keep) as f32).into())
}

/// Frees a mixture's main-owned slot. Turf and pipe gas outlive their datums
/// (the cell and the region own it).
/// @dm-signature (src_ref: /datum/gas_mixture) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/__gasmixture_unregister")]
fn unregister_gasmixture_hook(mut src: HostValue) -> Result<HostValue> {
    // A stale handle frees nothing: its slot belongs to whoever reuses it.
    if let Ok(MixRef::Main(slot)) = MixRef::of(&src) {
        mix::free(slot);
    }
    // The datum is dead: it no longer names any mixture.
    MixRef::clear(&mut src)?;
    Ok(HostValue::null())
}

/// The id other binds take for this mixture (watches, pipe ports, pump
/// transfers). Null for a datum with no handle; a stale handle is refused.
/// @dm-signature (src_ref: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/__arena_id")]
fn checked_arena_id(src: HostValue) -> Result<HostValue> {
    let Ok((r, held)) = MixRef::of_unchecked(&src) else {
        return Ok(HostValue::null());
    };
    mix::check_generation(r, held).map_err(|stale| stale.report(&src))?;
    #[allow(clippy::cast_precision_loss)]
    Ok((r.id() as f32).into())
}

/// The generation this mixture's handle is valid for, to queue next to
/// [`checked_arena_id`]'s id (a queued batch keeps no datum). Null for a datum
/// with no handle; a stale handle is refused.
/// @dm-signature (src_ref: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/__arena_generation")]
fn checked_arena_generation(src: HostValue) -> Result<HostValue> {
    let Ok((r, held)) = MixRef::of_unchecked(&src) else {
        return Ok(HostValue::null());
    };
    mix::check_generation(r, held).map_err(|stale| stale.report(&src))?;
    #[allow(clippy::cast_precision_loss)]
    Ok((mix::generation(r) as f32).into())
}

/// The mixture's gas revision (bumped whenever its gas changes).
/// @dm-signature (src_ref: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/revision")]
fn hook_mix_revision(src: HostValue) -> Result<HostValue> {
    let r = MixRef::of(&src)?;
    #[allow(clippy::cast_precision_loss)]
    Ok(((mix::revision(r) & 0x00FF_FFFF) as f32).into())
}

/// Returns: Heat capacity, in J/K (probably).
/// @dm-signature (src_ref: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/heat_capacity")]
fn heat_cap_hook(src: HostValue) -> Result<HostValue> {
    with_mix(&src, |mix| Ok(mix.heat_capacity().into()))
}

/// Args: (min_heat_cap). Sets the mix's minimum heat capacity.
/// @dm-signature (src_ref: /datum/gas_mixture, arg_min: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/set_min_heat_capacity")]
fn min_heat_cap_hook(src: HostValue, arg_min: HostValue) -> Result<HostValue> {
    let min = arg_min.get_number()?;
    with_mix_mut(&src, |mix| {
        mix.set_min_heat_capacity(min);
        Ok(HostValue::null())
    })
}

/// Returns: Amount of substance, in moles.
/// @dm-signature (src_ref: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/total_moles")]
fn total_moles_hook(src: HostValue) -> Result<HostValue> {
    with_mix(&src, |mix| Ok(mix.total_moles().into()))
}

/// Returns: the mix's pressure, in kilopascals.
/// @dm-signature (src_ref: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/return_pressure")]
fn return_pressure_hook(src: HostValue) -> Result<HostValue> {
    with_mix(&src, |mix| Ok(mix.return_pressure().into()))
}

/// Returns: the mix's temperature, in kelvins.
/// @dm-signature (src_ref: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/return_temperature")]
fn return_temperature_hook(src: HostValue) -> Result<HostValue> {
    with_mix(&src, |mix| Ok(mix.get_temperature().into()))
}

/// Returns: the mix's volume, in liters.
/// @dm-signature (src_ref: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/return_volume")]
fn return_volume_hook(src: HostValue) -> Result<HostValue> {
    with_mix(&src, |mix| Ok(mix.volume.into()))
}

/// Returns: the mix's thermal energy, the product of the mixture's heat capacity and its temperature.
/// @dm-signature (src_ref: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/thermal_energy")]
fn thermal_energy_hook(src: HostValue) -> Result<HostValue> {
    with_mix(&src, |mix| Ok(mix.thermal_energy().into()))
}

/// Args: (mixture). Merges the gas from the giver into src, without modifying the giver mix.
/// @dm-signature (src_ref: /datum/gas_mixture, giver: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/merge")]
fn merge_hook(src: HostValue, giver: HostValue) -> Result<HostValue> {
    with_mixes_mut(&src, &giver, |src_mix, giver_mix| {
        src_mix.merge(giver_mix);
        Ok((!src_mix.is_immutable()).into())
    })
}

/// Args: (mixture, ratio). Takes the given ratio of gas from src and puts it into the argument mixture. Ratio is a number between 0 and 1.
/// @dm-signature (src_ref: /datum/gas_mixture, into: /datum/gas_mixture, ratio_arg: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/__remove_ratio")]
fn remove_ratio_hook(
    src: HostValue,
    into: HostValue,
    ratio_arg: HostValue,
) -> Result<HostValue> {
    let ratio = ratio_arg.get_number().unwrap_or_default();
    with_mixes_mut(&src, &into, |src_mix, into_mix| {
        src_mix.remove_ratio_into(ratio, into_mix);
        Ok(HostValue::null())
    })
}

/// Args: (mixture, amount). Takes the given amount of gas from src and puts it into the argument mixture. Amount is amount of substance in moles.
/// @dm-signature (src_ref: /datum/gas_mixture, into: /datum/gas_mixture, amount_arg: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/__remove")]
fn remove_hook(src: HostValue, into: HostValue, amount_arg: HostValue) -> Result<HostValue> {
    let amount = amount_arg.get_number().unwrap_or_default();
    with_mixes_mut(&src, &into, |src_mix, into_mix| {
        src_mix.remove_into(amount, into_mix);
        Ok(HostValue::null())
    })
}

/// Arg: (mixture). Makes src into a copy of the argument mixture.
/// @dm-signature (src_ref: /datum/gas_mixture, giver: /datum/gas_mixture) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/copy_from")]
fn copy_from_hook(src: HostValue, giver: HostValue) -> Result<HostValue> {
    with_mixes_mut(&src, &giver, |src_mix, giver_mix| {
        src_mix.copy_from_mutable(giver_mix);
        Ok(HostValue::null())
    })
}

/// Returns: a flat list `id, moles, id, moles, ...` of every gas present in the
/// mixture, with numeric `GAS_ID_*` IDs. One call replaces a get_gases() plus a
/// get_moles() per gas.
/// @dm-signature (src_ref: /datum/gas_mixture) -> list
#[auxmacros::bind("/datum/gas_mixture/proc/get_gases")]
fn get_gases_hook(src: HostValue) -> Result<HostValue> {
    with_mix(&src, |mix| {
        let mut flat = Vec::new();
        mix.for_each_gas(|idx, moles| {
            if moles > GAS_MIN_MOLES {
                flat.push(HostValue::from(idx as f32));
                flat.push(HostValue::from(moles));
            }
            Ok(())
        })?;
        Ok(crate::held::hand_list(&flat)?)
    })
}

/// Floats per mixture in `read_mixtures`: pressure, temperature, volume,
/// total moles, heat capacity, then the moles of every gas by ID.
/// @dm-define GAS_READ_HEADER
pub const GAS_READ_HEADER: usize = 5;

/// The handles of a DM list of gas mixtures, in order: `None` for a null or unregistered entry (reads as zeroes). A stale handle is a bug: refused,
/// never read as zeroes.
fn mixture_refs(mixtures: &HostValue) -> Result<Vec<Option<MixRef>>> {
    // get_list_values, not iter(): iter() stops at the first null entry.
    mixtures
        .held_list()?
        .iter()
        .map(|mix| match MixRef::of_unchecked(mix) {
            Err(_) => Ok(None),
            Ok((r, held)) => mix::check_generation(r, held)
                .map(|()| Some(r))
                .map_err(|stale| stale.report(mix)),
        })
        .collect()
}

/// One coherent sample. The legacy header is followed by present (id, moles)
/// pairs, independent of the number of substances registered in the world.
/// @dm-signature (src_ref: /datum/gas_mixture) -> list
#[auxmacros::bind("/proc/read_gas_sample")]
fn read_gas_sample(src: HostValue) -> Result<HostValue> {
    let values = with_mix(&src, |mix| {
        let mut values = Vec::with_capacity(GAS_READ_HEADER + 6);
        values.extend([
            mix.return_pressure(),
            mix.get_temperature(),
            mix.volume,
            mix.total_moles(),
            mix.heat_capacity(),
        ]);
        for (id, amount) in mix.iter_moles() {
            values.extend([id as f32, amount]);
        }
        Ok(values)
    })?;
    crate::arg::number_list(&values)
}

fn gas_selector(value: &HostValue) -> Result<u32> {
    let n = value.get_number()?;
    if !(0.0..33_554_432.0).contains(&n) || n.fract() != 0.0 {
        eyre::bail!("Invalid gas selector {n}");
    }
    Ok(n as u32)
}

/// Batched read. Args: (list of gas mixtures). Returns one flat list with, for
/// each mixture in order, `GAS_READ_HEADER` floats (pressure, temperature,
/// volume, total moles, heat capacity) followed by `GAS_ID_COUNT` mole counts.
/// A null or unregistered entry reads as all zeroes. Used by DM loops that used
/// to call several getters per mixture.
/// @dm-signature (mixtures: list(/datum/gas_mixture)) -> list
#[auxmacros::bind("/proc/read_mixtures")]
fn read_mixtures(mixtures: HostValue) -> Result<HostValue> {
    let refs = mixture_refs(&mixtures)?;
    let stride = GAS_READ_HEADER + gas::GAS_COUNT;
    let values = {
        let mut values = Vec::with_capacity(refs.len() * stride);
        for r in &refs {
            let Some(mix) = r.and_then(mix::load) else {
                values.extend(std::iter::repeat_n(0.0, stride));
                continue;
            };
            values.extend([
                mix.return_pressure(),
                mix.get_temperature(),
                mix.volume,
                mix.total_moles(),
                mix.heat_capacity(),
            ]);
            values.extend((0..gas::GAS_COUNT).map(|gas| mix.get_moles(gas)));
        }
        values
    };
    crate::arg::number_list(&values)
}

/// Floats before the requested gases in a `read_mixture_levels` row: pressure, temperature, total moles.
/// @dm-define GAS_LEVELS_HEADER
pub const GAS_LEVELS_HEADER: usize = 3;

/// One `read_mixture_levels` row: pressure (kPa), temperature (K), total moles, then the moles of each of `gases` (gas IDs), in order.
fn levels_row(mix: &Mixture, gases: &[usize], out: &mut Vec<f32>) {
    out.extend([
        mix.return_pressure(),
        mix.get_temperature(),
        mix.total_moles(),
    ]);
    out.extend(gases.iter().map(|&gas| mix.get_moles(gas)));
}

/// Batched read of the few values a gauge, a requirement or a window needs. Args: (list of gas mixtures, list of gas IDs). Returns one flat list with,
/// for each mixture in order, `GAS_LEVELS_HEADER` floats (pressure, temperature, total moles) followed by the moles of each requested gas, in the order
/// asked. A null or unregistered entry reads as all zeroes; a stale handle is refused. Lighter than `read_mixtures` (no volume, heat capacity or all
/// the gases) for a loop over many mixtures.
/// @dm-signature (mixtures: list(/datum/gas_mixture), gas_ids: list(num)) -> list
#[auxmacros::bind("/proc/read_mixture_levels")]
fn read_mixture_levels(mixtures: HostValue, gas_ids: HostValue) -> Result<HostValue> {
    let refs = mixture_refs(&mixtures)?;
    let gases = gas_ids
        .held_list()?
        .iter()
        .map(|g| {
            let id = crate::arg::index(g, "gas id")?;
            if id >= vg_gas::gate::gas_count() {
                eyre::bail!("read_mixture_levels: no gas {id}");
            }
            Ok(id)
        })
        .collect::<Result<Vec<_>>>()?;
    let stride = GAS_LEVELS_HEADER + gases.len();
    let mut values = Vec::with_capacity(refs.len() * stride);
    for r in &refs {
        match r.and_then(mix::load) {
            Some(mix) => levels_row(&mix, &gases, &mut values),
            None => values.extend(std::iter::repeat_n(0.0, stride)),
        }
    }
    crate::arg::number_list(&values)
}

/// Batched change counters. Args: (list of gas mixtures). One float per mixture, in order: the mixture's revision (the counter that moves whenever its gas
/// changes, low 24 bits), 0 for a null or unregistered entry. A stale handle is refused with an error, as in `read_mixtures`, never read as zero. The unit-test
/// guards compare two of these reads to find the mixtures a test touched, instead of reading every mixture whole.
/// @dm-signature (mixtures: list(/datum/gas_mixture)) -> list
#[auxmacros::bind("/proc/read_mixture_revisions")]
fn read_mixture_revisions(mixtures: HostValue) -> Result<HostValue> {
    let values = mixtures
        .held_list()?
        .iter()
        .map(|mix| match MixRef::of_unchecked(mix) {
            // Null or unregistered: reads as zero.
            Err(_) => Ok(HostValue::from(0.0_f32)),
            // A stale handle is a bug: refuse it, never read zero for it.
            Ok((r, held)) => mix::check_generation(r, held)
                .map(|()| {
                    #[allow(clippy::cast_precision_loss)]
                    HostValue::from((mix::revision(r) & 0x00FF_FFFF) as f32)
                })
                .map_err(|stale| stale.report(mix)),
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(crate::held::hand_list(&values)?)
}

thread_local! {
    /// Air watches (see `air_watch_new`): watch id -> the resolved handle and the generation it was resolved at, per watched mixture (None for a null or unregistered
    /// entry). A watch reads no datum when it is asked what changed, so the question costs a counter read per mixture, not two var reads and a lookup.
    static AIR_WATCHES: std::cell::RefCell<AirWatches> = std::cell::RefCell::new(AirWatches::default());
}

#[cfg(feature = "inproc")]
checkpoint_locals! {
    AIR_WATCHES: AirWatches,
}

/// How many air watches stay resident. The unit-test guard keeps one for its session and the air-guard tests a few throwaway ones; the oldest is dropped past this,
/// and a caller whose watch was dropped is told (`air_watch_changed` returns null) and makes a new one.
const AIR_WATCH_CAP: usize = 16;

#[derive(Default)]
#[cfg_attr(feature = "inproc", derive(serde::Serialize, serde::Deserialize))]
struct AirWatches {
    next: u32,
    entries: std::collections::BTreeMap<u32, Vec<Option<(MixRef, u32)>>>,
}

/// One watched mixture: its handle and generation when the datum is a registered, current mixture, else None.
fn air_watch_entry(mix: &HostValue) -> Result<Option<(MixRef, u32)>> {
    match MixRef::of_unchecked(mix) {
        Err(_) => Ok(None),
        Ok((r, held)) => mix::check_generation(r, held)
            .map(|()| Some((r, mix::generation(r))))
            .map_err(|stale| stale.report(mix)),
    }
}

#[allow(clippy::cast_precision_loss)]
fn index_value(i: usize) -> HostValue {
    HostValue::from(i as f32)
}

/// Args: (list of gas mixtures). Starts a watch over them, in order, and returns its id. A stale handle is refused with an error, as in `read_mixtures`.
/// @dm-signature (mixtures: list(/datum/gas_mixture)) -> num
#[auxmacros::bind("/proc/air_watch_new")]
fn air_watch_new(mixtures: HostValue) -> Result<HostValue> {
    let entries = mixtures
        .held_list()?
        .iter()
        .map(air_watch_entry)
        .collect::<Result<Vec<_>>>()?;
    let id = AIR_WATCHES.with_borrow_mut(|w| {
        w.next += 1;
        let id = w.next;
        w.entries.insert(id, entries);
        while w.entries.len() > AIR_WATCH_CAP {
            w.entries.pop_first();
        }
        id
    });
    Ok(index_value(id as usize))
}

/// Args: (watch id, list of the revisions the caller last took, one per watched mixture). The 1-based indices of the watched mixtures that changed since: their
/// revision is not the one given, or their handle's owner was replaced or freed since the watch resolved it (the caller then looks the mixture up again and
/// rebinds it with `air_watch_rebind`). Null when the watch is gone (dropped past the cap), so the caller starts a new one.
/// @dm-signature (watch: num, revisions: list(num)) -> list
#[auxmacros::bind("/proc/air_watch_changed")]
fn air_watch_changed(watch: HostValue, revisions: HostValue) -> Result<HostValue> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let id = crate::arg::whole(&watch, "watch id")?;
    let revs = revisions
        .held_list()?
        .iter()
        .map(|v| v.get_number().unwrap_or(f32::NAN))
        .collect::<Vec<_>>();
    let changed = AIR_WATCHES.with_borrow(|w| {
        let entries = w.entries.get(&id)?;
        let mut changed = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            let now = match entry {
                None => 0.0_f32,
                Some((r, held)) => {
                    if mix::generation(*r) != *held {
                        changed.push(index_value(i + 1));
                        continue;
                    }
                    #[allow(clippy::cast_precision_loss)]
                    {
                        (mix::revision(*r) & 0x00FF_FFFF) as f32
                    }
                }
            };
            let was = revs.get(i).copied().unwrap_or(f32::NAN);
            if was.is_nan() || (now - was).abs() > f32::EPSILON {
                changed.push(index_value(i + 1));
            }
        }
        Some(changed)
    });
    let Some(changed) = changed else {
        return Ok(HostValue::null());
    };
    Ok(crate::held::hand_list(&changed)?)
}

/// Args: (watch id, list of 1-based indices, list of the mixtures now at those indices). Points the watch's entries at the given mixtures (a turf given a new air
/// datum). A stale handle is refused with an error.
/// @dm-signature (watch: num, indices: list(num), mixtures: list(/datum/gas_mixture)) -> null
#[auxmacros::bind("/proc/air_watch_rebind")]
fn air_watch_rebind(
    watch: HostValue,
    indices: HostValue,
    mixtures: HostValue,
) -> Result<HostValue> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let id = crate::arg::whole(&watch, "watch id")?;
    let indices = indices.held_list()?;
    let fresh = mixtures
        .held_list()?
        .iter()
        .map(air_watch_entry)
        .collect::<Result<Vec<_>>>()?;
    AIR_WATCHES.with_borrow_mut(|w| {
        let Some(entries) = w.entries.get_mut(&id) else {
            eyre::bail!("air watch {id} is gone");
        };
        for (idx, entry) in indices.iter().zip(fresh) {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let i = crate::arg::index(&idx, "gas index")?;
            if let Some(slot) = i.checked_sub(1).and_then(|i| entries.get_mut(i)) {
                *slot = entry;
            }
        }
        Ok(())
    })?;
    Ok(HostValue::null())
}

/// Args: (temperature). Sets the temperature of the mixture. Will be set to 2.7 if it's too low.
/// @dm-signature (src_ref: /datum/gas_mixture, arg_temp: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/set_temperature")]
fn set_temperature_hook(src: HostValue, arg_temp: HostValue) -> Result<HostValue> {
    let v = arg_temp.get_number()?;
    if v.is_finite() {
        with_mix_mut(&src, |mix| {
            mix.set_temperature(v.max(2.7));
            Ok(HostValue::null())
        })
    } else {
        Err(eyre::eyre!(
            "Attempted to set a temperature to a number that is NaN or infinite."
        ))
    }
}

/// Args: (gas_id). Returns the heat capacity from the given gas, in J/K (probably).
/// @dm-signature (src_ref: /datum/gas_mixture, gas_id: num) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/partial_heat_capacity")]
fn partial_heat_capacity(src: HostValue, gas_id: HostValue) -> Result<HostValue> {
    with_mix(&src, |mix| {
        Ok(mix
            .partial_heat_capacity(gas_idx_from_value(&gas_id)?)
            .into())
    })
}

/// A number argument that must be finite, like `set_moles` requires.
fn finite_arg(v: &HostValue, what: &str) -> Result<f32> {
    let n = v.get_number()?;
    if n.is_finite() {
        Ok(n)
    } else {
        Err(eyre::eyre!("{what} must be finite, got NaN or infinity."))
    }
}

/// Args: (volume). Sets the volume of the gas.
/// @dm-signature (src_ref: /datum/gas_mixture, vol_arg: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/set_volume")]
fn set_volume_hook(src: HostValue, vol_arg: HostValue) -> Result<HostValue> {
    let volume = finite_arg(&vol_arg, "gas mixture volume")?;
    if volume < 0.0 {
        return Err(eyre::eyre!("Attempted to set a negative gas mixture volume."));
    }
    with_mix_mut(&src, |mix| {
        mix.volume = volume;
        Ok(HostValue::null())
    })
}

/// Args: (gas_id). Returns: the amount of substance of the given gas, in moles.
/// @dm-signature (src_ref: /datum/gas_mixture, gas_id: num) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/get_moles")]
fn get_moles_hook(src: HostValue, gas_id: HostValue) -> Result<HostValue> {
    with_mix(&src, |mix| {
        Ok(mix.get_moles(gas_idx_from_value(&gas_id)?).into())
    })
}

/// Args: (gas_id, moles). Sets the amount of substance of the given gas, in moles.
/// @dm-signature (src_ref: /datum/gas_mixture, gas_id: num, amt_val: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/set_moles")]
fn set_moles_hook(src: HostValue, gas_id: HostValue, amt_val: HostValue) -> Result<HostValue> {
    let vf = amt_val.get_number()?;
    if !vf.is_finite() {
        return Err(eyre::eyre!("Attempted to set moles to NaN or infinity."));
    }
    if vf < 0.0 {
        return Err(eyre::eyre!("Attempted to set moles to a negative number."));
    }
    with_mix_mut(&src, |mix| {
        mix.set_moles(gas_idx_from_value(&gas_id)?, vf);
        Ok(HostValue::null())
    })
}
/// Args: (gas_id, moles). Adjusts the given gas's amount by the given amount, e.g. (GAS_O2, -0.1) will remove 0.1 moles of oxygen from the mixture.
/// @dm-signature (src_ref: /datum/gas_mixture, id_val: num, num_val: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/adjust_moles")]
fn adjust_moles_hook(
    src: HostValue,
    id_val: HostValue,
    num_val: HostValue,
) -> Result<HostValue> {
    let vf = finite_arg(&num_val, "adjust_moles amount")?;
    with_mix_mut(&src, |mix| {
        mix.adjust_moles(gas_idx_from_value(&id_val)?, vf);
        Ok(HostValue::null())
    })
}

/// Args: (gas_id, moles, temp). Adjusts the given gas's amount by the given amount, with that gas being treated as if it is at the given temperature.
/// @dm-signature (src_ref: /datum/gas_mixture, id_val: num, num_val: num, temp_val: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/adjust_moles_temp")]
fn adjust_moles_temp_hook(
    src: HostValue,
    id_val: HostValue,
    num_val: HostValue,
    temp_val: HostValue,
) -> Result<HostValue> {
    let vf = finite_arg(&num_val, "adjust_moles_temp amount")?;
    let temp = temp_val.get_number().unwrap_or(2.7);
    if vf < 0.0 {
        return Err(eyre::eyre!(
            "Attempted to add a negative gas in adjust_moles_temp."
        ));
    }
    if !vf.is_normal() {
        return Ok(HostValue::null());
    }
    let mut new_mix = Mixture::new();
    new_mix.set_moles(gas_idx_from_value(&id_val)?, vf);
    new_mix.set_temperature(temp);
    with_mix_mut(&src, |mix| {
        mix.merge(&new_mix);
        Ok(HostValue::null())
    })
}

/// Args: (gas_id_1, amount_1, gas_id_2, amount_2, ...). As adjust_moles, but with variadic arguments.
/// @dm-signature (...: /datum/gas_mixture|num) -> null
#[auxmacros::bind_raw_args("/datum/gas_mixture/proc/adjust_multi")]
fn adjust_multi_hook() -> Result<HostValue> {
    if args.len() % 2 == 0 {
        Err(eyre::eyre!(
            "Incorrect arg len for adjust_multi (is even, must be odd to account for src)."
        ))
    } else if let Some((src, rest)) = args.split_first() {
        let adjustments = rest
            .chunks(2)
            .filter_map(|chunk| {
                (chunk.len() == 2)
                    .then(|| {
                        gas_idx_from_value(&chunk[0])
                            .ok()
                            .map(|idx| (idx, chunk[1].get_number().unwrap_or_default()))
                    })
                    .flatten()
            })
            .collect::<Vec<_>>();
        with_mix_mut(src, |mix| {
            mix.adjust_multi(&adjustments);
            Ok(HostValue::null())
        })
    } else {
        Err(eyre::eyre!("Invalid number of args for adjust_multi"))
    }
}

/// Args: (amount). Adds the given amount to each gas.
/// @dm-signature (src_ref: /datum/gas_mixture, num_val: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/add")]
fn add_hook(src: HostValue, num_val: HostValue) -> Result<HostValue> {
    let vf = finite_arg(&num_val, "add amount")?;
    with_mix_mut(&src, |mix| {
        mix.add(vf);
        Ok(HostValue::null())
    })
}

/// Args: (amount). Subtracts the given amount from each gas.
/// @dm-signature (src_ref: /datum/gas_mixture, num_val: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/subtract")]
fn subtract_hook(src: HostValue, num_val: HostValue) -> Result<HostValue> {
    let vf = finite_arg(&num_val, "subtract amount")?;
    with_mix_mut(&src, |mix| {
        mix.add(-vf);
        Ok(HostValue::null())
    })
}

/// Args: (coefficient). Multiplies all gases by this amount.
/// @dm-signature (src_ref: /datum/gas_mixture, num_val: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/multiply")]
fn multiply_hook(src: HostValue, num_val: HostValue) -> Result<HostValue> {
    let vf = finite_arg(&num_val, "multiply coefficient")?;
    if vf < 0.0 {
        return Err(eyre::eyre!("Attempted to multiply a gas mixture by a negative number."));
    }
    with_mix_mut(&src, |mix| {
        mix.multiply(vf);
        Ok(HostValue::null())
    })
}

/// Args: (coefficient). Divides all gases by this amount.
/// @dm-signature (src_ref: /datum/gas_mixture, num_val: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/divide")]
fn divide_hook(src: HostValue, num_val: HostValue) -> Result<HostValue> {
    let divisor = finite_arg(&num_val, "divide coefficient")?;
    if divisor <= 0.0 {
        return Err(eyre::eyre!("Attempted to divide a gas mixture by zero or a negative number."));
    }
    let vf = divisor.recip();
    with_mix_mut(&src, |mix| {
        mix.multiply(vf);
        Ok(HostValue::null())
    })
}

/// Args: (mixture, flag, amount). Takes `amount` from src that have the given `flag` and puts them into the given `mixture`. Returns: 0 if gas didn't have any with that flag, 1 if it did.
/// @dm-signature (src_ref: /datum/gas_mixture, into: /datum/gas_mixture, flag_val: num, amount_val: num) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/__remove_by_flag")]
fn remove_by_flag_hook(
    src: HostValue,
    into: HostValue,
    flag_val: HostValue,
    amount_val: HostValue,
) -> Result<HostValue> {
    let flag = flag_val.get_number().map_or(0, |n: f32| n as u32);
    let amount = finite_arg(&amount_val, "remove_by_flag amount")?;
    with_mixes_mut(&src, &into, |source, sink| {
        let ids = vg_gas::gate::with(|gate| source.iter_moles()
            .filter_map(|(id, _)| gas_has_flag(gate, id, flag).then_some(id))
            .collect::<Vec<_>>());
        let total: f32 = ids.iter().map(|&id| source.get_moles(id)).sum();
        if total <= 0.0 || amount <= 0.0 {
            return Ok(false.into());
        }
        source.transfer_gases_to(amount / total, &ids, sink);
        Ok(true.into())
    })
}

/// Sum the present species matching a flag. The custom-only option keeps
/// species-specific builtin physiology separate from synthetic contaminants.
/// @dm-signature (src_ref: /datum/gas_mixture, flag_val: num, custom_only: num) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/get_by_flag")]
fn get_by_flag_hook(src: HostValue, flag_val: HostValue, custom_only: HostValue) -> Result<HostValue> {
    let flag = crate::arg::whole(&flag_val, "gas flags")?;
    let start = if custom_only.get_number().unwrap_or_default() != 0.0 {gas::GAS_COUNT} else {0};
    with_mix(&src, |mix| {
        let total: f32 = vg_gas::gate::with(|gate| mix.iter_moles()
            .filter(|&(id, _)| id >= start && gas_has_flag(gate, id, flag))
            .map(|(_, amount)| amount).sum());
        Ok(total.into())
    })
}

/// Args: (mixture, ratio, gas_list). Takes gases given by `gas_list` and moves `ratio` amount of those gases from `src` into `mixture`.
/// @dm-signature (src_ref: /datum/gas_mixture, into: /datum/gas_mixture, ratio_v: num, gas_list: list(num)) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/scrub_into")]
fn scrub_into_hook(
    src: HostValue,
    into: HostValue,
    ratio_v: HostValue,
    gas_list: HostValue,
) -> Result<HostValue> {
    let ratio = finite_arg(&ratio_v, "scrub_into ratio")?;
    if !gas_list.is_list() {
        return Err(eyre::eyre!("Non-list gas_list passed to scrub_into!"));
    }
    if crate::arg::whole(&gas_list.builtin_length()?, "gas list length")? == 0 {
        return Ok(false.into());
    }
    let gas_scrub_vec = gas_list
        .held_pairs()?
        .iter()
        .filter_map(|(k, _)| gas_idx_from_value(k).ok())
        .collect::<Vec<_>>();
    with_mixes_mut(&src, &into, |src_gas, dest_gas| {
        src_gas.transfer_gases_to(ratio, &gas_scrub_vec, dest_gas);
        Ok(true.into())
    })
}

/// Marks the mix as immutable, meaning it will never change. This cannot be undone.
/// @dm-signature (src_ref: /datum/gas_mixture) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/mark_immutable")]
fn mark_immutable_hook(src: HostValue) -> Result<HostValue> {
    with_mix_mut(&src, |mix| {
        mix.mark_immutable();
        Ok(HostValue::null())
    })
}

/// Clears the gas mixture my removing all of its gases.
/// @dm-signature (src_ref: /datum/gas_mixture) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/clear")]
fn clear_hook(src: HostValue) -> Result<HostValue> {
    with_mix_mut(&src, |mix| {
        mix.clear();
        Ok(HostValue::null())
    })
}

/// Returns: true if the two mixtures are different enough for processing, false otherwise.
/// @dm-signature (src_ref: /datum/gas_mixture, other: /datum/gas_mixture) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/compare")]
fn compare_hook(src: HostValue, other: HostValue) -> Result<HostValue> {
    with_mixes2(&src, &other, |gas_one, gas_two| {
        Ok((gas_one.temperature_compare(gas_two)
            || gas_one.compare_with(gas_two, MINIMUM_MOLES_DELTA_TO_MOVE))
        .into())
    })
}

/// Args: (heat). Adds a given amount of heat to the mixture, i.e. in joules taking into account capacity.
/// @dm-signature (src_ref: /datum/gas_mixture, temp: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/adjust_heat")]
fn adjust_heat_hook(src: HostValue, temp: HostValue) -> Result<HostValue> {
    with_mix_mut(&src, |mix| {
        mix.adjust_heat(temp.get_number()?);
        Ok(HostValue::null())
    })
}

/// Args: (mixture, amount). Takes the `amount` given and transfers it from `src` to `mixture`.
/// @dm-signature (src_ref: /datum/gas_mixture, other: /datum/gas_mixture, moles: num) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/transfer_to")]
fn transfer_hook(src: HostValue, other: HostValue, moles: HostValue) -> Result<HostValue> {
    with_mixes_mut(&src, &other, |our_mix, other_mix| {
        let amount = finite_arg(&moles, "transfer amount")?;
        if amount <= 0.0 || other_mix.is_immutable() || our_mix.total_moles() <= 0.0 {
            return Ok(false.into());
        }
        let parcel = our_mix.remove(amount);
        other_mix.merge(&parcel);
        Ok((parcel.total_moles() > 0.0).into())
    })
}

/// Args: (src, sink, target_kpa, max_moles, gases_mask). Moves gas from `src` into
/// `sink` until the sink reaches `target_kpa` (an exact ideal-gas solve, with
/// mixing temperature), never more than `max_moles` (`null` or <= 0: no cap)
/// and only the gases in `gases_mask` (a `1 << gas_id` bitset, 0: all).
/// Returns the moles moved. Replaces the DM `gas_pressure_calculate` solvers.
/// @dm-signature (src_ref: /datum/gas_mixture, sink: /datum/gas_mixture, target_kpa: num, max_moles: num, gases_mask: num) -> num
#[auxmacros::bind("/proc/vg_transfer_to_pressure")]
fn transfer_to_pressure(
    src: HostValue,
    sink: HostValue,
    target_kpa: HostValue,
    max_moles: HostValue,
    gases_mask: HostValue,
) -> Result<HostValue> {
    let target = target_kpa.get_number()?;
    let cap = if max_moles.is_null() {
        f32::INFINITY
    } else {
        let m = max_moles.get_number()?;
        if m > 0.0 { m } else { f32::INFINITY }
    };
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let mask = if gases_mask.is_null() { 0 } else { gas_selector(&gases_mask)? };
    with_mixes_mut(&src, &sink, |from, to| {
        let needed = from.moles_to_pressure(to, target, mask, 0.0).min(cap);
        Ok(HostValue::from(
            from.transfer_masked_into(to, mask, needed),
        ))
    })
}

/// Args: (src, sink, target_kpa, gases_mask, sink_volume_mod). Read-only: the moles
/// of `gases_mask` that would bring `sink` (its volume enlarged by
/// `sink_volume_mod` litres, for a networked sink) to `target_kpa`.
/// @dm-signature (src_ref: /datum/gas_mixture, sink: /datum/gas_mixture, target_kpa: num, gases_mask: num, sink_volume_mod: num) -> num
#[auxmacros::bind("/proc/vg_moles_to_pressure")]
fn moles_to_pressure(
    src: HostValue,
    sink: HostValue,
    target_kpa: HostValue,
    gases_mask: HostValue,
    sink_volume_mod: HostValue,
) -> Result<HostValue> {
    let target = target_kpa.get_number()?;
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let mask = if gases_mask.is_null() { 0 } else { gas_selector(&gases_mask)? };
    let vol_mod = sink_volume_mod.get_number().unwrap_or(0.0);
    let (a, b) = (MixRef::of(&src)?, MixRef::of(&sink)?);
    let (from, to) = (mix::load_or_err(a)?, mix::load_or_err(b)?);
    Ok(HostValue::from(
        from.moles_to_pressure(&to, target, mask, vol_mod),
    ))
}

/// Flat operation list, `BATCH_TRANSFER_STRIDE` (5) values each: source handle,
/// source generation, sink handle, sink generation, requested moles. Returns one
/// actual mole count per operation after shared-source clamping; `-1` for an
/// operation naming a handle that is invalid or stale (nothing moved).
/// @dm-signature (operations: list(num)) -> list
#[auxmacros::bind("/proc/auxmos_batch_transfer")]
fn batch_transfer_hook(operations: HostValue) -> Result<HostValue> {
    // `values()` walks the numbered positions directly (handle 0 is valid).
    let values = operations.held_values()?;
    let parsed = values
        .chunks_exact(BATCH_TRANSFER_STRIDE)
        .map(|operation| {
            let source = mix::checked_ref_value(&operation[0], &operation[1]);
            let sink = mix::checked_ref_value(&operation[2], &operation[3]);
            (
                source.ok().zip(sink.ok()),
                operation[4].get_number().unwrap_or(0.0),
            )
        })
        .collect::<Vec<_>>();
    let results = {
        parsed
            .into_iter()
            .map(|(pair, requested)| -> Result<f32> {
                let Some((source, sink)) = pair else {
                    return Ok(-1.0);
                };
                if source == sink || requested <= 0.0 {
                    return Ok(0.0);
                }
                let (Some(src_before), Some(sink_before)) = (mix::load(source), mix::load(sink))
                else {
                    return Ok(0.0);
                };
                let actual = requested.min(src_before.total_moles()).max(0.0);
                if actual > 0.0 {
                    let (mut a, mut b) = (src_before.clone(), sink_before.clone());
                    b.merge(&a.remove(actual));
                    if !mix::store_batch(&[(source, &src_before, &a), (sink, &sink_before, &b)])? {
                        return Ok(0.0);
                    }
                }
                Ok(actual)
            })
            .map(|x| x.map(HostValue::from))
            .collect::<Result<Vec<_>>>()?
    };
    Ok(crate::held::hand_list(&results)?)
}

/// Flat operation list: pipe mixture, environment mixture, exposed pipe
/// volume. Returns one boolean residual per exposed face.
/// @dm-signature (operations: list(/datum/gas_mixture|num)) -> list(num)
#[auxmacros::bind("/proc/auxmos_batch_mingle")]
fn batch_mingle_hook(operations: HostValue) -> Result<HostValue> {
    let values = operations
        .held_pairs()?
        .into_iter()
        .map(|(value, _)| value)
        .collect::<Vec<_>>();
    let parsed = values
        .chunks_exact(3)
        .map(|operation| {
            (
                MixRef::of(&operation[0]).ok(),
                MixRef::of(&operation[1]).ok(),
                operation[2].get_number().unwrap_or(0.0),
            )
        })
        .collect::<Vec<_>>();
    let results = {
        parsed
            .into_iter()
            .map(|(pipe_ref, env_ref, share_volume)| -> Result<bool> {
                let (Some(pipe_ref), Some(env_ref)) = (pipe_ref, env_ref) else {
                    return Ok(false);
                };
                if pipe_ref == env_ref || share_volume <= 0.0 {
                    return Ok(false);
                }
                let (Some(pipe_before), Some(env_before)) =
                    (mix::load(pipe_ref), mix::load(env_ref))
                else {
                    return Ok(false);
                };
                let (mut pipe, mut environment) = (pipe_before.clone(), env_before.clone());
                let pipe_volume = pipe.volume.max(1.0);
                let environment_volume = environment.volume.max(1.0);
                let sample = pipe.remove_ratio((share_volume / pipe_volume).clamp(0.0, 1.0));
                environment.merge(&sample);
                let reclaimed = environment.remove_ratio(
                    (share_volume / (share_volume + environment_volume)).clamp(0.0, 1.0),
                );
                pipe.merge(&reclaimed);
                let pipe_moles = pipe.total_moles();
                let environment_moles = environment.total_moles();
                let pressure_residual =
                    (pipe.return_pressure() - environment.return_pressure()).abs() > 0.1;
                let temperature_residual =
                    (pipe.get_temperature() - environment.get_temperature()).abs() > 0.1;
                let composition_residual = pipe_moles > GAS_MIN_MOLES
                    && environment_moles > GAS_MIN_MOLES
                    && pipe.iter_moles().chain(environment.iter_moles()).any(|(gas, _)| {
                        (pipe.get_moles(gas) / pipe_moles
                            - environment.get_moles(gas) / environment_moles)
                            .abs()
                            > 0.001
                    });
                if !mix::store_batch(&[(pipe_ref, &pipe_before, &pipe), (env_ref, &env_before, &environment)])? {
                    return Ok(true); // keep the exposed face active for a retry
                }
                Ok(pressure_residual || temperature_residual || composition_residual)
            })
            .map(|x| x.map(|residual| HostValue::from(f32::from(u8::from(residual)))))
            .collect::<Result<Vec<_>>>()?
    };
    Ok(crate::held::hand_list(&results)?)
}

/// Args: (mixture, ratio). Transfers `ratio` of `src` to `mixture`.
/// @dm-signature (src_ref: /datum/gas_mixture, other: /datum/gas_mixture, ratio: num) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/transfer_ratio_to")]
fn transfer_ratio_hook(
    src: HostValue,
    other: HostValue,
    ratio: HostValue,
) -> Result<HostValue> {
    with_mixes_mut(&src, &other, |our_mix, other_mix| {
        other_mix.merge(&our_mix.remove_ratio(ratio.get_number()?));
        Ok(HostValue::null())
    })
}

/// Args: (mixture). Makes `src` a copy of `mixture`, with volumes taken into account.
/// @dm-signature (src_ref: /datum/gas_mixture, total: /datum/gas_mixture) -> null
#[auxmacros::bind("/datum/gas_mixture/proc/equalize_with")]
fn equalize_with_hook(src: HostValue, total: HostValue) -> Result<HostValue> {
    with_mixes_mut(&src, &total, |src_gas, total_gas| {
        let vol = src_gas.volume;
        src_gas.copy_from_mutable(total_gas);
        src_gas.multiply(vol / total_gas.volume);
        Ok(HostValue::null())
    })
}

/// Args: (temperature). Returns: how much fuel for fire is in the mixture at the given temperature. If temperature is omitted, just uses current temperature instead.
/// @dm-signature (src_ref: /datum/gas_mixture, temp: num) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/get_fuel_amount")]
fn fuel_amount_hook(src: HostValue, temp: HostValue) -> Result<HostValue> {
    with_mix(&src, |air| {
        Ok(temp
            .get_number()
            .ok()
            .map_or_else(
                || air.get_fuel_amount(),
                |new_temp| {
                    let mut test_air = air.copy_to_mutable();
                    test_air.set_temperature(new_temp);
                    test_air.get_fuel_amount()
                },
            )
            .into())
    })
}

/// Args: (temperature). Returns: how much oxidizer for fire is in the mixture at the given temperature. If temperature is omitted, just uses current temperature instead.
/// @dm-signature (src_ref: /datum/gas_mixture, temp: num) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/get_oxidation_power")]
fn oxidation_power_hook(src: HostValue, temp: HostValue) -> Result<HostValue> {
    with_mix(&src, |air| {
        Ok(temp
            .get_number()
            .ok()
            .map_or_else(
                || air.get_oxidation_power(),
                |new_temp| {
                    let mut test_air = air.clone();
                    test_air.set_temperature(new_temp);
                    test_air.get_oxidation_power()
                },
            )
            .into())
    })
}

/// Args: (list). Takes every gas in the list and makes them all identical, scaled to their respective volumes. The total heat and amount of substance in all of the combined gases is conserved.
/// @dm-signature (gas_list: list(/datum/gas_mixture)) -> null
#[auxmacros::bind("/proc/equalize_all_gases_in_list")]
fn equalize_all_hook(gas_list: HostValue) -> Result<HostValue> {
    let mut refs = gas_list
        .held_pairs()?
        .iter()
        .filter_map(|(value, _)| MixRef::of(value).ok())
        .collect::<Vec<_>>();
    refs.sort_unstable_by_key(|r| r.id());
    refs.dedup();
    {
        let loaded: Vec<(MixRef, Mixture)> = refs
            .iter()
            .filter_map(|&r| Some((r, mix::load(r)?)))
            .collect();
        let mut tot = Mixture::new();
        let mut tot_vol: f64 = 0.0;
        for (_, m) in &loaded {
            tot.merge(m);
            tot_vol += f64::from(m.volume);
        }
        if tot_vol <= 0.0 {
            return Ok(HostValue::null());
        }
        let adjusted: Vec<_> = loaded.iter().map(|(_, before)| {
            let mut after = before.clone();
            after.copy_from_mutable(&tot);
            after.multiply((f64::from(before.volume) / tot_vol) as f32);
            after
        }).collect();
        let changes: Vec<_> = loaded.iter().zip(&adjusted)
            .map(|((owner, before), after)| (*owner, before, after)).collect();
        if !mix::store_batch(&changes)? {
            return Ok(false.into());
        }
    }

    Ok(HostValue::null())
}

/// Returns: the amount of gas mixtures that are attached to a byond gas mixture.
/// @dm-signature () -> num
#[auxmacros::bind("/datum/controller/subsystem/air/proc/get_amt_gas_mixes")]
fn hook_amt_gas_mixes() -> Result<HostValue> {
    Ok((mix::counts().0 as f32).into())
}

/// Returns: the total amount of gas mixtures in the arena, including "free" ones.
/// @dm-signature () -> num
#[auxmacros::bind("/datum/controller/subsystem/air/proc/get_max_gas_mixes")]
fn hook_max_gas_mixes() -> Result<HostValue> {
    Ok((mix::counts().1 as f32).into())
}
/// Returns: true. Parses gas strings like "o2=2500;plasma=5000;TEMP=370" and turns src mixes into the parsed gas mixture, invalid patterns will be ignored
/// @dm-signature (src_ref: /datum/gas_mixture, string: text) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/__auxtools_parse_gas_string")]
fn parse_gas_string(src: HostValue, string: HostValue) -> Result<HostValue> {
    let actual_string = string.get_string()?;

    let (_, vec) = parser::parse_gas_string(&actual_string)
        .map_err(|_| eyre::eyre!(format!("Failed to parse gas string: {actual_string}")))?;

    with_mix_mut(&src, move |air| {
        air.clear();
        for (gas, moles) in vec.iter() {
            if let Ok(idx) = gas_idx_from_string(gas) {
                if (*moles).is_normal() && *moles > 0.0 {
                    air.set_moles(idx, *moles)
                }
            } else if gas.contains("TEMP") {
                let mut checked_temp = *moles;
                if !checked_temp.is_normal() || checked_temp < constants::TCMB {
                    checked_temp = constants::TCMB
                }
                air.set_temperature(checked_temp)
            } else {
                return Err(eyre::eyre!(format!("Unknown gas id: {gas}")));
            }
        }
        Ok(())
    })?;
    Ok(true.into())
}

/// A filter device's entropy-limited power budget
/// (`_atmospherics_helpers.dm`'s `filter_gas()`, `power_budget.rs`'s
/// `filter_transfer` -- ported maths, unchanged). `filtering` is a
/// `1 << gas_id` bitset; `requested`/`available_power` are `null` for
/// `filter_gas()`'s own `null` (uncapped); `efficiency` is
/// `ATMOS_FILTER_EFFICIENCY * material_pump_efficiency()/0.8` (or plain
/// `ATMOS_FILTER_EFFICIENCY`), computed by the caller exactly as before --
/// this bind only replaces the rate-limiting arithmetic, never the actual
/// gas movement (a caller-owned pair of `DeviceFlow` rows does that).
/// Returns `list(total_transfer_moles, filterable_moles,
/// unfilterable_moles, power_draw)`, or `null` when nothing should move.
/// @dm-signature (source: /datum/gas_mixture, sink_filtered: /datum/gas_mixture, sink_clean: /datum/gas_mixture, filtering: num, requested: num, available_power: num, efficiency: num) -> list
#[auxmacros::bind("/proc/vg_filter_transfer")]
fn filter_transfer(
    source: HostValue,
    sink_filtered: HostValue,
    sink_clean: HostValue,
    filtering: HostValue,
    requested: HostValue,
    available_power: HostValue,
    efficiency: HostValue,
) -> Result<HostValue> {
    let (rs, rf, rc) = (
        MixRef::of(&source)?,
        MixRef::of(&sink_filtered)?,
        MixRef::of(&sink_clean)?,
    );
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let filtering = gas_selector(&filtering)?;
    let requested = (!requested.is_null())
        .then(|| requested.get_number())
        .transpose()?;
    let available_power = (!available_power.is_null())
        .then(|| available_power.get_number())
        .transpose()?;
    let efficiency = efficiency.get_number()?;
    let result = (|| {
        let source_mix = mix::load_or_err(rs)?;
        let sink_filtered_mix = mix::load_or_err(rf)?;
        let sink_clean_mix = mix::load_or_err(rc)?;
        Ok::<_, eyre::Report>(power_budget::filter_transfer(
            &source_mix,
            &sink_filtered_mix,
            &sink_clean_mix,
            filtering,
            requested,
            available_power,
            efficiency,
            constants::MINIMUM_MOLES_TO_FILTER,
        ))
    })()?;
    let Some(result) = result else {
        return Ok(HostValue::null());
    };
    Ok(crate::held::hand_list(&[
        HostValue::from(result.total_transfer_moles),
        HostValue::from(result.filterable_moles),
        HostValue::from(result.unfilterable_moles),
        HostValue::from(result.power_draw),
    ])?)
}

/// A mixer device's entropy-limited power budget
/// (`_atmospherics_helpers.dm`'s `mix_gas()`, `power_budget.rs`'s
/// `mix_transfer` -- ported maths, unchanged). `sources` is a DM assoc
/// list, `/datum/gas_mixture` -> mix ratio (every ratio must sum to 1, as
/// `mix_gas()` required); `requested`/`available_power`/`efficiency` as
/// [`filter_transfer`]. Returns `list(total_transfer_moles,
/// power_draw, source_1_moles, source_2_moles, ...)` in `sources`' own
/// iteration order, or `null` when nothing should move.
/// @dm-signature (sources: list(/datum/gas_mixture=num), sink: /datum/gas_mixture, requested: num, available_power: num, efficiency: num) -> list
#[auxmacros::bind("/proc/vg_mix_transfer")]
fn mix_transfer(
    sources: HostValue,
    sink: HostValue,
    requested: HostValue,
    available_power: HostValue,
    efficiency: HostValue,
) -> Result<HostValue> {
    let rsink = MixRef::of(&sink)?;
    let requested = (!requested.is_null())
        .then(|| requested.get_number())
        .transpose()?;
    let available_power = (!available_power.is_null())
        .then(|| available_power.get_number())
        .transpose()?;
    let efficiency = efficiency.get_number()?;
    let refs = sources
        .held_pairs()?
        .iter()
        .map(|(mix, ratio)| Ok((MixRef::of(mix)?, ratio.get_number()?)))
        .collect::<Result<Vec<(MixRef, f32)>>>()?;
    let result = (|| {
        let mixtures = refs
            .iter()
            .map(|&(r, _)| mix::load_or_err(r))
            .collect::<Result<Vec<Mixture>, _>>()?;
        let sink_mix = mix::load_or_err(rsink)?;
        let sources: Vec<power_budget::MixSource<'_>> = mixtures
            .iter()
            .zip(&refs)
            .map(|(mixture, &(_, ratio))| power_budget::MixSource { mixture, ratio })
            .collect();
        Ok::<_, eyre::Report>(power_budget::mix_transfer(
            &sources,
            &sink_mix,
            requested,
            available_power,
            efficiency,
            constants::MINIMUM_MOLES_TO_FILTER,
        ))
    })()?;
    let Some(result) = result else {
        return Ok(HostValue::null());
    };
    let mut flat = vec![
        HostValue::from(result.total_transfer_moles),
        HostValue::from(result.power_draw),
    ];
    flat.extend(result.moles.into_iter().map(HostValue::from));
    Ok(crate::held::hand_list(&flat)?)
}

/// The omni filter's N-way generalization of [`filter_transfer`]
/// (`_atmospherics_helpers.dm`'s `filter_gas_multi()`, `power_budget.rs`'s
/// `filter_transfer_multi` -- ported maths, unchanged): `outputs` is a DM
/// assoc list, `/datum/gas_mixture` -> mask (one entry per configured
/// filter port), instead of a single shared `sink_filtered`. `sink_clean`
/// is the omni filter's required `output` port, catching anything no
/// output's mask matches. Returns `list(total_transfer_moles, power_draw,
/// clean_moles, output_1_moles, output_2_moles, ...)` in `outputs`' own
/// iteration order, or `null` when nothing should move.
/// @dm-signature (source: /datum/gas_mixture, outputs: list(/datum/gas_mixture=num), sink_clean: /datum/gas_mixture, requested: num, available_power: num, efficiency: num) -> list
#[auxmacros::bind("/proc/vg_filter_transfer_multi")]
fn filter_transfer_multi(
    source: HostValue,
    outputs: HostValue,
    sink_clean: HostValue,
    requested: HostValue,
    available_power: HostValue,
    efficiency: HostValue,
) -> Result<HostValue> {
    let rs = MixRef::of(&source)?;
    let rc = MixRef::of(&sink_clean)?;
    let requested = (!requested.is_null())
        .then(|| requested.get_number())
        .transpose()?;
    let available_power = (!available_power.is_null())
        .then(|| available_power.get_number())
        .transpose()?;
    let efficiency = efficiency.get_number()?;
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let refs = outputs
        .held_pairs()?
        .iter()
        .map(|(mix, mask)| Ok((MixRef::of(mix)?, gas_selector(&mask)?)))
        .collect::<Result<Vec<(MixRef, u32)>>>()?;
    let result = (|| {
        let source_mix = mix::load_or_err(rs)?;
        let sink_clean_mix = mix::load_or_err(rc)?;
        let sinks = refs
            .iter()
            .map(|&(r, _)| mix::load_or_err(r))
            .collect::<Result<Vec<Mixture>, _>>()?;
        let outputs: Vec<power_budget::FilterOutput<'_>> = sinks
            .iter()
            .zip(&refs)
            .map(|(sink, &(_, mask))| power_budget::FilterOutput { mask, sink })
            .collect();
        Ok::<_, eyre::Report>(power_budget::filter_transfer_multi(
            &source_mix,
            &outputs,
            &sink_clean_mix,
            requested,
            available_power,
            efficiency,
            constants::MINIMUM_MOLES_TO_FILTER,
        ))
    })()?;
    let Some(result) = result else {
        return Ok(HostValue::null());
    };
    let mut flat = vec![
        HostValue::from(result.total_transfer_moles),
        HostValue::from(result.power_draw),
        HostValue::from(result.clean_moles),
    ];
    flat.extend(result.moles.into_iter().map(HostValue::from));
    Ok(crate::held::hand_list(&flat)?)
}

/// An optional number argument (`null` is `None`).
fn opt_number(v: &HostValue) -> Result<Option<f32>> {
    (!v.is_null())
        .then(|| v.get_number())
        .transpose()
        .map_err(Into::into)
}

/// [`pump`] mode: an active pump that moves the gas.
/// @dm-define VG_PUMP_ACTIVE
#[allow(dead_code)] // a DM define only
pub const PUMP_ACTIVE: i32 = 0;
/// [`pump`] mode: a passive (pressure-equalising) pump that moves the gas.
/// @dm-define VG_PUMP_PASSIVE
pub const PUMP_PASSIVE: i32 = 1;
/// [`pump`] mode: an active pump that only plans; the caller queues the move.
/// @dm-define VG_PUMP_PLAN
pub const PUMP_PLAN: i32 = 2;

/// One gas pump (`pump_gas()` and `pump_gas_passive()`'s whole maths).
/// Args: (source, sink, requested, available_power, efficiency, mode).
/// `requested`/`available_power` are `null` for uncapped; `efficiency` is
/// `ATMOS_PUMP_EFFICIENCY * material_pump_efficiency() / 0.8` (the caller's
/// material hook, applied before the call). `mode`: 0 an active pump that
/// moves the gas, 1 a passive (pressure-equalising) one that moves it, 2 an
/// active pump that only plans (the caller queues the move).
/// Returns `list(moles, power_draw, flow_volume)`, or `null` when nothing
/// should move (`pump_gas()`'s `-1`).
/// @dm-signature (source: /datum/gas_mixture, sink: /datum/gas_mixture, requested: num, available_power: num, efficiency: num, mode: num) -> list(num)
#[auxmacros::bind("/proc/vg_pump")]
fn pump(
    source: HostValue,
    sink: HostValue,
    requested: HostValue,
    available_power: HostValue,
    efficiency: HostValue,
    mode: HostValue,
) -> Result<HostValue> {
    let requested = opt_number(&requested)?;
    let available_power = opt_number(&available_power)?;
    let efficiency = efficiency.get_number()?;
    #[allow(clippy::cast_possible_truncation)]
    let mode = crate::arg::signed(&mode, "mode")?;
    let passive = mode == PUMP_PASSIVE;
    let plan_only = mode == PUMP_PLAN;
    let plan = with_mixes_mut(&source, &sink, |from, to| {
        let plan = power_budget::pump_plan(
            from,
            to,
            requested,
            available_power,
            efficiency,
            constants::MINIMUM_MOLES_TO_PUMP,
            passive,
        );
        if let (Some(p), false) = (plan, plan_only) {
            to.merge(&from.remove(p.moles));
        }
        Ok(plan)
    })?;
    let Some(plan) = plan else {
        return Ok(HostValue::null());
    };
    Ok(crate::held::hand_list(&[
        HostValue::from(plan.moles),
        HostValue::from(plan.power_draw),
        HostValue::from(plan.flow_volume),
    ])?)
}

/// One scrubber pass (`scrub_gas()`'s whole maths and movement): moves the
/// gases of `mask` (`1 << gas_id`) from `source` to `sink`, each in
/// proportion to its share, within `requested` moles and `available_power`.
/// Args: (source, sink, mask, requested, available_power, efficiency).
/// Returns `list(moles, power_draw, flow_volume)`, or `null` when the budget
/// allows nothing (the trace of a nearly-clean mix still moves).
/// @dm-signature (source: /datum/gas_mixture, sink: /datum/gas_mixture, mask: num, requested: num, available_power: num, efficiency: num) -> list(num)
#[auxmacros::bind("/proc/vg_scrub")]
fn scrub(
    source: HostValue,
    sink: HostValue,
    mask: HostValue,
    requested: HostValue,
    available_power: HostValue,
    efficiency: HostValue,
) -> Result<HostValue> {
    let requested = opt_number(&requested)?;
    let available_power = opt_number(&available_power)?;
    let efficiency = efficiency.get_number()?;
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let mask = gas_selector(&mask)?;
    let plan = with_mixes_mut(&source, &sink, |from, to| {
        let (plan, trace) = power_budget::scrub_plan(
            from,
            to,
            mask,
            requested,
            available_power,
            efficiency,
            constants::MINIMUM_MOLES_TO_FILTER,
        );
        for (g, n) in trace {
            from.transfer_gases_to(n / from.get_moles(g), &[g], to);
        }
        if let Some(p) = &plan {
            for &(g, n) in &p.gases {
                from.transfer_gases_to(n / from.get_moles(g), &[g], to);
            }
        }
        Ok(plan)
    })?;
    let Some(plan) = plan else {
        return Ok(HostValue::null());
    };
    Ok(crate::held::hand_list(&[
        HostValue::from(plan.moles),
        HostValue::from(plan.power_draw),
        HostValue::from(plan.flow_volume),
    ])?)
}

/// `calculate_specific_power()`: the power (W/mol) to move one mole of
/// `source`'s mixture into `sink`.
/// @dm-signature (source: /datum/gas_mixture, sink: /datum/gas_mixture) -> num
#[auxmacros::bind("/proc/vg_specific_power")]
fn specific_power(source: HostValue, sink: HostValue) -> Result<HostValue> {
    let (a, b) = (MixRef::of(&source)?, MixRef::of(&sink)?);
    let (from, to) = (mix::load_or_err(a)?, mix::load_or_err(b)?);
    Ok(HostValue::from(power_budget::pump_specific_power(
        &from, &to,
    )))
}

/// A pipe mixture's contact with another thermal body, as the heat domain's [`GasCoupling`] makes it: the
/// conductance that exchanges `conductivity` of the temperature difference in one second between the `share_volume`
/// of `air` in contact and the other body, run through the coupling's own exchange kernel. Returns the joules that
/// left `air` (negative: it gained); `air` is changed by them.
fn pipe_contact(
    air: &mut Mixture,
    share_volume: f32,
    conductivity: f32,
    other_temperature: f32,
    other_capacity: f32,
) -> f32 {
    let total = air.heat_capacity();
    if air.volume <= 0.0 || total <= 0.0 {
        return 0.0;
    }
    let partial = total * (share_volume / air.volume);
    if !(other_capacity > 0.0 && partial > 0.0) {
        return 0.0;
    }
    let coupling = GasCoupling {
        body: 0,
        kind: gas_kind::MIXTURE,
        target: 0,
        conductance: GasCoupling::conductance_for_fraction(
            f64::from(conductivity),
            partial,
            other_capacity,
            1.0,
        ),
        slot: 1,
    };
    let heat = coupling.exchange(
        (air.get_temperature(), partial),
        (other_temperature, other_capacity),
        1.0,
    );
    air.adjust_heat(-heat);
    heat
}

/// Heat exchange between the share of a pipe mixture in contact and another
/// body: `pipeline.temperature_interact()`'s one exchange, the heat domain's
/// `GasCoupling` kernel ([`pipe_contact`]). Args: (air,
/// other_air, share_volume, conductivity, other_temperature, other_capacity).
/// With an `other_air` mixture its temperature and capacity are read (the
/// last two are ignored) and it gains what `air` loses; otherwise the last
/// two describe the other body (a wall's solid). Returns the joules that
/// left `air` (the caller credits a wall's heat cell).
/// @dm-signature (air: /datum/gas_mixture, other_air: /datum/gas_mixture, share_volume: num, conductivity: num, other_temperature: num, other_capacity: num) -> num
#[auxmacros::bind("/proc/vg_thermal_exchange")]
fn thermal_exchange(
    air: HostValue,
    other_air: HostValue,
    share_volume: HostValue,
    conductivity: HostValue,
    other_temperature: HostValue,
    other_capacity: HostValue,
) -> Result<HostValue> {
    let share = share_volume.get_number()?;
    let k = conductivity.get_number()?;
    if other_air.is_null() {
        let (t, c) = (
            other_temperature.get_number()?,
            other_capacity.get_number()?,
        );
        let heat = with_mix_mut(&air, |a| Ok(pipe_contact(a, share, k, t, c)))?;
        return Ok(HostValue::from(heat));
    }
    let heat = with_mixes_mut(&air, &other_air, |a, b| {
        let (t, c) = (b.get_temperature(), b.heat_capacity());
        let heat = pipe_contact(a, share, k, t, c);
        if heat != 0.0 && c > 0.0 {
            b.adjust_heat(heat);
        }
        Ok(heat)
    })?;
    Ok(HostValue::from(heat))
}

fn gas_has_flag(gate: &vg_gas::gate::Gate, id: usize, flag: u32) -> bool {
    gate.gases.get(id).is_some_and(|gas| gas.flags & flag != 0)
}

#[cfg(test)]
mod pipe_contact_tests {
    use super::*;

    fn air(moles: f32, kelvin: f32) -> Mixture {
        let mut m = Mixture::from_vol(2500.0);
        m.set_moles(0, moles);
        m.set_temperature(kelvin);
        m
    }

    #[test]
    fn a_pipe_contact_moves_its_share_of_the_series_difference_and_books_the_heat() {
        let mut a = air(100.0, 400.0);
        let before = a.thermal_energy();
        let other = air(100.0, 300.0);
        let (ta, tb) = (a.get_temperature(), other.get_temperature());
        let (ca, cb) = (a.heat_capacity(), other.heat_capacity());
        let heat = pipe_contact(&mut a, 2500.0, 0.5, tb, cb);
        let series = ca * cb / (ca + cb);
        assert!(
            (heat - 0.5 * (ta - tb) * series).abs() < 1.0,
            "half the difference: {heat}"
        );
        assert!((a.thermal_energy() - (before - heat)).abs() < 1.0);
    }

    #[test]
    fn a_contact_with_nothing_to_exchange_with_moves_nothing() {
        let mut a = air(100.0, 400.0);
        assert_eq!(pipe_contact(&mut a, 2500.0, 0.5, 300.0, 0.0), 0.0);
        assert_eq!(a.get_temperature(), 400.0);
    }
}

#[cfg(test)]
mod levels_tests {
    use super::*;

    /// A row is pressure, temperature, total moles, then the requested gases in the order asked, and matches the single-value getters.
    #[test]
    fn a_levels_row_matches_the_single_reads_and_keeps_the_order_asked() {
        let mut m = Mixture::from_vol(70.0);
        m.set_moles(0, 12.0);
        m.set_moles(1, 3.5);
        m.set_temperature(300.0);
        let mut row = Vec::new();
        levels_row(&m, &[1, 0], &mut row);
        assert_eq!(row.len(), GAS_LEVELS_HEADER + 2);
        assert_eq!(row[0], m.return_pressure());
        assert_eq!(row[1], m.get_temperature());
        assert_eq!(row[2], m.total_moles());
        assert_eq!(row[3], m.get_moles(1));
        assert_eq!(row[4], m.get_moles(0));
        let mut none = Vec::new();
        levels_row(&m, &[], &mut none);
        assert_eq!(none.len(), GAS_LEVELS_HEADER);
    }
}
