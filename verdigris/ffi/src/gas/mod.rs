//! Gas FFI that needs live DM state, not just the pure gas registry
//! (`rust_architecture.md` §2, §8.5's "first gas slice"): reactions stay in
//! DM (`AGENTS.md`), so the live `/datum/gas_reaction` reference for each
//! reaction id is inherently FFI state and belongs here, not as a
//! domain-local `thread_local!` (the domain crate holds no global state --
//! `tools/ci/check_rust_core_consolidation.py`'s `thread_local` category).
//! The rest of vg-gas's ~60-bind mixture API still lives in
//! `verdigris/domains/gas/src/lib.rs` pending its own move here
//! (`rust_architecture.md` §8.5 step 6); this module is the first slice.

mod binds;
#[cfg(feature = "inproc")]
pub(crate) use binds::{SaveLocals as SaveWatches, SavedLocals as SavedWatches};
pub(crate) mod mix;
mod parser;
mod phase;

use std::cell::Cell;

use crate::held::{Held, HeldRead};
use vg_host::prelude::*;
use eyre::{Context, Result, bail, eyre};
use vg_core::field::{FieldConfig, FieldKey, FieldKind, Geom, Side};
use vg_core::grid::{BlockKind, Dir, Face, ZLink};
use vg_core::network::RegionId;
use vg_core::outbox::{Lane, Subscriber, Wake, WatchId};
use vg_core::registry::DomainRegistry;
use vg_core::slot::RawHandle;
use vg_core::watch::Cond;
use vg_core::world::{World, WorldBuilder};
use vg_gas::cell::{GasCell, GasCmd, TurfGas};
use vg_gas::gas;
use vg_gas::gas::constants::CELL_VOLUME;
use vg_gas::gate::{Fire, GasType, Requirement};
use vg_gas::laws::{CellReactionReadyLaw, CellVisualChangeLaw, SpacewindLaw};
use vg_gas::pipes::{PipeGas, Pipes};

use self::mix::{MixRef, with_mix};
use crate::world::with_world;

// --- Pipe region slot compaction ----------------------------------------
//
// A pipe region's DM-facing handle is a compacted slot, not its raw arena
// bits (which can exceed `mix::MixRef::Pipe`'s 21-bit address
// budget) -- the one piece of bookkeeping the old hand-rolled `PipeNet`
// also needed for the same reason, not for revision or idle-skip
// tracking, which `NetworkHost`/`World` already provide generically. This
// lives here (FFI state, alongside the reaction table above and
// `crate::world`'s `WORLD`), not in `crate::pipes`, which only reads
// through [`region_of_slot`] -- `verdigris/ffi/src/pipes.rs`'s own docs.

#[derive(Default)]
#[cfg_attr(feature = "inproc", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct SlotTable {
    slot_of: std::collections::HashMap<u32, u32>,
    raw_of: Vec<Option<u32>>,
    free: Vec<u32>,
    /// Per slot, bumped when the slot is retired: a datum stamped before holds
    /// a stale handle even when the slot is handed to another region.
    generation: Vec<u32>,
}

impl SlotTable {
    pub(crate) fn slot_for(&mut self, raw: u32) -> u32 {
        if let Some(&s) = self.slot_of.get(&raw) {
            return s;
        }
        let s = self.free.pop().unwrap_or_else(|| {
            self.raw_of.push(None);
            self.generation.push(0);
            u32::try_from(self.raw_of.len() - 1).unwrap_or(u32::MAX)
        });
        self.raw_of[s as usize] = Some(raw);
        self.slot_of.insert(raw, s);
        s
    }

    pub(crate) fn retire(&mut self, raw: u32) -> Option<u32> {
        let s = self.slot_of.remove(&raw)?;
        self.raw_of[s as usize] = None;
        self.generation[s as usize] = mix::next_generation(self.generation[s as usize]);
        self.free.push(s);
        Some(s)
    }

    pub(crate) fn generation_of(&self, slot: u32) -> u32 {
        self.generation.get(slot as usize).copied().unwrap_or(0)
    }

    pub(crate) fn raw_slot_of(&self, raw: u32) -> Option<u32> {
        self.slot_of.get(&raw).copied()
    }

    pub(crate) fn raw_of(&self, slot: u32) -> Option<u32> {
        self.raw_of.get(slot as usize).copied().flatten()
    }
}

std::thread_local! {
    /// Region raw handle <-> DM-facing compact slot. See the module docs
    /// above.
    pub(crate) static REGION_SLOTS: std::cell::RefCell<SlotTable> = std::cell::RefCell::default();
}

#[cfg(feature = "inproc")]
checkpoint_locals! {
    REGION_SLOTS: SlotTable,
}

/// The generation of a compacted pipe slot (see [`mix::generation`]).
pub(crate) fn pipe_slot_generation(slot: u32) -> u32 {
    REGION_SLOTS.with(|s| s.borrow().generation_of(slot))
}

/// The pipe region a compacted DM-facing `slot` names, or `None` once it
/// has been retired.
pub(crate) fn region_of_slot(slot: u32) -> Option<RegionId<Pipes>> {
    let raw = REGION_SLOTS.with(|s| s.borrow().raw_of(slot))?;
    RawHandle::from_bits(raw).map(RegionId::from_raw)
}

std::thread_local! {
    /// The DM `/datum/gas_reaction` for each reaction id (the registry,
    /// `vg_gas::gate`, holds only its requirements). Reactions run in DM
    /// (`react_by_id`'s callback), so the live references are FFI state.
    static REACTION_VALUES: std::cell::RefCell<std::collections::HashMap<u64, Held>> =
        std::cell::RefCell::default();
}

/// Reaction callback return bits (`/datum/gas_reaction/proc/react`).
const STOP_REACTIONS: u32 = 0b10;

/// Runs a reaction by id, calling back into the live `/datum/gas_reaction`
/// cached by [`load_reactions`].
///
/// # Errors
/// If the reaction itself has a runtime, or `id` names no cached reaction.
fn react_by_id(id: u64, src: HostValue, holder: HostValue) -> Result<HostValue> {
    REACTION_VALUES.with_borrow(|r| {
        let reaction = r
            .get(&id)
            .ok_or_else(|| eyre!("Reaction with invalid id"))?;
        reaction
            .held_call_id(byond_string!("react"), &[src, holder])
            .map(Held::leak) // the reply goes straight back to DM, which owns it from here
            .wrap_err("calling byond side react in react_by_id")
    })
}

/// Reads DM's `SSair.gas_reactions` into the registry, highest priority
/// first, caching each live reaction reference for [`react_by_id`].
fn load_reactions() -> Result<()> {
    let gas_reactions = HostValue::new_global_ref()
        .held_var_id(byond_string!("SSair"))
        .wrap_err("load_reactions: couldn't read global SSair")?
        .held_var_id(byond_string!("gas_reactions"))
        .wrap_err("load_reactions: SSair has no gas_reactions var")?;
    let mut table: Vec<(f32, Requirement)> = Vec::new();
    for reaction in gas_reactions
        .held_list()
        .wrap_err("load_reactions: SSair.gas_reactions is not a list")?
    {
        let priority = reaction
            .read_number_id(byond_string!("priority"))
            .map_err(|_| eyre!("Reaction priority must be a number!"))?;
        let string_id = reaction
            .read_string_id(byond_string!("id"))
            .map_err(|_| eyre!("Reaction id must be a string!"))?;
        let id = {
            use std::hash::{Hash, Hasher};
            let mut state = rustc_hash::FxHasher::default();
            string_id.as_bytes().hash(&mut state);
            state.finish()
        };
        let Some(reqs) = reaction
            .held_var_id(byond_string!("min_requirements"))
            .ok()
            .filter(|v| v.is_list())
        else {
            return Err(eyre!(
                "Reaction {string_id} doesn't have a gas requirements list!"
            ));
        };
        let read = |key: &str| reqs.held_index(key).ok().and_then(|v| v.get_number().ok());
        let gases = (0..gas::GAS_COUNT)
            .filter_map(|i| {
                Some((
                    i,
                    reqs.held_index(gas::gas_path(i)?)
                        .and_then(|v| v.get_number())
                        .ok()?,
                ))
            })
            .collect();
        if table.iter().any(|(p, _)| *p == priority) {
            let sender = auxcallback::byond_callback_sender();
            drop(sender.try_send(Box::new(move || {
                Err(eyre!(
                    "Duplicate reaction priority {priority}, this reaction will be ignored!"
                ))
            })));
            continue;
        }
        REACTION_VALUES.with_borrow_mut(|r| r.insert(id, reaction));
        table.push((
            priority,
            Requirement {
                id,
                min_temp: read("TEMP"),
                max_temp: read("MAX_TEMP"),
                min_energy: read("ENER"),
                min_fire: read("FIRE_REAGENTS"),
                gases,
            },
        ));
    }
    table.sort_by(|a, b| b.0.total_cmp(&a.0));
    // The legacy reaction table can be absent on a registry refresh. In
    // that case leave the active SSair rules and phase program intact.
    if !table.is_empty() {
        vg_gas::gate::install_reactions(table.into_iter().map(|(_, r)| r).collect());
    }
    Ok(())
}

/// Installs the gas registry (`vg_gas::gate`) from DM's per-gas rows, one
/// per gas id in order: `list(specific_heat, molar_mass, moles_visible, flags)`
/// (`build_auxmos_gas_registry()`), then loads the reactions. Ids and paths
/// are Rust's own (`gas/ids.rs`); DM only supplies the data it declares.
/// @dm-signature (rows: list(list(text|num))) -> num
#[auxmacros::bind("/proc/auxtools_atmos_init")]
fn hook_init(rows: HostValue) -> Result<HostValue> {
    let rows = rows.held_list()?;
    if rows.len() != gas::GAS_COUNT {
        bail!(
            "gas registry needs one row per gas id ({} of {})",
            rows.len(),
            gas::GAS_COUNT
        );
    }
    let mut gases = Vec::with_capacity(gas::GAS_COUNT);
    for (idx, row) in rows.iter().enumerate() {
        let path = vg_gas::gas::ids::GAS_PATHS[idx];
        let values = row
            .held_list()
            .map_err(|_| eyre!("{path} has no registry row"))?;
        let number = |i: usize| values.get(i).and_then(|v| v.get_number().ok());
        let specific_heat = number(0).ok_or_else(|| eyre!("{path}: no specific heat"))?;
        if specific_heat != vg_gas::cell::SPECIFIC_HEATS[idx] {
            bail!(
                "{path} has specific_heat {specific_heat} in DM but {} in verdigris cell.rs SPECIFIC_HEATS",
                vg_gas::cell::SPECIFIC_HEATS[idx]
            );
        }
        gases.push(GasType {
            id: path.into(),
            flags: values.get(3).filter(|v| !v.is_null())
                .map(|v| crate::arg::whole(v, "gas flags")).transpose()?.unwrap_or(0),
            molar_mass: number(1).unwrap_or_default(),
            visible: number(2),
            fire: Fire::None,
        });
    }
    vg_gas::gate::install_gases(gases);
    load_reactions()?;
    Ok(true.into())
}

/// The key is a stable chemical identifier. Localized names stay in DM.
/// @dm-signature (key: text, specific_heat: num, molar_mass: num, flags: num, visible: num) -> num
#[auxmacros::bind("/proc/register_gas_substance")]
fn register_gas_substance(
    key: HostValue,
    specific_heat: HostValue,
    molar_mass: HostValue,
    flags: HostValue,
    visible: HostValue,
) -> Result<HostValue> {
    let id = key.get_string()?;
    let heat = crate::arg::finite(&specific_heat, "specific heat")?;
    let mass = crate::arg::finite(&molar_mass, "molar mass")?;
    if id.is_empty() || heat <= 0.0 || mass <= 0.0 {
        bail!("A gas requires a stable key, positive heat capacity and molar mass");
    }
    let threshold = if visible.is_null() {
        None
    } else {
        let amount = crate::arg::finite(&visible, "visible moles")?;
        if amount <= 0.0 {
            bail!("Visible moles must be positive");
        }
        Some(amount)
    };
    let gas = GasType {
        id: id.into(),
        flags: crate::arg::whole(&flags, "gas flags")?,
        molar_mass: mass,
        visible: threshold,
        fire: Fire::None,
    };
    let index = vg_gas::gate::register_substance(gas, heat).map_err(|e| eyre!(e))?;
    Ok(HostValue::from(index as f32))
}

/// Selector handles above the 24 built-in bits are even and exactly representable by DM.
/// @dm-signature (ids: list(num), exclude: num, include_flags: num) -> num
#[auxmacros::bind("/proc/register_gas_filter")]
fn register_gas_filter(ids: HostValue, exclude: HostValue, include_flags: HostValue) -> Result<HostValue> {
    let ids = ids.held_list()?.iter()
        .map(|value| gas::gas_idx_from_value(value.get_number()?))
        .collect::<Result<Vec<_>>>()?;
    let mask = vg_gas::gate::register_filter_with_flags(ids, exclude.get_number()? != 0.0, crate::arg::whole(&include_flags, "gas flags")?)
        .map_err(|e| eyre!(e))?;
    Ok(HostValue::from(mask as f32))
}

/// For updating reaction informations for auxmos, only call this when it is changed.
/// @dm-signature () -> num
#[auxmacros::bind("/datum/controller/subsystem/air/proc/auxtools_update_reactions")]
fn update_reactions() -> Result<HostValue> {
    load_reactions()?;
    Ok(true.into())
}

/// Args: (holder). Runs all reactions on this gas mixture. Holder is used by the reactions, and can be any arbitrary datum or null.
/// @dm-signature (src_ref: /datum/gas_mixture, holder: /atom) -> num
#[auxmacros::bind("/datum/gas_mixture/proc/react")]
fn react_hook(src: HostValue, holder: HostValue) -> Result<HostValue> {
    let mut ret = 0;
    for reaction in with_mix(&src, |mix| Ok(mix.all_reactable()))? {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            ret |= react_by_id(reaction, src, holder)?
                .get_number()
                .unwrap_or_default() as u32;
        }
        if ret & STOP_REACTIONS != 0 {
            break;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    Ok((ret as f32).into())
}

/// The turf a gas field cell index names. `GasEvent`s carry a bare cell
/// index (the typed-event wire is plain numbers only); `on_gas_cell_*`
/// handlers call this once to resolve it.
/// @dm-signature (cell: num) -> /turf
#[auxmacros::bind("/proc/vg_turf_of")]
fn turf_of(cell: HostValue) -> Result<HostValue> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let c = crate::arg::whole(&cell, "cell")?;
    Ok(HostValue::new_ref(HostType::Turf, c))
}

// --- Turf gas: the `TurfGas` field on the shared World ----------------------
//
// Every turf's gas is one cell of the `TurfGas` field (`rust_architecture.md`
// §8.5 step 6), on the world's one grid; its air-block masks are the grid's
// `BlockKind::Air` layer and its z links the grid's. The gas laws turn
// the field's state into typed events (`GasEvent`), which reach DM through
// the frame outbox (NOTICE records) like every other domain's.

/// Seconds of gas simulated per frame (`SSvg`'s `wait`, the world's `dt`).
const FRAME_DT: f32 = 0.5;
/// Sub-step cap per frame.
const MAX_SUBSTEPS: u32 = 16;

/// Every face a mask can block (`NORTH|SOUTH|EAST|WEST|UP|DOWN`).
/// @dm-define AIR_BLOCK_ALL
pub const AIR_BLOCK_ALL: u8 = 63;

/// Mask argument meaning "keep the mask Rust already has for this turf"
/// (any negative mask does).
/// @dm-define AIR_BLOCK_KEEP
#[allow(dead_code)] // read by DM only, through the generated define
pub const AIR_BLOCK_KEEP: i32 = -1;

/// Registration flag DM passes for a simulated turf.
/// @dm-define SIMULATION_ANY
#[allow(dead_code)] // read by DM only, through the generated define
pub const DM_SIMULATION_ANY: u8 = 3;

thread_local! {
    static TURF: Cell<Option<FieldKey<TurfGas>>> = const { Cell::new(None) };
}

/// Registers turf gas: the field, its watches and its laws
/// (`crate::world::register`).
pub(crate) fn register(b: &mut WorldBuilder) -> FieldKey<TurfGas> {
    let key = b.add_field::<TurfGas>(FieldConfig {
        dt: FRAME_DT,
        max_substeps: MAX_SUBSTEPS,
    });
    b.watch_field(key);
    let _ = b.add_law::<CellReactionReadyLaw>();
    let _ = b.add_law::<CellVisualChangeLaw>();
    let _ = b.add_law::<SpacewindLaw>();
    key
}

/// Keeps the field key and installs the gas bridges once the world is built
/// (`crate::world::build`): a rebuilt world starts with no gas watches; the
/// main-owned mixtures belong to their DM datums and survive it
/// ([`mix::reset_watches`]).
pub(crate) fn install(key: FieldKey<TurfGas>) {
    TURF.with(|t| t.set(Some(key)));
    mix::reset_watches();
    crate::sense::reset();
}

pub(crate) fn turf_key() -> Result<FieldKey<TurfGas>> {
    TURF.with(Cell::get)
        .ok_or_else(|| eyre!("turf gas field not installed"))
}

fn geom_of(w: &World, key: FieldKey<TurfGas>, cell: u32) -> Geom {
    w.sim()
        .port_ref(key.geometry)
        .read(cell)
        .unwrap_or_default()
}

/// A turf cell's gas and geometry as DM sees them now.
pub(crate) fn turf_read(w: &World, key: FieldKey<TurfGas>, cell: u32) -> Option<(GasCell, Geom)> {
    let g = w.sim().port_ref(key.geometry).read(cell)?;
    Some((w.read_cell(key, cell)?, g))
}

/// Submits a command to a turf's gas cell. Space and immutable air (a reservoir with no planet atmosphere) are never
/// changed: a `Delta` for one is dropped here, where the geometry is known, and the cell stays the default vacuum value.
/// Returns whether the command was submitted.
pub(crate) fn submit_turf(w: &mut World, key: FieldKey<TurfGas>, cell: u32, cmd: GasCmd) -> bool {
    if let GasCmd::Delta(_) = cmd {
        if let Some((value, geom)) = turf_read(w, key, cell) {
            if value.immutable_in(&geom) {
                return false;
            }
        }
    }
    w.submit_cell(key, cell, cmd).is_ok()
}

/// Whether `cell` is inside the grid.
fn contains(w: &World, cell: u32) -> bool {
    w.grid()
        .is_ok_and(|g| cell < g.dims().layer_len() * g.dims().max_z())
}

/// The neighbour across `face` if air crosses it: both cells in the field,
/// neither blocking the shared face, and the levels linked for a vertical
/// face.
fn open(w: &World, key: FieldKey<TurfGas>, cell: u32, face: Face) -> Option<u32> {
    if !geom_of(w, key, cell).is_node() {
        return None;
    }
    let nb = w.grid().ok()?.open_neighbor(BlockKind::Air, cell, face)?;
    geom_of(w, key, nb).is_node().then_some(nb)
}

fn open_neighbors(w: &World, key: FieldKey<TurfGas>, cell: u32) -> Vec<u32> {
    Face::ALL
        .into_iter()
        .filter_map(|f| open(w, key, cell, f))
        .collect()
}

fn set_mask(w: &mut World, cell: u32, mask: Option<u8>) {
    if let Some(m) = mask {
        let _ = w.edit_grid(|g| g.set_blocked(BlockKind::Air, cell, Dir(m & AIR_BLOCK_ALL)));
    }
}

/// Puts `value` into `cell` with its geometry (`reservoir`: space and
/// planets) and air-block mask (`None`: keep the current one).
pub(crate) fn register_cell(
    w: &mut World,
    key: FieldKey<TurfGas>,
    cell: u32,
    mut value: GasCell,
    volume: f32,
    reservoir: bool,
    mask: Option<u8>,
) {
    let volume = if volume > 0.0 { volume } else { CELL_VOLUME };
    value.refresh_in(volume);
    let geom = Geom {
        capacity: volume,
        blocked: Dir::NONE,
        reservoir,
    };
    // Inside a bulk bind the rows go straight to the live stores (crate::bulk).
    let (value, geom) = match BULK.with_borrow_mut(|b| match b.as_mut() {
        Some(bulk) => {
            bulk.cells.push(cell, value);
            bulk.geometry.push(cell, geom);
            None
        }
        None => Some((value, geom)),
    }) {
        Some(rows) => rows,
        None => {
            set_mask(w, cell, mask);
            return;
        }
    };
    let _ = w.sim_mut().port(key.cells).put(cell, value);
    if geom_of(w, key, cell) != geom {
        let _ = w.sim_mut().port(key.geometry).put(cell, geom);
    }
    set_mask(w, cell, mask);
}

/// Drops a cell from the field (it became a wall, or its turf went away).
fn unregister_cell(w: &mut World, key: FieldKey<TurfGas>, cell: u32) {
    if geom_of(w, key, cell) != Geom::default() {
        let _ = w.sim_mut().port(key.geometry).put(cell, Geom::default());
    }
    if w.read_cell(key, cell) != Some(GasCell::default()) {
        let _ = w.sim_mut().port(key.cells).put(cell, GasCell::default());
    }
}

/// A turf cell's gas as a pipe device's side (`crate::pipes`' vents and
/// scrubbers): its gas and volume.
pub(crate) fn turf_device_probe(w: &World, cell: u32) -> Option<(PipeGas, f64)> {
    let (c, g) = turf_read(w, turf_key().ok()?, cell)?;
    let volume = if g.capacity > 0.0 {
        g.capacity
    } else {
        CELL_VOLUME
    };
    let mix = mix::mixture_of_cell(&c, volume, c.immutable_in(&g));
    Some((
        PipeGas::from_amounts(&mix::amounts_of(&mix), mix.get_temperature()),
        f64::from(volume),
    ))
}

/// Everything [`turf_device_probe`] reads of a turf, unconverted: equal stamps mean equal probes, so a device whose last
/// step left both its sides as they were can tell they are unchanged without building the mixture.
#[derive(Clone, PartialEq)]
#[cfg_attr(feature = "inproc", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct TurfStamp {
    cell: u32,
    gas: GasCell,
    capacity: f32,
}

impl TurfStamp {
    /// The turf cell.
    pub(crate) const fn cell(&self) -> u32 {
        self.cell
    }
}

/// The [`TurfStamp`] of turf `cell` (`None` where [`turf_device_probe`] has nothing).
pub(crate) fn turf_device_stamp(w: &World, cell: u32) -> Option<TurfStamp> {
    let (gas, geom) = turf_read(w, turf_key().ok()?, cell)?;
    Some(TurfStamp {
        cell,
        gas,
        capacity: geom.capacity,
    })
}

/// Applies a device step's result to turf `cell`: the difference from what
/// [`turf_device_probe`] read, as one command.
pub(crate) fn turf_device_apply(w: &mut World, cell: u32, before: &PipeGas, after: &PipeGas) {
    let Ok(key) = turf_key() else { return };
    let mut delta = after.amounts();
    let old = before.amounts();
    for (id, moles) in old.moles.entries() {
        delta.moles[id] -= moles;
    }
    delta.energy -= old.energy;
    if delta.energy != 0.0 || delta.moles.entries().next().is_some() {
        submit_turf(w, key, cell, GasCmd::Delta(delta));
    }
}

/// Numbers per level in [`set_z_link_table`]'s list.
pub const Z_LINK_STRIDE: usize = 6;

/// DM's flat z-link table (`Z_LINK_STRIDE` numbers per level, level 1
/// first: the 1-based level above or 0, its x and y shift, the 1-based level
/// below or 0, its x and y shift) as zero-based [`ZLink`]s per level.
/// Validated whole: a level outside the table, a shift that is not a whole
/// number or a list whose length is not a multiple of the stride is refused.
///
/// # Errors
/// A malformed table (nothing is changed).
pub fn z_link_table_of(values: &[f32]) -> Result<Vec<(Option<ZLink>, Option<ZLink>)>> {
    if values.len() % Z_LINK_STRIDE != 0 {
        bail!("z links must be flat records of {Z_LINK_STRIDE} numbers ({} given)", values.len());
    }
    let levels = values.len() / Z_LINK_STRIDE;
    let link = |level: f32, dx: f32, dy: f32| -> Result<Option<ZLink>> {
        let level = crate::arg::whole_of(level, "z link level")?;
        if level == 0 {
            return Ok(None);
        }
        if level as usize > levels {
            bail!("z link to level {level} past the table's {levels} level(s)");
        }
        Ok(Some(ZLink {
            level: level - 1,
            dx: crate::arg::signed_of(dx, "z link dx")?,
            dy: crate::arg::signed_of(dy, "z link dy")?,
        }))
    };
    values
        .chunks_exact(Z_LINK_STRIDE)
        .map(|r| Ok((link(r[0], r[1], r[2])?, link(r[3], r[4], r[5])?)))
        .collect()
}

/// Args: (links). The vertical links of every z-level, flat, six numbers a
/// level from level 1: the level `UP` leads to (0: none) and the x, y shift
/// of the cell there, then the same for `DOWN`
/// (`SSmapping.deck_above()`/`deck_below()` and their shifts,
/// `doc/rewrite/proposals/continuous_space.md` step 4: a deck need not be the
/// next level and its origin need not coincide). Vertical faces open only
/// between linked levels, each onto its shifted cell. A malformed table
/// changes nothing (an error).
/// @dm-signature (links: list(num)) -> null
#[auxmacros::bind("/datum/controller/subsystem/air/proc/auxmos_set_z_link_table")]
fn set_z_link_table(links: HostValue) -> Result<HostValue> {
    let values = if links.is_list() {
        crate::arg::numbers(&links)?
    } else {
        Vec::new()
    };
    let table = z_link_table_of(&values)?;
    with_world(|w| {
        w.edit_grid(|g| {
            for (z, (up, down)) in (0u32..).zip(table) {
                g.set_z_link_shifted(z, up, down);
            }
        })
        .map_err(|e| eyre!("{e}"))
    })?;
    Ok(HostValue::null())
}

fn is_set(value: std::result::Result<f32, vg_host::HostError>) -> bool {
    value.is_ok_and(|n| n != 0.0)
}

fn mask_from_value(mask: &HostValue) -> Option<u8> {
    mask.get_number()
        .ok()
        .filter(|&m| m >= 0.0)
        .map(|m| (m as u8) & AIR_BLOCK_ALL)
}

/// Registers (flag >= 0) or removes (flag < 0) a turf's gas.
///
/// A turf's own `air` datum moves into its field cell (the datum's handle
/// becomes the cell's). Space's shared immutable vacuum stays a main-owned
/// mixture; its cells are reservoirs. Planet turfs are reservoirs that
/// relax back to their atmosphere when DM disturbs them.
fn register_turf(src: HostValue, flag: i32, mask: Option<u8>) -> Result<()> {
    let cell = src.get_ref()?;
    let key = turf_key()?;
    if !with_world(|w| Ok(contains(w, cell)))? {
        return Ok(());
    }
    let unregister = || {
        // The cell has no owner now: every datum stamped for it goes stale. The
        // turf's own datum is re-stamped, so the turf can register again; a turf
        // whose datum names this cell with an old stamp (a replaced turf's
        // leftover) may not unregister the new owner's cell.
        let air = src
            .held_var_id(byond_string!("_air"))
            .ok()
            .filter(|a| !a.is_null());
        let named = air
            .as_ref()
            .and_then(|a| MixRef::of_unchecked(a).ok())
            .filter(|(r, _)| *r == MixRef::Turf(cell));
        if let (Some(a), Some((r, held))) = (&air, named) {
            mix::check_generation(r, held).map_err(|stale| stale.report(a))?;
        }
        mix::bump_turf_generation(cell);
        if let Some(mut a) = air.filter(|_| named.is_some()) {
            MixRef::Turf(cell).store(&mut a.raw())?;
        }
        with_world(|w| {
            unregister_cell(w, key, cell);
            Ok(())
        })
    };
    if flag < 0 || is_set(src.read_number_id(byond_string!("blocks_air"))) {
        return unregister();
    }
    let Ok(mut air) = src.held_var_id(byond_string!("_air")) else {
        return Ok(());
    };
    if air.is_null() {
        // No datum yet (made on first read, turf_air()): the cell starts from the turf's air template, which stays DM's.
        return register_from_template(src, cell, key, mask);
    }
    let planet = is_set(src.read_number_id(byond_string!("planetary_atmos")));
    let planet_key = || {
        src.read_string_id(byond_string!("initial_gas_mix"))
            .unwrap_or_default()
    };
    let r = MixRef::of(&air)?;
    if r == MixRef::Turf(cell) {
        // Already this turf's cell: the mask and the planet flag can change.
        return with_world(|w| {
            let (value, geom) = turf_read(w, key, cell).unwrap_or_default();
            if planet != (value.planet > 0) {
                let mut value = value;
                value.planet = if planet {
                    vg_gas::planet::planet_id(&planet_key(), value.clone())
                } else {
                    0
                };
                register_cell(w, key, cell, value, CELL_VOLUME, planet, mask);
            } else if geom.is_node() {
                set_mask(w, cell, mask);
            } else {
                register_cell(w, key, cell, value, CELL_VOLUME, geom.reservoir, mask);
            }
            Ok(())
        });
    }
    let Some(mix) = mix::load(r) else {
        bail!("turf air has no gas mixture ({r:?})");
    };
    // A new owner for the cell: the datum of the turf it replaced is stale.
    mix::bump_turf_generation(cell);
    let mut value = mix::cell_of_mixture(&mix);
    if mix.is_immutable() || is_set(src.read_number_id(byond_string!("immutable_atmos"))) {
        // Shared vacuum: the datum stays main-owned.
        return with_world(|w| {
            register_cell(w, key, cell, value, mix.volume, true, mask);
            Ok(())
        });
    }
    if planet {
        value.planet = vg_gas::planet::planet_id(&planet_key(), value.clone());
    }
    with_world(|w| {
        register_cell(w, key, cell, value, mix.volume, planet, mask);
        Ok(())
    })?;
    if let MixRef::Main(slot) = r {
        mix::free_into_turf(slot);
    }
    MixRef::Turf(cell).store(&mut air.raw())?;
    Ok(())
}

thread_local! {
    /// The air templates already asked for, by (turf type, initial_gas_mix string id, initial_temperature bits): a lazily
    /// aired turf costs one DM call per distinct template, not one per turf.
    static AIR_TEMPLATES: std::cell::RefCell<std::collections::HashMap<(u32, u32, u32), Held>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The mixture a turf without an air datum starts its cell from: `turf.air_template()`, cached per template key.
#[cfg(feature = "inproc")]
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Roots {
    reactions: std::collections::BTreeMap<u64, HostValue>,
    templates: std::collections::BTreeMap<(u32, u32, u32), HostValue>,
}

#[cfg(feature = "inproc")]
impl Roots {
    pub(crate) fn save() -> Self {
        Self {
            reactions: REACTION_VALUES.with_borrow(|t| t.iter().map(|(&k,v)| (k,v.raw())).collect()),
            templates: AIR_TEMPLATES.with_borrow(|t| t.iter().map(|(&k,v)| (k,v.raw())).collect()),
        }
    }

    pub(crate) fn install(self) {
        REACTION_VALUES.set(self.reactions.into_iter().map(|(k,v)| (k,Held::adopt(v))).collect());
        AIR_TEMPLATES.set(self.templates.into_iter().map(|(k,v)| (k,Held::adopt(v))).collect());
    }
}

fn air_template(src: &HostValue) -> Result<HostValue> {
    let type_id = src
        .held_var_id(byond_string!("type"))
        .map(|t| vg_host::raw_ref(&t))
        .unwrap_or(0);
    let gas = src
        .held_var_id(byond_string!("initial_gas_mix"))
        .and_then(|g| g.get_strid())
        .unwrap_or(0);
    let temperature = src
        .read_number_id(byond_string!("initial_temperature"))
        .unwrap_or(0.0)
        .to_bits();
    let k = (type_id, gas, temperature);
    if let Some(t) = AIR_TEMPLATES.with_borrow(|m| m.get(&k).map(Held::raw)) {
        return Ok(t);
    }
    let template = src.held_call_id(byond_string!("air_template"), &[])?;
    if template.is_null() {
        return Ok(template.leak()); // null owns nothing
    }
    // The cache keeps the one reference per template for the life of the round: it is the owner, the callers borrow.
    let borrowed = template.raw();
    AIR_TEMPLATES.with_borrow_mut(|m| m.insert(k, template));
    Ok(borrowed)
}

/// Registers a turf that has no air datum: its cell takes the template's gas. The template is DM's (shared by every
/// turf of its kind), so nothing is moved or stamped; the turf's own datum, when something reads it, is bound to the
/// cell then (`hook_bind_turf_air`).
fn register_from_template(
    src: HostValue,
    cell: u32,
    key: FieldKey<TurfGas>,
    mask: Option<u8>,
) -> Result<()> {
    let template = air_template(&src)?;
    if template.is_null() {
        return Ok(());
    }
    let r = MixRef::of(&template)?;
    let Some(mix) = mix::load(r) else {
        bail!("turf air template has no gas mixture ({r:?})");
    };
    mix::bump_turf_generation(cell);
    let mut value = mix::cell_of_mixture(&mix);
    let immutable =
        mix.is_immutable() || is_set(src.read_number_id(byond_string!("immutable_atmos")));
    let planet = is_set(src.read_number_id(byond_string!("planetary_atmos")));
    if planet && !immutable {
        let gas = src
            .read_string_id(byond_string!("initial_gas_mix"))
            .unwrap_or_default();
        value.planet = vg_gas::planet::planet_id(&gas, value.clone());
    }
    with_world(|w| {
        register_cell(w, key, cell, value, mix.volume, immutable || planet, mask);
        Ok(())
    })
}

/// Binds a turf's newly made air datum to the turf's field cell (DM's turf_air(), on the first read after the turf
/// registered): the datum's own arena slot is freed and the datum becomes a handle to the cell. Args: (turf, datum).
/// Returns: TRUE when bound, FALSE when the turf has no cell (not registered yet: the datum keeps its own gas, and
/// registration moves it into the cell as before).
/// @dm-signature (turf: /turf, datum: /datum/gas_mixture) -> num
#[auxmacros::bind("/proc/_air_bind_turf_air")]
fn hook_bind_turf_air(turf: HostValue, datum: HostValue) -> Result<HostValue> {
    let cell = turf.get_ref()?;
    let key = turf_key()?;
    let geom = with_world(|w| Ok(turf_read(w, key, cell).map(|(_, g)| g)))?;
    let Some(geom) = geom.filter(Geom::is_node) else {
        return Ok(false.into());
    };
    // A reservoir cell (space, immutable or planetary air) under a turf that holds its own air belongs to the turf this one replaced: a map
    // load puts its turfs over a level's registered space without unregistering it (load_new_z() onto a level increment_max_z() registered
    // whole). Bound to it, the turf's new datum would lose its gas and every write to it would be dropped as to vacuum. Refused here, the datum
    // keeps its own gas and the turf's registration (update_air_ref()) moves it into the cell with the turf's own kind.
    let own_reservoir = is_set(turf.read_number_id(byond_string!("immutable_atmos")))
        || is_set(turf.read_number_id(byond_string!("planetary_atmos")));
    if geom.reservoir && !own_reservoir {
        return Ok(false.into());
    }
    let mut datum = datum;
    if let Ok(MixRef::Main(slot)) = MixRef::of(&datum) {
        mix::free(slot);
    }
    MixRef::Turf(cell).store(&mut datum)?;
    Ok(true.into())
}

/// Args: (flag, mask). Registers (flag >= 0) or removes (flag < 0) this
/// turf's gas and publishes its air-block mask (`AIR_BLOCK_KEEP` keeps the
/// current one). Reads blocks_air, air, immutable_atmos, planetary_atmos and
/// initial_gas_mix.
/// @dm-signature (src_ref: /turf, flag: num, mask: num) -> null
#[auxmacros::bind("/turf/proc/update_air_ref")]
fn hook_register_turf(src: HostValue, flag: HostValue, mask: HostValue) -> Result<HostValue> {
    register_turf(
        src,
        crate::arg::signed(&flag, "flag")?,
        mask_from_value(&mask),
    )?;
    Ok(HostValue::null())
}

/// Bulk registration for round start and map loads. Args: (turfs, flag),
/// where `turfs` is an assoc list of turf -> air-block mask.
/// @dm-signature (list: list(/turf=num), flag: num) -> null
#[auxmacros::bind("/proc/_auxmos_register_turfs_bulk")]
fn hook_register_turfs_bulk(list: HostValue, flag: HostValue) -> Result<HostValue> {
    let flag = crate::arg::signed(&flag, "flag")?;
    let rows = list.held_pairs()?;
    with_bulk(|| {
        for (turf, mask) in &rows {
            register_turf(**turf, flag, mask_from_value(mask))?;
        }
        Ok(())
    })?;
    Ok(HostValue::null())
}

/// The `can_atmos_pass` values (`ATMOS_PASS_*`, code/defines/content/atmospherics_linda/atmos_core.dm).
const ATMOS_PASS_NO: f32 = 0.0;
const ATMOS_PASS_PROC: f32 = -1.0;
const ATMOS_PASS_DENSITY: f32 = -2.0;
/// The DOWN face bit of an air-block mask (BYOND's DOWN direction).
const FACE_DOWN: u8 = 32;

/// One turf's round-start row: its air cell, its air-block mask, its solid-heat cell.
struct BootTurf {
    turf: HostValue,
    cell: u32,
    mask: u8,
    heat_kind: i32,
    capacity: f32,
    conductivity: f32,
    temperature: f32,
    has_air: bool,
}

/// Reads one turf's round-start row, or `None` when it carries no air (`init_air` off, not an open turf, or an airless
/// non-blocking tile). The air-block mask is what `/turf/open/air_block_mask()` computes, except for the faces that an
/// object asking its own `can_atmos_pass()` blocks: `asks` is set and DM adds those.
fn boot_turf(turf: HostValue, asks: &mut bool) -> Option<BootTurf> {
    if !is_set(turf.read_number_id(byond_string!("init_air"))) {
        return None;
    }
    // Only the presence of `_air` is read: a turf with no datum yet registers from its air template (register_from_template).
    let has_air_var = turf.held_var_id(byond_string!("_air")).is_ok(); // only open turfs carry `_air`
    if !has_air_var {
        return None;
    }
    let blocks = is_set(turf.read_number_id(byond_string!("blocks_air")));
    let mut mask = 0u8;
    if blocks {
        mask = AIR_BLOCK_ALL;
    } else {
        // Air crosses a z-boundary only through a hole: a turf's floor (its DOWN face) is open only when the turf is
        // openspace (`air_z_open`); its UP face is the floor of the turf above, which that turf blocks.
        if !is_set(turf.read_number_id(byond_string!("air_z_open"))) {
            mask |= FACE_DOWN;
        }
        // Every element read out of the contents list is a persistent reference the `Held` releases on drop (a
        // map-placed lattice kept one reference a `new` one did not).
        if let Ok(contents_list) = turf.held_var_id(byond_string!("contents")) {
            let contents = contents_list.held_list().unwrap_or_default();
            for thing in &contents {
                if mask != AIR_BLOCK_ALL && thing.get_type() == HostType::Obj as u8 {
                    // Destroyed but not yet collected: it no longer seals anything.
                    let destroyed = thing
                        .held_var_id(byond_string!("gc_destroyed"))
                        .is_ok_and(|g| !g.is_null());
                    if !destroyed {
                        let pass = thing
                            .read_number_id(byond_string!("can_atmos_pass"))
                            .unwrap_or(1.0);
                        if pass == ATMOS_PASS_NO
                            || (pass == ATMOS_PASS_DENSITY
                                && is_set(thing.read_number_id(byond_string!("density"))))
                        {
                            mask = AIR_BLOCK_ALL;
                        } else if pass == ATMOS_PASS_PROC {
                            *asks = true;
                        }
                    }
                }
            }
        }
    }
    let immutable = is_set(turf.read_number_id(byond_string!("immutable_atmos")));
    let heat_kind = if is_set(turf.read_number_id(byond_string!("heat_space_cell"))) {
        crate::heat::HEAT_CELL_SPACE
    } else if immutable {
        crate::heat::HEAT_CELL_PLANET
    } else {
        crate::heat::HEAT_CELL_SOLID
    };
    Some(BootTurf {
        cell: turf.get_ref().ok()?,
        turf,
        mask,
        heat_kind,
        capacity: turf
            .read_number_id(byond_string!("heat_capacity"))
            .unwrap_or(1.0),
        conductivity: turf
            .read_number_id(byond_string!("thermal_conductivity"))
            .unwrap_or(0.05),
        temperature: turf
            .read_number_id(byond_string!("initial_temperature"))
            .unwrap_or(293.15),
        has_air: !blocks,
    })
}

/// Round-start turf air and heat for the whole map in one call: every turf's air cell, air-block mask (with the z rule)
/// and solid-heat cell, read and registered here instead of a DM loop calling three procs per turf. Args: (max_x,
/// max_y, max_z). Returns the turfs holding an object that decides air passage in a proc (`ATMOS_PASS_PROC`: windows,
/// doors, firedoors): DM asks those objects and republishes their masks. byondapi reads are main-thread only, so the
/// reads are serial; each field's cells are written in one bulk pass.
/// @dm-signature (max_x: num, max_y: num, max_z: num) -> num
#[auxmacros::bind("/proc/_air_register_world_turfs")]
fn hook_register_world_turfs(
    max_x: HostValue,
    max_y: HostValue,
    max_z: HostValue,
) -> Result<HostValue> {
    let count = crate::arg::whole(&max_x, "max_x")?
        .checked_mul(crate::arg::whole(&max_y, "max_y")?)
        .and_then(|n| n.checked_mul(crate::arg::whole(&max_z, "max_z").ok()?))
        .ok_or_else(|| eyre!("world turf count overflows"))?;
    register_turf_ids(0..count)
}

/// Registers one z-level's turfs in one call, as `hook_register_world_turfs` does for the map: a level made after the
/// atmos core started (`/world/proc/increment_max_z()`), whose turfs skip their own registration while it is made. Args:
/// (z, max_x, max_y). Returns the turfs DM must ask for air passage.
/// @dm-signature (z: num, max_x: num, max_y: num) -> num
#[auxmacros::bind("/proc/_air_register_level_turfs")]
fn hook_register_level_turfs(
    z: HostValue,
    max_x: HostValue,
    max_y: HostValue,
) -> Result<HostValue> {
    let (z, level) = (
        crate::arg::whole(&z, "z")?,
        crate::arg::whole(&max_x, "max_x")?
            .checked_mul(crate::arg::whole(&max_y, "max_y")?)
            .ok_or_else(|| eyre!("level turf count overflows"))?,
    );
    register_turf_ids(level * (z.max(1) - 1)..level * z.max(1))
}

/// Registers a contiguous group of complete rows on a newly allocated,
/// disconnected vacuum level, before maploaded atom initialization.
/// @dm-signature (z: num, max_x: num, max_y: num, first_row: num, count: num) -> list
#[auxmacros::bind("/proc/_air_register_vacuum_rows")]
fn hook_register_vacuum_rows(
    z: HostValue,
    max_x: HostValue,
    max_y: HostValue,
    first_row: HostValue,
    count: HostValue,
) -> Result<HostValue> {
    let z = crate::arg::whole(&z, "z")?;
    let width = crate::arg::whole(&max_x, "max_x")?;
    let height = crate::arg::whole(&max_y, "max_y")?;
    let first = crate::arg::whole(&first_row, "first_row")?;
    let count = crate::arg::whole(&count, "count")?;
    if z == 0 || width == 0 || first == 0 || first > height || count == 0 || count > height - first + 1 {
        bail!("invalid vacuum row range");
    }
    let plane = width.checked_mul(height).ok_or_else(|| eyre!("vacuum area overflow"))?;
    let top = plane.checked_mul(z).ok_or_else(|| eyre!("vacuum turf index overflow"))?;
    let start = top - plane + (first - 1) * width;
    register_turf_ids(start..start + count * width)
}

/// One turf made after the map loaded, as [`register_turf_ids`] does a level's: its air cell, air-block mask (the z rule from
/// `air_z_open`) and solid-heat cell, read and registered in one call instead of the DM chain (`update_air_ref()`,
/// `air_block_mask()`, `zAirOut()`/`zAirIn()`, `update_heat_cell()`, `thermal_properties()`). Returns 1 when registered, 0 when
/// an object on it decides air passage in a proc (DM registers it the long way), -1 when it carries no air.
/// @dm-signature (turf: /turf) -> num
#[auxmacros::bind("/proc/_air_register_one_turf")]
fn hook_register_one_turf(turf: HostValue) -> Result<HostValue> {
    let mut asks = false;
    let Some(row) = boot_turf(turf, &mut asks) else {
        return Ok((-1.0f32).into());
    };
    if asks && row.mask != AIR_BLOCK_ALL {
        return Ok(0.0f32.into());
    }
    register_turf(row.turf, i32::from(DM_SIMULATION_ANY), Some(row.mask))?;
    crate::heat::set_turf(
        crate::heat::field()?,
        row.cell,
        row.heat_kind,
        row.capacity,
        row.conductivity,
        vg_heat::consts::DEFAULT_EMISSIVITY,
        row.temperature,
        row.has_air,
    )?;
    Ok(1.0f32.into())
}

/// Registers the turfs with these ref ids (air cell, mask, solid-heat cell) and returns the ones DM must ask for air passage.
fn register_turf_ids(ids: std::ops::Range<u32>) -> Result<HostValue> {
    // Keep the snapshot, gas and heat passes separate. Flushing a bulk
    // writer between chunks would expose an incomplete adjacency graph.
    const CHUNK: usize = 2048;
    let mut rows = Vec::new();
    let mut asking = Vec::new();
    for (index, id) in ids.enumerate() {
        #[cfg(feature = "inproc")]
        if index != 0 && index % CHUNK == 0 {
            vg_host::materialized_chunk()?;
        }
        #[cfg(not(feature = "inproc"))]
        let _ = index;
        let turf = HostValue::new_ref(HostType::Turf, id);
        let mut asks = false;
        if let Some(row) = boot_turf(turf, &mut asks) {
            if asks && row.mask != AIR_BLOCK_ALL {
                asking.push(row.turf);
            }
            rows.push(row);
        }
    }
    with_bulk(|| {
        for chunk in rows.chunks(CHUNK) {
            #[cfg(feature = "inproc")]
            vg_host::materialized_chunk()?;
            for row in chunk {
                register_turf(row.turf, i32::from(DM_SIMULATION_ANY), Some(row.mask))?;
            }
        }
        Ok(())
    })?;
    let field = crate::heat::field()?;
    crate::heat::with_bulk(field, || {
        for chunk in rows.chunks(CHUNK) {
            #[cfg(feature = "inproc")]
            vg_host::materialized_chunk()?;
            for row in chunk {
                crate::heat::set_turf(
                    field,
                    row.cell,
                    row.heat_kind,
                    row.capacity,
                    row.conductivity,
                    vg_heat::consts::DEFAULT_EMISSIVITY,
                    row.temperature,
                    row.has_air,
                )?;
            }
        }
        Ok(())
    })?;
    Ok(crate::held::hand_list(&asking)?)
}

/// Turf gas rows buffered by a bulk bind ([`with_bulk`]).
pub(crate) struct Bulk {
    cells: crate::bulk::Direct<TurfGas>,
    geometry: crate::bulk::Direct<vg_core::field::Geometry<TurfGas>>,
}

thread_local! {
    static BULK: std::cell::RefCell<Option<Bulk>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with [`register_cell`] buffering into [`Bulk`], then writes the
/// rows into the live stores in one pass (Phase 4b: no per-cell command and
/// overlay copy of a whole map load). The rows are written even when `f`
/// fails part-way, as the per-cell path would have queued them.
pub(crate) fn with_bulk<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    let key = turf_key()?;
    BULK.with_borrow_mut(|b| {
        *b = Some(Bulk {
            cells: crate::bulk::Direct::new(key.cells),
            geometry: crate::bulk::Direct::new(key.geometry),
        });
    });
    let result = f();
    if let Some(bulk) = BULK.with_borrow_mut(Option::take) {
        with_world(|w| {
            bulk.cells.flush(w);
            bulk.geometry.flush(w);
            Ok(())
        })?;
    }
    result
}

/// This turf's gas revision (bumped whenever its gas changes).
/// @dm-signature (src_ref: /turf) -> num
#[auxmacros::bind("/turf/proc/air_revision")]
fn hook_air_revision(src: HostValue) -> Result<HostValue> {
    let cell = src.get_ref()?;
    let rev = with_world(|w| Ok(turf_read(w, turf_key()?, cell).map_or(0, |(c, _)| c.revision())))?;
    #[allow(clippy::cast_precision_loss)]
    Ok(((rev & 0x00FF_FFFF) as f32).into())
}

/// A new list of turfs, owned: the caller hands it to DM with `leak()` or writes it into another list and lets it drop.
fn turf_list(cells: Vec<u32>) -> Result<Held> {
    let items = cells
        .into_iter()
        .map(|c| HostValue::new_ref(HostType::Turf, c))
        .collect::<Vec<_>>();
    let list = Held::new_list()?;
    list.write_list(&items)?;
    Ok(list)
}

/// Returns: the turfs this turf shares air with (face neighbours only).
/// @dm-signature (turf: /turf) -> list
#[auxmacros::bind("/proc/atmos_adjacent_turfs")]
fn atmos_adjacent_turfs(turf: HostValue) -> Result<HostValue> {
    let cell = turf.get_ref()?;
    Ok(turf_list(with_world(|w| Ok(open_neighbors(w, turf_key()?, cell)))?)?.leak())
}

/// Batched form of `atmos_adjacent_turfs`: a list of lists, one per turf.
/// @dm-signature (turfs: list(/turf)) -> list
#[auxmacros::bind("/proc/atmos_adjacent_turfs_bulk")]
fn atmos_adjacent_turfs_bulk(turfs: HostValue) -> Result<HostValue> {
    let cells = turfs
        .held_list()?
        .iter()
        .map(HostValue::get_ref)
        .collect::<Result<Vec<_>, _>>()?;
    let lists = with_world(|w| {
        let key = turf_key()?;
        Ok(cells
            .iter()
            .map(|&c| open_neighbors(w, key, c))
            .collect::<Vec<_>>())
    })?;
    let inner = lists
        .into_iter()
        .map(turf_list)
        .collect::<Result<Vec<_>>>()?;
    // The outer list takes its own reference to each inner list; ours are released when `inner` drops.
    let out = inner.iter().map(Held::raw).collect::<Vec<_>>();
    Ok(crate::held::hand_list(&out)?)
}

/// Returns: the direction bits (NORTH..DOWN) across which this turf shares air.
/// @dm-signature (turf: /turf) -> num
#[auxmacros::bind("/proc/atmos_open_dirs")]
fn atmos_open_dirs(turf: HostValue) -> Result<HostValue> {
    let cell = turf.get_ref()?;
    let bits = with_world(|w| {
        let key = turf_key()?;
        Ok(Face::ALL
            .into_iter()
            .filter(|&f| open(w, key, cell, f).is_some())
            .fold(0u8, |acc, f| acc | f.bit()))
    })?;
    Ok(f32::from(bits).into())
}

/// Diagnostic: list(registered, mask, z-level links, zero-based z, reservoir: the cell holds immutable or planetary air).
/// @dm-signature (turf: /turf) -> list
#[auxmacros::bind("/proc/atmos_cell_info")]
fn atmos_cell_info(turf: HostValue) -> Result<HostValue> {
    let cell = turf.get_ref()?;
    let info = with_world(|w| {
        let key = turf_key()?;
        let grid = w.grid().map_err(|e| eyre!("{e}"))?;
        let links = [Face::Up, Face::Down]
            .into_iter()
            .filter(|&f| grid.neighbor(cell, f).is_some())
            .fold(0u8, |acc, f| acc | f.bit());
        #[allow(clippy::cast_precision_loss)]
        Ok([
            f32::from(u8::from(geom_of(w, key, cell).is_node())),
            f32::from(grid.blocked(BlockKind::Air, cell).0),
            f32::from(links),
            (cell / grid.dims().layer_len()) as f32,
            f32::from(u8::from(geom_of(w, key, cell).reservoir)),
        ])
    })?;
    crate::world::list(info)
}

/// Returns: whether two turfs are face neighbours that share air.
/// @dm-signature (first: /turf, second: /turf) -> num
#[auxmacros::bind("/proc/atmos_turfs_share")]
fn atmos_turfs_share(first: HostValue, second: HostValue) -> Result<HostValue> {
    let (a, b) = (first.get_ref()?, second.get_ref()?);
    let shares = with_world(|w| {
        let key = turf_key()?;
        Ok(Face::ALL.into_iter().any(|f| open(w, key, a, f) == Some(b)))
    })?;
    Ok(shares.into())
}

/// Diagnostic invariant for shuttle and atmos tests: the turf's air datum
/// names its field cell (or the shared vacuum), and the cell is in the field.
/// @dm-signature (src_ref: /turf) -> num
#[auxmacros::bind("/proc/_auxmos_topology_matches")]
fn topology_matches(src: HostValue) -> Result<HostValue> {
    let cell = src.get_ref()?;
    let r = src
        .held_var_id(byond_string!("_air"))
        .ok()
        .filter(|a| !a.is_null())
        .and_then(|a| MixRef::of(&a).ok());
    let matches = with_world(|w| {
        let Some((value, geom)) = turf_read(w, turf_key()?, cell) else {
            return Ok(false);
        };
        Ok(
            (r.is_none() || r == Some(MixRef::Turf(cell)) || value.immutable_in(&geom))
                && geom.is_node(),
        )
    })?;
    Ok(matches.into())
}

fn side(cell: &GasCell, g: Geom) -> Side<'_, GasCell> {
    Side {
        cell,
        capacity: g.capacity,
        inv_capacity: g.inv_capacity(),
        reservoir: g.reservoir,
        share: 1.0 / 6.0,
    }
}

/// Diagnostic: whether the turf's gas is still moving (some open edge is
/// not settled).
/// @dm-signature (src_ref: /turf) -> num
#[auxmacros::bind("/turf/proc/auxmos_is_atmos_active")]
fn turf_active_hook(src: HostValue) -> Result<HostValue> {
    let cell = src.get_ref()?;
    let active = with_world(|w| {
        let key = turf_key()?;
        let Some((a, ga)) = turf_read(w, key, cell) else {
            return Ok(false);
        };
        if !ga.is_node() || ga.reservoir {
            return Ok(false);
        }
        // Holding air next to vacuum is not settled until it is gone.
        Ok(open_neighbors(w, key, cell).into_iter().any(|nb| {
            turf_read(w, key, nb)
                .is_some_and(|(b, gb)| !TurfGas::settled(side(&a, ga), side(&b, gb)))
        }))
    })?;
    Ok(active.into())
}

/// `list(frames, 0, 0, 0, 0, 0, 0, 0, last frame µs, command backlog,
/// overlay entries, view age, frames skipped, removal shortfall (mol), 0, 0,
/// 0, 0, 0)`: the world's frame metrics in the layout SSair's stat panel,
/// the profiler and the benchmarks read (the zeros were the old gas-only
/// driver's own counters).
/// @dm-signature () -> list
#[auxmacros::bind("/proc/gas_stats")]
fn gas_stats() -> Result<HostValue> {
    let v = with_world(|w| {
        let key = turf_key()?;
        let m = w.sim().metrics();
        let shortfall = w.sim().port_ref(key.cells).pinned().shortfall_total();
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        Ok([
            w.frame() as f32,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            m.last_frame.as_secs_f32() * 1e6,
            m.command_backlog as f32,
            m.overlay_entries as f32,
            m.view_age_ticks as f32,
            m.dispatches_skipped as f32,
            shortfall as f32,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ])
    })?;
    crate::world::list(v)
}

/// `list(main mixtures live, main slots, 0, 0, 0, world frames, pending
/// callbacks, 0, 0, 0)` for SSair's stat panel and the benchmarks.
/// @dm-health returns list
/// @dm-signature () -> list
#[auxmacros::bind("/datum/controller/subsystem/air/proc/auxmos_diagnostics")]
fn auxmos_diagnostics() -> Result<HostValue> {
    let (live, slots) = mix::counts();
    let frames = with_world(|w| Ok(w.frame()))?;
    #[allow(clippy::cast_precision_loss)]
    crate::world::list([
        live as f32,
        slots as f32,
        0.0,
        0.0,
        0.0,
        frames as f32,
        auxcallback::pending_callbacks() as f32,
        0.0,
        0.0,
        0.0,
    ])
}

// --- Gas handles as a reactor watch domain -----------------------------------

/// Gas as a reactor domain: `om_world_on_change` / `om_world_when` on gas handles
/// ([`mix::watch`]).
pub(crate) struct GasDomain;

impl DomainRegistry for GasDomain {
    fn channels(&self) -> Vec<vg_core::channel::ChannelInfo> {
        vg_core::channel::channel_infos::<TurfGas>()
    }

    fn watch(
        &mut self,
        sub: Subscriber,
        lane: Lane,
        cond: &Cond,
    ) -> std::result::Result<(u8, WatchId), String> {
        mix::watch(sub, lane, cond).map_err(|e| e.to_string())
    }

    fn unwatch(&mut self, port: u8, id: WatchId) {
        mix::unwatch(port, id);
    }

    fn add_entry(
        &mut self,
        port: u8,
        id: WatchId,
        entry: vg_core::watch::SetEntry,
    ) -> std::result::Result<(), String> {
        mix::add_entry(port, id, entry).map_err(|e| e.to_string())
    }

    fn remove_entry(&mut self, port: u8, id: WatchId, payload: u32) {
        mix::remove_entry(port, id, payload);
    }

    fn take_wakes(&mut self, out: &mut Vec<Wake>) {
        mix::reactor_wakes(out);
    }
}
