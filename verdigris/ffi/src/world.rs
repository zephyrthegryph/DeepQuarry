//! The DLL's one [`World`] (`rust_architecture.md` §4.3, §5) and the generic
//! component binds.
//!
//! There are no per-component binds. DM's generated wrappers
//! (`tools/build/lib/verdigris_bindings.ts`) call these few procs with the
//! kind code (`domain << 8 | kind`) and field ids `#[vg::component]`
//! assigned:
//!
//! | Bind | Does |
//! |---|---|
//! | `vg_component_bind(entity, code, init)` | attach a component (creating the entity when `entity` is 0), `init` = `[field, value, ...]`; returns the entity |
//! | `vg_component_detach(entity, code)` | detach one component |
//! | `vg_component_has(entity, code)` | whether it is attached |
//! | `vg_component_get(entity, code, field, index)` | one number |
//! | `vg_component_get_many(entity, code, fields)` | a list, one number per field id (query groups) |
//! | `vg_component_set(entity, code, field, index, value)` | a validated write (`index` < 0: whole field) |
//! | `vg_component_adjust(entity, code, field, index, delta)` | take reconciliation on a conserved field; returns the shortfall |
//! | `vg_frame(elapsed, budget)` | the one driver (see [`crate::frame`]) |
//! | `vg_world_violations()` | conservation violations since the last call, as text |
//! | `vg_world_laws()` | per-law activity statistics, as text |
//!
//! Watches on component rows go through the scheduler's generic watch binds
//! with the kind's registry id (`VG_WORLD_KIND_BASE | code`) and entity
//! handles as cells.
//!
//! **The registration list.** [`register`] is where every domain's
//! declarations are added to the builder. A domain crate exposes its
//! components, kinds and laws; this list is the only place that names them
//! all.

use std::cell::RefCell;
use std::collections::HashSet;

use crate::arg::{num, whole};
use crate::held::{HeldList, HeldRead};
use vg_host::prelude::*;
use eyre::{Result, bail, eyre};
use vg_core::component::FieldId;
use vg_core::conservation::Tolerance;
use vg_core::entity::{ComponentRef, EntityId, WORLD_DOMAIN};
use vg_core::grid::GridDims;
use vg_core::outbox::{Lane, Subscriber, Wake, WatchId};
use vg_core::registry::{DomainRegistry, world_kind_domain};
use vg_core::units::Seconds;
use vg_core::watch::Cond;
use vg_core::world::{KindId, World, WorldBuilder, WorldConfig};

use crate::{entity, registry};

thread_local! {
    /// Set by [`shutdown`]: the world is gone until [`revive`] (the next `world/New()`).
    static SHUT_DOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static WORLD: RefCell<Option<World>> = const { RefCell::new(None) };
    /// The grid size the next (re)build uses ([`configure_world`]).
    static PENDING_DIMS: std::cell::Cell<GridDims> = std::cell::Cell::new(GridDims::new(2, 2, 2).expect("2x2x2 fits"));
}

/// The grid dims to build with next.
fn pending_dims() -> GridDims {
    PENDING_DIMS.with(std::cell::Cell::get)
}

/// Rebuilds the world for a `max_x` x `max_y` x `max_z` map, as
/// [`configure_world`] does at boot (tests drive a boot without BYOND).
#[cfg(test)]
pub(crate) fn configure_for_test(max_x: u32, max_y: u32, max_z: u32) -> Result<()> {
    let dims = GridDims::new(max_x, max_y, z_capacity(max_z))
        .ok_or_else(|| eyre!("grid does not fit a u32 index"))?;
    PENDING_DIMS.with(|d| d.set(dims));
    reset()
}

/// Headroom for z-levels created at run time (expeditions): the grid is
/// sized once, and cells past it are ignored.
fn z_capacity(max_z: u32) -> u32 {
    max_z.saturating_mul(2).max(256).max(max_z + 1)
}

/// Every domain's declarations (see the module docs).
/// The field keys `register` hands back for the FFI modules to keep.
struct Fields {
    heat: vg_core::field::FieldKey<vg_heat::SolidHeat>,
    turf_gas: vg_core::field::FieldKey<vg_gas::cell::TurfGas>,
}

fn register(b: &mut WorldBuilder) -> Fields {
    b.add_global(
        vg_core::component::Ownership::Main,
        crate::propagate::RadiationLayer::default(),
    );
    b.add_component::<crate::sched::Probe>();
    // The device components are stamped: the staging's settle cache keys a device on its row's write stamp, so a setting
    // changed while the device is at rest wakes it.
    b.add_stamped_component::<vg_gas::kind::pump::Pump>();
    b.add_stamped_component::<vg_gas::kind::devices::VolumePump>();
    b.add_stamped_component::<vg_gas::kind::devices::PassiveGate>();
    b.add_stamped_component::<vg_gas::kind::devices::DpVentPump>();
    b.add_stamped_component::<vg_gas::kind::devices::VentPump>();
    b.add_stamped_component::<vg_gas::kind::devices::Scrubber>();
    b.add_stamped_component::<vg_gas::kind::devices::OutletInjector>();
    b.conserve("gas_moles", Tolerance::default());
    // Pipe device flows/valves (the coordinator-approved redesign
    // alongside the gas cutover, `rust_architecture.md` §8.5 step 6):
    // declarative rows replacing DeviceParams's packed `kind, p0..p3` wire
    // form. Registered here (additive; nothing reads or writes them yet --
    // that's `ffi/src/pipes.rs`'s own device stepping, still on the old
    // encoding pending the DM-side device file rewrite).
    b.add_stamped_component::<vg_gas::kind::device::DeviceFlow>();
    b.add_stamped_component::<vg_gas::kind::device::DeviceValve>();

    // Heat (`rust_architecture.md` §6, §8.5, step 4): the turf solid field
    // plus HeatBody/its coupling components and laws. `crate::heat` is the
    // only heat FFI besides the generic `vg_component_*`/`vg_world_*` ones
    // (turf topology, and watches -- see that module's docs).
    let _grid = b.add_grid(pending_dims());
    let heat_field = crate::heat::register(b);
    let turf_gas = crate::gas::register(b);
    // Heat against turf gas: couplings across the two domains' fields.
    let _ = b.add_law::<vg_heat::laws::SolidGasExchange<vg_gas::cell::TurfGas>>();
    let _ = b.add_law::<vg_heat::laws::BodyGasExchange<vg_gas::cell::TurfGas>>();

    // Power (`rust_architecture.md` §6, §8.5): `Cables`, its components and
    // laws. A SMES's output/input terminals are their own entities, each on
    // its own region; `crate::power`'s topology binds are the only power
    // FFI besides the generic `vg_component_*`/`vg_world_*` ones.
    use vg_core::component::Ownership;
    use vg_power::components::{Apc, Producer, Smes, SmesInputTerminal};
    use vg_power::kind::Cables;
    use vg_power::laws::{
        ApcTick, PowerReset, PowerSettle, ProducerCredit, SmesFlowReset, SmesInputApply,
        SmesInputPlan, SmesOutputApply, SmesOutputPlan,
    };
    b.add_component::<Producer>();
    b.add_component::<Apc>();
    b.add_component::<Smes>();
    b.add_component::<SmesInputTerminal>();
    b.add_network::<Cables>(Ownership::Main);
    b.conserve("power_apc_charge", Tolerance::default());
    b.conserve("power_smes_charge", Tolerance::default());
    let _ = b.add_law::<PowerReset>();
    let _ = b.add_law::<ProducerCredit>().after::<PowerReset>();
    let _ = b.add_law::<SmesOutputPlan>().after::<PowerReset>();
    let _ = b.add_law::<SmesInputPlan>().after::<PowerReset>();
    let _ = b
        .add_law::<ApcTick>()
        .after::<ProducerCredit>()
        .after::<SmesOutputPlan>();
    let _ = b.add_law::<PowerSettle>().after::<ApcTick>();
    let _ = b.add_law::<SmesFlowReset>().after::<PowerReset>();
    let _ = b
        .add_law::<SmesOutputApply>()
        .after::<PowerSettle>()
        .after::<SmesFlowReset>();
    let _ = b
        .add_law::<SmesInputApply>()
        .after::<PowerSettle>()
        .after::<SmesFlowReset>();

    let _ = b
        .add_law::<vg_power::laws::SmesReport>()
        .after::<SmesOutputApply>()
        .after::<SmesInputApply>();

    // Pipes (`rust_architecture.md` §6, §8.5, step 5): a main-owned network,
    // its region payloads pooled gas (`vg_gas::pipes::PipeGas`). The devices
    // are one law, `PipeDeviceStep`, on the pacer's period (0.5 s): their jobs
    // are staged before each step and written back after it
    // (`crate::pipes::stage_devices` / `apply_devices`).
    b.add_network::<vg_gas::pipes::Pipes>(Ownership::Main);
    b.add_global(Ownership::Main, vg_gas::laws::DeviceJobs::default());
    let _ = b.add_law::<vg_gas::laws::PipeDeviceStep>();
    b.conserve_network::<vg_gas::pipes::Pipes>();
    b.conserve("pipe_moles", Tolerance::default());
    b.conserve("pipe_energy", Tolerance::default());

    Fields {
        heat: heat_field,
        turf_gas,
    }
}

fn build() -> Result<World> {
    // dt matches `SSvg`'s own `wait` (`code/controllers/subsystems/vg.dm`):
    // gas needs the whole shared World paced at its own real-time cadence
    // (turf venting/decompression), and `vg_world_tick()` is the only
    // driver -- rather than add a second, gas-only tick caller, `SSvg`'s
    // `wait` moved from 10 seconds to 0.5, and this `dt` moved with it
    // (`rust_architecture.md` §8.5 step 6).
    let mut b = WorldBuilder::new(WorldConfig {
        dt: vg_core::units::Seconds(f64::from(crate::frame::PIPE_DEVICE_PERIOD)),
        ..WorldConfig::default()
    });
    let fields = register(&mut b);
    let world = b.build().map_err(|e| eyre!("world build: {e}"))?;
    crate::heat::install_field(fields.heat);
    crate::gas::install(fields.turf_gas);
    registry::register_domain(
        u32::try_from(WORLD_DOMAIN).unwrap_or(7),
        Box::new(WorldEntities),
    );
    for (kind, schema) in world.schemas() {
        let code =
            vg_core::world::kind_code(vg_core::component::domain_id(schema.domain), schema.kind);
        registry::register_domain(world_kind_domain(code), Box::new(WorldKind { kind }));
    }
    // The turf solid's cells as a watch port (heat watches use the same
    // generic watch binds as every other watchable).
    registry::register_domain(
        world_kind_domain(crate::heat::HEAT_CELLS),
        Box::new(crate::heat::HeatCells),
    );
    // Gas handles (turf cells, main and pipe mixtures) as a watch port.
    registry::register_domain(
        world_kind_domain(crate::sched::GAS_HANDLES),
        Box::new(crate::gas::GasDomain),
    );
    Ok(world)
}

/// Rebuilds the world from scratch (`verdigris_init`/`verdigris_cleanup`):
/// no entity, row or watch survives.
///
/// # Errors
/// If a registered law is inconsistent (a build error is a code bug).
pub fn reset() -> Result<()> {
    let world = build()?;
    crate::section_view::refuse_write(&WORLD).with_borrow_mut(|w| *w = Some(world));
    // The services that were waiting on the old world's connections went with it.
    UNSETTLED.with_borrow_mut(std::collections::BTreeMap::clear);
    crate::power::reset_delivery();
    crate::corners::reset(); // the corner layer's lights and samples belong to the world that went
    Ok(())
}

/// Update the active simulation only. A standalone flight world has no
/// Verdigris fields and must not acquire a dummy world during launch.
///
/// The aligned form: each peer is met on the face opposite `normal` in index
/// space, which holds only when the two grids share a heading. A rotated
/// berth names both faces with [`set_ship_links`].
#[cfg(feature = "inproc")]
pub fn set_ship_ports(
    owner: u32,
    exposed: bool,
    ports: &[([u16; 3], [i32; 3], Option<[u16; 3]>)],
) -> bool {
    let links: Vec<ShipLink> = ports
        .iter()
        .map(|&(cell, normal, peer)| ShipLink {
            cell,
            normal,
            generation: 0,
            peer: peer.map(|p| (p, normal.map(|n| -n), 0)),
        })
        .collect();
    set_ship_links(owner, exposed, &links).is_some()
}

/// One face of a ship's field connection: the ship cell (1-based turf
/// coordinates), its outward normal, the generation the caller holds for it,
/// and the peer cell with the peer's own outward normal (the face of the
/// peer that meets this one; a station's west when a ship's north meets it)
/// and generation. No peer seals the face, or vents it when exposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShipLink {
    pub cell: [u16; 3],
    pub normal: [i32; 3],
    pub generation: u32,
    pub peer: Option<([u16; 3], [i32; 3], u32)>,
}

/// Face of an outward unit normal: planar, or `Up` (`[0, 0, 1]`) and `Down`
/// (`[0, 0, -1]`) for a vertical link (a page over a page one deck apart that
/// the level-wide z links cannot carry; the grid pairs a vertical face only
/// with the opposite one). `None` for anything else.
#[must_use]
pub fn face_of_normal(normal: [i32; 3]) -> Option<vg_core::grid::Face> {
    use vg_core::grid::Face;
    match normal {
        [0, 1, 0] => Some(Face::North),
        [0, -1, 0] => Some(Face::South),
        [1, 0, 0] => Some(Face::East),
        [-1, 0, 0] => Some(Face::West),
        [0, 0, 1] => Some(Face::Up),
        [0, 0, -1] => Some(Face::Down),
        _ => None,
    }
}

/// Replace `owner`'s field connection with `links`, both faces of every pair
/// named, as one dock transaction: every link is converted and the grid
/// validates the whole set before anything changes (a refusal changes
/// nothing); then, in this one call (one barrier: nothing steps in
/// between), the grid's faces and the power graph change together. Power
/// cuts the stored-coordinate reach across every face the connection seals
/// or pairs and pairs the cable ends that meet across each paired face
/// ([`dock_power`]). If power cannot be edited the grid goes back to the
/// connection it had. Returns the grid revision it was published at (pass
/// it to [`clear_ship_links`] to remove exactly this connection), `Some(0)`
/// when no world is running (nothing to connect), `None` when a link is
/// malformed or claims a face another connection holds.
pub fn set_ship_links(owner: u32, exposed: bool, links: &[ShipLink]) -> Option<u64> {
    publish_links(owner, exposed, links, false).map(|(revision, _)| revision)
}

/// [`set_ship_links`] that yields to the faces other owners hold
/// ([`vg_core::grid::Grid::set_connection_yielding`]): a link that would claim
/// a face another connection (a ship's dock) holds is left out and the rest
/// is published as one transaction, the other connection untouched. Returns
/// the revision and the indices of the links left out; `Some((0, []))` when
/// no world runs; `None` when a link is malformed or two of `owner`'s own
/// links claim one face (nothing changed).
pub fn set_links_yielding(owner: u32, exposed: bool, links: &[ShipLink]) -> Option<(u64, Vec<usize>)> {
    publish_links(owner, exposed, links, true)
}

fn publish_links(owner: u32, exposed: bool, links: &[ShipLink], yielding: bool) -> Option<(u64, Vec<usize>)> {
    use vg_core::grid::{Endpoint, FaceLink};
    crate::section_view::refuse_write(&WORLD).with_borrow_mut(|world| {
        let Some(w) = world.as_mut() else {
            return Some((0, Vec::new()));
        };
        let previous = w.grid().ok().and_then(|g| g.connection(owner).cloned());
        let result = w.edit_grid(|grid| {
            let dims = grid.dims();
            let index = |p: [u16; 3]| {
                let [x, y, z] = p.map(u32::from);
                dims.index(x.checked_sub(1)?, y.checked_sub(1)?, z.checked_sub(1)?)
            };
            let mut edges = Vec::with_capacity(links.len());
            for link in links {
                let near = Endpoint {
                    cell: index(link.cell)?,
                    face: face_of_normal(link.normal)?,
                    generation: link.generation,
                };
                let far = match link.peer {
                    Some((cell, normal, generation)) => Some(Endpoint {
                        cell: index(cell)?,
                        face: face_of_normal(normal)?,
                        generation,
                    }),
                    None => None,
                };
                edges.push(FaceLink { near, far });
            }
            if yielding {
                grid.set_connection_yielding(owner, &edges, exposed).ok()
            } else {
                grid.set_connection(owner, &edges, exposed).ok().map(|r| (r, Vec::new()))
            }
        });
        let (revision, refused) = match result {
            Ok(Some(published)) => published,
            Ok(None) => {
                eprintln!("[verdigris] dock: owner {owner} refused {} links (nothing changed)", links.len());
                return None;
            }
            Err(e) => {
                eprintln!("[verdigris] dock: owner {owner} grid edit failed: {e}");
                return None;
            }
        };
        // The services follow the published connection in the same call: power, then pipes.
        match dock_services(w, owner) {
            Ok((power, pipes)) => {
                UNSETTLED.with_borrow_mut(|u| u.remove(&owner));
                eprintln!(
                    "[verdigris] dock: owner {owner} published {} links at revision {revision} (exposed {exposed}, {} yielded to other owners): power {power}; pipes {pipes}",
                    links.len() - refused.len(),
                    refused.len()
                );
                Some((revision, refused))
            }
            Err(e) => {
                // Roll the grid back to what it had (the revision the caller still holds included),
                // and the services with it (each is recomputed from the restored connection): all
                // or nothing. A rollback that cannot complete is reported, never dropped.
                let restored = w.edit_grid(|grid| match &previous {
                    Some(c) => grid.restore_connection(c),
                    None => grid.set_connection(owner, &[], false).map(|_| ()),
                });
                if !matches!(restored, Ok(Ok(()))) {
                    report_dropped(eyre!(
                        "verdigris dock: owner {owner} service edit failed ({e}) and the grid could not be rolled back ({restored:?}): the grid keeps revision {revision}, which the caller was not given"
                    ));
                }
                let followed = follow_services(w, owner, "rollback");
                eprintln!(
                    "[verdigris] dock: owner {owner} service edit failed ({e}); grid rolled back: {restored:?}, services {}",
                    followed.map_or_else(|| "unsettled (retried each frame)".to_owned(), |(p, q)| format!("power {p}; pipes {q}"))
                );
                None
            }
        }
    })
}

/// Remove `owner`'s connection if it is still the one published at
/// `revision`, with the power cuts and pairs and the pipe pairs it made; a
/// repeated removal (abort after undock, deletion after either) changes
/// nothing and returns `false`.
///
/// A failure is never dropped. A grid edit that fails changes nothing and
/// returns `false` (the caller still holds the revision and may retry). Once
/// the grid has removed the connection, a service that cannot follow is
/// retried at once and then at every frame until it holds
/// ([`settle_dock_services`]); it is logged and reported to DM with what it
/// left connected. The grid is the record: the transaction rolls forward to
/// it, never back.
#[cfg(feature = "inproc")]
pub fn clear_ship_links(owner: u32, revision: u64) -> bool {
    crate::section_view::refuse_write(&WORLD).with_borrow_mut(|world| {
        let Some(w) = world.as_mut() else {
            return false;
        };
        let removed = match w.edit_grid(|grid| grid.clear_connection(owner, revision)) {
            Ok(removed) => removed,
            Err(e) => {
                report_dropped(eyre!(
                    "verdigris dock: owner {owner} clear at revision {revision}: the grid edit failed ({e}); nothing changed, the connection and its services stay as published"
                ));
                return false;
            }
        };
        if !removed {
            eprintln!(
                "[verdigris] dock: owner {owner} clear at revision {revision}: nothing to remove (removed before or replaced)"
            );
            return false;
        }
        let followed = follow_services(w, owner, "clear");
        eprintln!(
            "[verdigris] dock: owner {owner} clear at revision {revision}: removed, services {}",
            followed.map_or_else(|| "unsettled (retried each frame)".to_owned(), |(p, q)| format!("power {p}; pipes {q}"))
        );
        true
    })
}

thread_local! {
    /// Owners whose power or pipe services did not follow their grid connection (an edit that
    /// failed at a dock, undock, abort, rollback or re-evaluation), with the step that left them
    /// and how many retries failed since. The grid is the record: [`settle_dock_services`] brings
    /// each in line again at every frame until it holds.
    static UNSETTLED: RefCell<std::collections::BTreeMap<u32, (&'static str, u32)>> =
        const { RefCell::new(std::collections::BTreeMap::new()) };
}

#[cfg(test)]
thread_local! {
    /// Service edits to fail on purpose, each consumed by the next pass of that service (`"power"`, `"pipes"`).
    pub(crate) static FAIL_DOCK_SERVICE: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// A failure injected by a test for `service`, consumed once.
#[cfg(test)]
fn injected_failure(service: &'static str) -> Result<()> {
    let fail = FAIL_DOCK_SERVICE.with_borrow_mut(|f| {
        f.iter().position(|s| *s == service).map(|i| f.remove(i)).is_some()
    });
    if fail {
        bail!("injected {service} edit failure");
    }
    Ok(())
}

/// Both services of `owner`'s current connection: power, then pipes.
fn dock_services(w: &mut World, owner: u32) -> Result<(PowerDock, PipeDock)> {
    let power = dock_power(w, owner)?;
    Ok((power, dock_pipes(w, owner)?))
}

/// Brings `owner`'s services in line with its grid connection after `step` changed it, retrying
/// once at once. If they still cannot follow, the owner is kept for [`settle_dock_services`]
/// and the failure is logged and reported to DM with what was left connected.
fn follow_services(w: &mut World, owner: u32, step: &'static str) -> Option<(PowerDock, PipeDock)> {
    let result = dock_services(w, owner).or_else(|e| {
        eprintln!("[verdigris] dock: owner {owner} {step}: services failed ({e}); retrying once");
        dock_services(w, owner)
    });
    match result {
        Ok(done) => {
            UNSETTLED.with_borrow_mut(|u| u.remove(&owner));
            Some(done)
        }
        Err(e) => {
            let left = describe_services(w, owner);
            eprintln!(
                "[verdigris] dock: owner {owner} {step}: services failed twice ({e}); left connected: {left}; retried each frame"
            );
            UNSETTLED.with_borrow_mut(|u| u.insert(owner, (step, 0)));
            report_dropped(eyre!(
                "verdigris dock: owner {owner} {step}: the power and pipe services could not follow the grid ({e}); left connected: {left}; retried each frame until they hold"
            ));
            None
        }
    }
}

/// What `owner` holds in each service now (for a failure report): its power pairs and cuts, its
/// pipe pairs, cuts and the edges cuts hold.
fn describe_services(w: &World, owner: u32) -> String {
    use vg_gas::pipes::Pipes;
    let pairs = |p: &[(u64, u32, EntityId, EntityId)]| -> Vec<(u32, u32)> {
        p.iter().filter(|p| p.1 == owner).map(|p| (p.2.bits(), p.3.bits())).collect()
    };
    let power = w.network::<vg_power::Cables>().map_or_else(
        |e| format!("power unreadable ({e})"),
        |h| format!("power pairs {:?}, cuts {}", pairs(h.pairs()), h.cuts_of(owner).len()),
    );
    let pipes = w.network::<Pipes>().map_or_else(
        |e| format!("pipes unreadable ({e})"),
        |h| {
            format!(
                "pipe pairs {:?}, cuts {}, held edges {}",
                pairs(h.pairs()),
                h.cuts_of(owner).len(),
                h.held_edges().len()
            )
        },
    );
    format!("{power}; {pipes}")
}

/// Retries every owner whose services did not follow its connection ([`follow_services`]):
/// called once per frame (cheap when there are none). Logs each owner that settles, and a
/// failing retry at 1, 2, 4, 8, ... attempts.
pub fn settle_dock_services() {
    if UNSETTLED.with_borrow(std::collections::BTreeMap::is_empty) {
        return;
    }
    crate::section_view::refuse_write(&WORLD).with_borrow_mut(|world| {
        let Some(w) = world.as_mut() else {
            return;
        };
        let owners: Vec<(u32, (&'static str, u32))> = UNSETTLED.with_borrow(|u| u.iter().map(|(&o, &s)| (o, s)).collect());
        for (owner, (step, attempts)) in owners {
            match dock_services(w, owner) {
                Ok((power, pipes)) => {
                    UNSETTLED.with_borrow_mut(|u| u.remove(&owner));
                    eprintln!(
                        "[verdigris] dock: owner {owner} services settled after {step} ({} failed retries): power {power}; pipes {pipes}",
                        attempts
                    );
                }
                Err(e) => {
                    let attempts = attempts + 1;
                    UNSETTLED.with_borrow_mut(|u| u.insert(owner, (step, attempts)));
                    if attempts.is_power_of_two() {
                        eprintln!(
                            "[verdigris] dock: owner {owner} services still unsettled after {step} ({attempts} retries): {e}; left connected: {}",
                            describe_services(w, owner)
                        );
                    }
                }
            }
        }
    });
}

/// Whether `owner`'s services are waiting to follow its connection (tests, diagnostics).
#[must_use]
pub fn dock_services_unsettled(owner: u32) -> bool {
    UNSETTLED.with_borrow(|u| u.contains_key(&owner))
}

/// Numbers per seam link in [`set_seam_links`]'s list: x, y, z, face, peer x, peer y, peer z, peer face.
pub const SEAM_LINK_STRIDE: usize = 8;

/// The outward normal of a BYOND cardinal direction (`NORTH` 1, `SOUTH` 2, `EAST` 4, `WEST` 8, `UP` 16, `DOWN` 32).
fn normal_of_dir(dir: f32) -> Result<[i32; 3]> {
    let normal = match dir as u32 {
        1 if dir.fract() == 0.0 => Some([0, 1, 0]),
        2 if dir.fract() == 0.0 => Some([0, -1, 0]),
        4 if dir.fract() == 0.0 => Some([1, 0, 0]),
        8 if dir.fract() == 0.0 => Some([-1, 0, 0]),
        16 if dir.fract() == 0.0 => Some([0, 0, 1]),
        32 if dir.fract() == 0.0 => Some([0, 0, -1]),
        _ => None,
    };
    normal.ok_or_else(|| eyre!("bad seam face {dir}: expected NORTH, SOUTH, EAST, WEST, UP or DOWN"))
}

/// A 1-based turf coordinate of a seam link.
fn seam_coord(n: f32, what: &str) -> Result<u16> {
    let whole = crate::arg::whole_of(n, what)?;
    if whole == 0 || whole > u32::from(u16::MAX) {
        bail!("bad seam {what} {n}: expected a turf coordinate");
    }
    Ok(whole as u16)
}

/// DM's flat seam list (`SEAM_LINK_STRIDE` numbers per link: a cell, its face, the peer cell and the peer's face, 1-based turf coordinates and
/// BYOND directions) as the dock transaction's links. A paired link joins two live cells across a seam. An unpaired one (peer x, y, z and face
/// all 0) is a page edge with no resident page past it: its face leads nowhere for the walks that read the seam window (light, sight, EMP,
/// radiation: an unresolved offset, never the slot's ring or the next slot's storage) and vents to vacuum for the fields, as its ring did
/// (`set_seam_links` publishes the connection exposed). A vertical link (face `UP` 16 with the peer's `DOWN` 32, or the reverse) joins a page
/// cell to the cell of its page one deck over that the level-wide z links cannot carry (two pages on one backing level, or slots that
/// disagree): the grid reads it before the z links; air still crosses only through the upper cell's open floor (its `DOWN` face). Validated
/// whole before anything changes (a vertical face paired with anything but the opposite vertical face is refused by the grid).
///
/// # Errors
/// A list whose length is not a multiple of the stride, a coordinate that is not a turf's, a face that is not a cardinal direction (`UP` and
/// `DOWN` included), a peer that is partly 0.
pub fn seam_links_of(values: &[f32]) -> Result<Vec<ShipLink>> {
    if values.len() % SEAM_LINK_STRIDE != 0 {
        bail!("seam links must be flat records of {SEAM_LINK_STRIDE} numbers ({} given)", values.len());
    }
    values
        .chunks_exact(SEAM_LINK_STRIDE)
        .map(|r| {
            let unpaired = r[4..8].iter().all(|&v| v == 0.0);
            Ok(ShipLink {
                cell: [seam_coord(r[0], "x")?, seam_coord(r[1], "y")?, seam_coord(r[2], "z")?],
                normal: normal_of_dir(r[3])?,
                generation: 0,
                peer: if unpaired {
                    None
                } else {
                    Some((
                        [seam_coord(r[4], "peer x")?, seam_coord(r[5], "peer y")?, seam_coord(r[6], "peer z")?],
                        normal_of_dir(r[7])?,
                        0,
                    ))
                },
            })
        })
        .collect()
}

/// Args: (owner, links). Replaces `owner`'s seam connection with `links`
/// (flat, 8 numbers a link: x, y, z, face, peer x, peer y, peer z, peer
/// face; peer 0, 0, 0, 0 for an unpaired page edge; `UP` with the peer's
/// `DOWN` for a page over its page one deck down where the level-wide z
/// links cannot carry them; an empty list removes it): the continuous
/// exterior's page seams
/// (`doc/rewrite/proposals/continuous_space.md` step 4). The same dock
/// transaction as a ship's berth ([`set_links_yielding`]): each paired face
/// leads to its peer for gas and heat, the displaced backing neighbours are
/// sealed, an unpaired face leads nowhere and vents to vacuum (published
/// exposed, as a detached ship's faces), and power and pipes pair the ends
/// that meet across it. A link
/// that would claim a face another connection holds (a ship docked at the
/// hull) is left out and the rest is published; the other connection keeps
/// its faces. Returns `list(revision, left out...)`: the grid revision it was
/// published at (0 when no world runs) and the 1-based index of each link
/// left out; `list(-1)` when a link is malformed or two of them claim one
/// face (nothing changed).
/// @dm-signature (owner: num, links: list(num)) -> list(num)
#[auxmacros::bind("/proc/vg_set_seam_links")]
fn set_seam_links(owner: HostValue, links: HostValue) -> Result<HostValue> {
    let owner = whole(&owner, "owner")?;
    let values = if links.is_list() {
        crate::arg::numbers(&links)?
    } else {
        Vec::new()
    };
    let parsed = seam_links_of(&values)?;
    let out: Vec<f32> = match set_links_yielding(owner, true, &parsed) {
        Some((revision, refused)) => std::iter::once(revision as f32).chain(refused.iter().map(|i| (i + 1) as f32)).collect(),
        None => vec![-1.0],
    };
    crate::arg::number_list(&out)
}

/// One paired face of a published connection in power's packed turf keys
/// ([`vg_power::dock::pack`], which pipe ports share): the near cell and its
/// face, the far cell and its face, and `plain` when the far end is the
/// stored neighbour across an aligned face (the home berth, where stored
/// cable reach and DM's own pipe edges already join).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DockLink {
    near: u32,
    near_face: vg_core::grid::Face,
    far: u32,
    far_face: vg_core::grid::Face,
    plain: bool,
}

impl DockLink {
    /// Whether the link has an end on one of `cells`.
    fn touches(&self, cells: &HashSet<u32>) -> bool {
        cells.contains(&self.near) || cells.contains(&self.far)
    }

    /// `(a, b)` oriented near-to-far if the two cells are this link's (either order).
    fn orient<T>(&self, (ca, a): (u32, T), (cb, b): (u32, T)) -> Option<(T, T)> {
        if (ca, cb) == (self.near, self.far) {
            Some((a, b))
        } else if (ca, cb) == (self.far, self.near) {
            Some((b, a))
        } else {
            None
        }
    }
}

/// A field connection's boundary: the stored-coordinate cell pairs its faces
/// cut (packed, normalized, sorted), and its paired links.
type DockBoundary = (Vec<(u32, u32)>, Vec<DockLink>);

/// A grid cell as power's packed turf key (`None` past the packing's plane).
fn packed_cell(dims: GridDims, c: u32) -> Option<u32> {
    let (x, y, z) = dims.coords(c)?;
    (x < 1023 && y < 1023).then(|| vg_power::dock::pack(x + 1, y + 1, z + 1))
}

/// `c`'s paired links as [`DockLink`]s. A link is plain when its far end is the neighbour the plane or the z links already give (a vertical
/// pair the level-wide link carries too: the cables' own `UP`/`DOWN` reach joins there).
fn paired_links(grid: &vg_core::grid::Grid, c: &vg_core::grid::Connection) -> Vec<DockLink> {
    let dims = grid.dims();
    c.links
        .iter()
        .filter_map(|l| {
            let far = l.far?;
            let plain = grid.base_neighbor(l.near.cell, l.near.face) == Some(far.cell)
                && far.face == l.near.face.opposite();
            Some(DockLink {
                near: packed_cell(dims, l.near.cell)?,
                near_face: l.near.face,
                far: packed_cell(dims, far.cell)?,
                far_face: far.face,
                plain,
            })
        })
        .collect()
}

/// `owner`'s current connection as [`DockBoundary`] (none: empty). The planar faces cut as
/// [`vg_power::dock::cut_pairs`] says (diagonals included); a vertical face (a page over a page
/// one deck apart) cuts the pair of its cell and the cell the z links gave that face
/// ([`vg_core::grid::Grid::base_neighbor`]), so a cable's stored `UP`/`DOWN` reach does not hold
/// across a face the connection redirected.
///
/// # Errors
/// The world has no grid.
fn dock_boundary(w: &World, owner: u32) -> Result<DockBoundary> {
    use vg_core::grid::Face;
    let grid = w.grid().map_err(|e| eyre!("{e}"))?;
    let dims = grid.dims();
    let raw = grid.connection_faces(owner);
    let faces: Vec<_> = raw
        .iter()
        .filter_map(|&(c, f)| Some((packed_cell(dims, c)?, f)))
        .collect();
    let mut cuts = vg_power::dock::cut_pairs(&faces);
    let vertical = raw.iter().filter(|(_, f)| matches!(f, Face::Up | Face::Down)).filter_map(|&(c, f)| {
        let (a, b) = (packed_cell(dims, c)?, packed_cell(dims, grid.base_neighbor(c, f)?)?);
        Some(if a <= b { (a, b) } else { (b, a) })
    });
    let before = cuts.len();
    cuts.extend(vertical);
    if cuts.len() != before {
        cuts.sort_unstable();
        cuts.dedup();
    }
    let links = grid.connection(owner).map(|c| paired_links(&grid, c)).unwrap_or_default();
    Ok((cuts, links))
}

/// Every owner with a paired link on one of `cells`, each with all its paired links (a
/// re-evaluation needs them all to tell a stale pair from a live one). Empty at once when no
/// connection is published.
///
/// # Errors
/// The world has no grid.
fn links_touching(w: &World, cells: &HashSet<u32>) -> Result<Vec<(u32, Vec<DockLink>)>> {
    let grid = w.grid().map_err(|e| eyre!("{e}"))?;
    if grid.connections().is_empty() || cells.is_empty() {
        return Ok(Vec::new());
    }
    Ok(grid
        .connections()
        .iter()
        .filter_map(|c| {
            let links = paired_links(&grid, c);
            links.iter().any(|l| l.touches(cells)).then_some((c.owner, links))
        })
        .collect())
}

/// `owner`'s pairs on `host` whose two ends sit on `l`'s two cells, as `(token, near end, far end)`.
fn link_pairs<K: vg_core::network::NetworkKind>(
    host: &vg_core::network::NetworkHost<K>,
    owner: u32,
    l: &DockLink,
) -> Vec<(u64, EntityId, EntityId)> {
    host.pairs()
        .iter()
        .filter(|p| p.1 == owner)
        .filter_map(|&(token, _, a, b)| {
            let (near, far) = l.orient((host.node_site(a)?.0, a), (host.node_site(b)?.0, b))?;
            Some((token, near, far))
        })
        .collect()
}

/// Splits every pair `owner` holds on `host` whose ends no longer sit on the two cells of one
/// of `links` that `carries` (a pair left by an earlier berth, an end moved off the face, the
/// manual pair of an unplaced end). Each split is logged under `service`. Returns how many.
fn split_stale<K: vg_core::network::NetworkKind>(
    host: &mut vg_core::network::NetworkHost<K>,
    owner: u32,
    links: &[DockLink],
    carries: impl Fn(&DockLink) -> bool,
    service: &str,
) -> usize {
    let stale: Vec<(u64, EntityId, EntityId)> = host
        .pairs()
        .iter()
        .filter(|p| p.1 == owner)
        .filter(|&&(_, _, a, b)| {
            let (Some((ca, _)), Some((cb, _))) = (host.node_site(a), host.node_site(b)) else {
                return true;
            };
            !links.iter().any(|l| carries(l) && l.orient((ca, ()), (cb, ())).is_some())
        })
        .map(|&(t, _, a, b)| (t, a, b))
        .collect();
    let mut split = 0;
    for (token, a, b) in stale {
        if host.unpair(token) {
            split += 1;
            eprintln!("[verdigris] dock {service}: owner {owner} split {a:?} <-> {b:?} (no longer on a paired face of its connection)");
        }
    }
    split
}

/// Every end some pair holds now (any owner): an end joins at most one dock pair.
fn paired_ends<K: vg_core::network::NetworkKind>(host: &vg_core::network::NetworkHost<K>) -> HashSet<EntityId> {
    host.pairs().iter().flat_map(|p| [p.2, p.3]).collect()
}

/// What one pipe pass changed: pairs split, kept and made, ends refused, edges cut and held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PipeDock {
    pub split: usize,
    pub kept: usize,
    pub paired: usize,
    pub refused: usize,
    pub cuts: usize,
    pub held: usize,
}

impl PipeDock {
    /// Whether the pass moved any pair (a split or a new pair).
    #[must_use]
    pub const fn moved(&self) -> bool {
        self.split > 0 || self.paired > 0
    }
}

impl std::fmt::Display for PipeDock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "split {}, kept {}, paired {}, refused {}, cuts {}, held {}",
            self.split, self.kept, self.paired, self.refused, self.cuts, self.held
        )
    }
}

/// What one power pass changed: pairs split, kept and made, and the cut cell pairs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PowerDock {
    pub split: usize,
    pub kept: usize,
    pub paired: usize,
    pub cuts: usize,
}

impl std::fmt::Display for PowerDock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "split {}, kept {}, paired {}, cuts {}",
            self.split, self.kept, self.paired, self.cuts
        )
    }
}

/// Re-evaluates the pipe ends across one paired link of `owner`: the matching both the dock
/// transaction and a later change on the face use. A pair whose ends still meet
/// ([`vg_gas::dock::meets`]) is kept as it is (no split and re-merge); one that no longer meets
/// (a port re-registered with another socket, rotated, moved) is split once; the free ends that
/// meet are paired ([`vg_gas::dock::match_ends`]: facing, family, layer, whatever the doors do),
/// and a facing end that does not fit is refused alone. Every split, pair and refusal is logged.
/// A plain (home) link pairs nothing: DM's own edges join there.
fn pair_pipe_link(
    host: &mut vg_core::network::NetworkHost<vg_gas::pipes::Pipes>,
    owner: u32,
    l: &DockLink,
    r: &mut PipeDock,
) {
    use vg_gas::dock::{Socket, match_ends, meets};
    if l.plain {
        return;
    }
    let socket = |host: &vg_core::network::NetworkHost<vg_gas::pipes::Pipes>, e| Socket::unpack(host.node_site(e)?.1);
    let at = |c| vg_power::dock::unpack(c);
    for (token, a, b) in link_pairs(host, owner, l) {
        let holds = match (socket(host, a), socket(host, b)) {
            (Some(sa), Some(sb)) => meets(l.near_face, sa, l.far_face, sb),
            _ => false,
        };
        if holds {
            r.kept += 1;
        } else if host.unpair(token) {
            r.split += 1;
            eprintln!(
                "[verdigris] dock pipes: owner {owner} split {a:?} ({:?} of {:?}) <-> {b:?} ({:?} of {:?}): the ends no longer meet",
                l.near_face,
                at(l.near),
                l.far_face,
                at(l.far)
            );
        }
    }
    let taken = paired_ends(host);
    let ends = |cell: u32| -> Vec<(EntityId, Socket)> {
        host.occupants(cell)
            .iter()
            .filter(|e| !taken.contains(e))
            .filter_map(|&e| Some((e, socket(host, e)?)))
            .collect()
    };
    let (n, f) = (ends(l.near), ends(l.far));
    let (pairs, refused) = match_ends(l.near_face, &n, l.far_face, &f);
    for (a, b) in pairs {
        if host.pair(owner, a, b).is_some() {
            r.paired += 1;
            eprintln!(
                "[verdigris] dock pipes: owner {owner} paired {a:?} ({:?} of {:?}) <-> {b:?} ({:?} of {:?})",
                l.near_face,
                at(l.near),
                l.far_face,
                at(l.far)
            );
        }
    }
    for (a, b, why) in refused {
        r.refused += 1;
        eprintln!(
            "[verdigris] dock pipes: owner {owner} refused {a:?} ({:?} of {:?}) against {b:?} ({:?} of {:?}): {why:?} mismatch",
            l.near_face,
            at(l.near),
            l.far_face,
            at(l.far)
        );
    }
}

/// Re-evaluates the cable ends across one paired link of `owner`, as [`pair_pipe_link`] does
/// for pipes: a pair whose ends still meet ([`vg_power::dock::meets`]) is kept, one that no
/// longer meets (a cable rebound with another shape, a contact replaced by a wire) is split,
/// and the free ends that meet are paired. At a plain (home) link only shore contacts pair:
/// stored cable reach already joins the wires there.
fn pair_power_link(
    host: &mut vg_core::network::NetworkHost<vg_power::Cables>,
    owner: u32,
    l: &DockLink,
    r: &mut PowerDock,
) {
    use vg_power::dock::{is_contact, match_ends, meets};
    use vg_power::{Cable, PowerNode};
    let cable = |host: &vg_core::network::NetworkHost<vg_power::Cables>, e| match host.node_data(e) {
        Some(PowerNode::Cable(c)) if !l.plain || is_contact(c) => Some(c.clone()),
        _ => None,
    };
    let at = |c| vg_power::dock::unpack(c);
    for (token, a, b) in link_pairs(host, owner, l) {
        let holds = match (cable(host, a), cable(host, b)) {
            (Some(ca), Some(cb)) => meets(l.near_face, &ca, l.far_face, &cb),
            _ => false,
        };
        if holds {
            r.kept += 1;
        } else if host.unpair(token) {
            r.split += 1;
            eprintln!(
                "[verdigris] dock power: owner {owner} split {a:?} ({:?} of {:?}) <-> {b:?} ({:?} of {:?}): the ends no longer meet",
                l.near_face,
                at(l.near),
                l.far_face,
                at(l.far)
            );
        }
    }
    let taken = paired_ends(host);
    let ends = |c: u32| -> Vec<(EntityId, Cable)> {
        host.occupants(c)
            .iter()
            .filter(|e| !taken.contains(e))
            .filter_map(|&e| Some((e, cable(host, e)?)))
            .collect()
    };
    let (n, f) = (ends(l.near), ends(l.far));
    let n: Vec<_> = n.iter().map(|(e, c)| (*e, c)).collect();
    let f: Vec<_> = f.iter().map(|(e, c)| (*e, c)).collect();
    for (a, b) in match_ends(l.near_face, &n, l.far_face, &f) {
        if host.pair(owner, a, b).is_some() {
            r.paired += 1;
            eprintln!(
                "[verdigris] dock power: owner {owner} paired {a:?} ({:?} of {:?}) <-> {b:?} ({:?} of {:?})",
                l.near_face,
                at(l.near),
                l.far_face,
                at(l.far)
            );
        }
    }
}

/// Brings the pipe network in line with `owner`'s current field connection
/// (none: lifts everything), the pipe half of the dock transaction
/// (`local_grids.md`, "Dock transaction and services", Pipes):
///
/// - splits every pair the owner holds that is no longer on one of its
///   paired faces (an undock, an abort, a deletion, or the previous berth of
///   a re-dock): the network splits each region by volume, gas and energy
///   kept, exactly once (a second pass finds none);
/// - cuts the stored-coordinate cell pairs across every face the connection
///   seals or pairs (power's [`vg_power::dock::cut_pairs`], the same
///   boundary): a pipe edge DM declared across one (a hull pipe running into
///   its home berth while the ship is away) is held, not lost, and holds
///   again when the cut lifts;
/// - re-evaluates each paired, non-plain face ([`pair_pipe_link`]): a pair
///   that still meets is kept (a republish of the same berth, a hull face
///   republished after damage, moves nothing), the rest are split, and the
///   free facing ends are paired by their sockets whatever the doors are
///   doing. A mismatched end is refused on its own and logged; the rest of
///   the dock goes on.
///
/// The same matching runs when a port on a docked face changes later
/// ([`redock_pipes`]). A shut valve is two ports with no edge between them:
/// pairing its seam port joins only that side, so the volumes behind it stay
/// apart. The network commits now (the one barrier) and DM is told to
/// rebuild its wrappers and its ends' leak state at the next frame
/// ([`crate::pipes::note_dock_topology`]).
///
/// # Errors
/// The world has no grid or no pipe network.
fn dock_pipes(w: &mut World, owner: u32) -> Result<PipeDock> {
    use std::sync::{Arc, Mutex};
    use vg_gas::pipes::Pipes;
    #[cfg(test)]
    injected_failure("pipes")?;
    let (cuts, links) = dock_boundary(w, owner)?;
    let out = Arc::new(Mutex::new(PipeDock { cuts: cuts.len(), ..PipeDock::default() }));
    let report = Arc::clone(&out);
    w.edit_network::<Pipes>(move |host| {
        let mut r = report.lock().expect("not poisoned");
        r.split = split_stale(host, owner, &links, |l| !l.plain, "pipes");
        host.set_cuts(owner, &cuts);
        for l in &links {
            pair_pipe_link(host, owner, l, &mut r);
        }
        r.held = host.held_edges().len();
    })
    .map_err(|e| eyre!("{e}"))?;
    w.commit_network::<Pipes>();
    let result = *out.lock().expect("not poisoned");
    // Every pass can move regions (a split, a pair, a held or restored edge): DM rebuilds once.
    crate::pipes::note_dock_topology();
    Ok(result)
}

/// Brings the power graph in line with `owner`'s current field connection
/// (none: lifts everything): splits the pairs the owner holds that are no
/// longer on one of its paired faces, cuts the stored-coordinate cable reach
/// across every face its connection seals or pairs (diagonals included), and
/// re-evaluates each paired face ([`pair_power_link`]: kept, split, paired).
/// Only the cells on the boundary are revisited. Takes effect at the power
/// network's next commit, with every other topology edit of the tick. The
/// same matching runs when a cable on a docked face changes later
/// ([`redock_power`]).
///
/// # Errors
/// The world has no grid or no power network.
fn dock_power(w: &mut World, owner: u32) -> Result<PowerDock> {
    use std::sync::{Arc, Mutex};
    #[cfg(test)]
    injected_failure("power")?;
    let (cuts, links) = dock_boundary(w, owner)?;
    let out = Arc::new(Mutex::new(PowerDock { cuts: cuts.len(), ..PowerDock::default() }));
    let report = Arc::clone(&out);
    w.edit_network::<vg_power::Cables>(move |host| {
        let mut r = report.lock().expect("not poisoned");
        // A plain link carries only shore contacts; its wire pairs are split by the link pass.
        r.split = split_stale(host, owner, &links, |_| true, "power");
        host.set_cuts(owner, &cuts);
        for l in &links {
            pair_power_link(host, owner, l, &mut r);
        }
    })
    .map_err(|e| eyre!("{e}"))?;
    let result = *out.lock().expect("not poisoned");
    Ok(result)
}

/// The cells a utility change touched, as a set (the unplaced cell dropped).
fn touched_cells(cells: &[u32]) -> HashSet<u32> {
    cells.iter().copied().filter(|&c| c != vg_core::network::NO_CELL).collect()
}

/// A utility change on a docked face, after the fact (local_grids.md, "Dock transaction and
/// services": dynamic utility connections). A pipe port was registered, re-registered (rotated,
/// moved, replaced) or removed on one of `cells` (power's packed turf keys: the port's old and
/// new cells); every published link with an end there is re-evaluated through the dock
/// transaction's own matching ([`pair_pipe_link`]): pairs that still meet are kept, the rest
/// split once, free facing ends paired once, gas and energy kept by the network's split and
/// merge. A pair whose end moved off the face is split too. Driven by the change itself, never a
/// rescan: a cell on no link costs one set lookup per connection. Logs each re-evaluation; DM
/// hears of a moved pair at the next frame (`NATIVE_NOTICE_PIPE_DOCK`). Takes effect at the
/// pipe network's next commit, with the change that caused it. A failed edit is reported and
/// the owners are settled again each frame ([`settle_dock_services`]).
pub(crate) fn redock_pipes(w: &mut World, cells: &[u32], why: &'static str) {
    use std::sync::{Arc, Mutex};
    use vg_gas::pipes::Pipes;
    let touched = touched_cells(cells);
    let owners = match links_touching(w, &touched) {
        Ok(o) if o.is_empty() => return,
        Ok(o) => o,
        Err(e) => {
            report_dropped(eyre!("verdigris dock pipes: re-evaluation after {why} could not read the grid: {e}"));
            return;
        }
    };
    let names: Vec<u32> = owners.iter().map(|o| o.0).collect();
    let out = Arc::new(Mutex::new(Vec::new()));
    let report = Arc::clone(&out);
    let cells_log: Vec<_> = touched.iter().map(|&c| vg_power::dock::unpack(c)).collect();
    let edit = w.edit_network::<Pipes>(move |host| {
        let mut done = report.lock().expect("not poisoned");
        for (owner, links) in owners {
            let mut r = PipeDock { cuts: host.cuts_of(owner).len(), ..PipeDock::default() };
            r.split = split_stale(host, owner, &links, |l| !l.plain, "pipes");
            for l in links.iter().filter(|l| l.touches(&touched)) {
                pair_pipe_link(host, owner, l, &mut r);
            }
            r.held = host.held_edges().len();
            done.push((owner, r));
        }
    });
    if let Err(e) = edit {
        for owner in names {
            UNSETTLED.with_borrow_mut(|u| u.insert(owner, ("pipe re-evaluation", 0)));
        }
        report_dropped(eyre!("verdigris dock pipes: re-evaluation after {why} at {cells_log:?} failed ({e}); retried each frame"));
        return;
    }
    let done = std::mem::take(&mut *out.lock().expect("not poisoned"));
    let mut moved = false;
    for (owner, r) in done {
        moved |= r.moved();
        eprintln!("[verdigris] dock pipes: owner {owner} re-evaluated after {why} at {cells_log:?}: {r}");
    }
    if moved {
        crate::pipes::note_dock_topology();
    }
}

/// [`redock_pipes`] for power: a cable was bound, rebound (rotated, reshaped, replaced) or
/// unbound on one of `cells` (its old and new cells), and every published link with an end
/// there is re-evaluated through [`pair_power_link`]. Takes effect at the power network's next
/// commit.
pub(crate) fn redock_power(w: &mut World, cells: &[u32], why: &'static str) {
    use std::sync::{Arc, Mutex};
    let touched = touched_cells(cells);
    let owners = match links_touching(w, &touched) {
        Ok(o) if o.is_empty() => return,
        Ok(o) => o,
        Err(e) => {
            report_dropped(eyre!("verdigris dock power: re-evaluation after {why} could not read the grid: {e}"));
            return;
        }
    };
    let names: Vec<u32> = owners.iter().map(|o| o.0).collect();
    let out = Arc::new(Mutex::new(Vec::new()));
    let report = Arc::clone(&out);
    let cells_log: Vec<_> = touched.iter().map(|&c| vg_power::dock::unpack(c)).collect();
    let edit = w.edit_network::<vg_power::Cables>(move |host| {
        let mut done = report.lock().expect("not poisoned");
        for (owner, links) in owners {
            let mut r = PowerDock { cuts: host.cuts_of(owner).len(), ..PowerDock::default() };
            r.split = split_stale(host, owner, &links, |_| true, "power");
            for l in links.iter().filter(|l| l.touches(&touched)) {
                pair_power_link(host, owner, l, &mut r);
            }
            done.push((owner, r));
        }
    });
    if let Err(e) = edit {
        for owner in names {
            UNSETTLED.with_borrow_mut(|u| u.insert(owner, ("power re-evaluation", 0)));
        }
        report_dropped(eyre!("verdigris dock power: re-evaluation after {why} at {cells_log:?} failed ({e}); retried each frame"));
        return;
    }
    for (owner, r) in std::mem::take(&mut *out.lock().expect("not poisoned")) {
        eprintln!("[verdigris] dock power: owner {owner} re-evaluated after {why} at {cells_log:?}: {r}");
    }
}

/// The world as a section view sees it (`crate::section_view`).
pub(crate) enum ViewWorld {
    /// A pointer to the built world.
    Built(*const World),
    /// Not built yet: nothing in it to read.
    Unbuilt,
    /// Shut down, or borrowed now: no view may be opened.
    Unavailable,
}

pub(crate) fn view_world() -> ViewWorld {
    if SHUT_DOWN.with(std::cell::Cell::get) {
        return ViewWorld::Unavailable;
    }
    WORLD.with(|w| match w.try_borrow_mut() {
        Err(_) => ViewWorld::Unavailable,
        Ok(slot) => slot.as_ref().map_or(ViewWorld::Unbuilt, |w| ViewWorld::Built(std::ptr::from_ref(w))),
    })
}

/// Runs `f` on the world, building it on first use.
///
/// # Errors
/// Whatever `f` returns, or a world build failure.
pub fn with_world<T>(f: impl FnOnce(&mut World) -> Result<T>) -> Result<T> {
    if SHUT_DOWN.with(std::cell::Cell::get) {
        bail!("verdigris is shut down");
    }
    // A section view (`crate::section_view`) holds a shared pointer to the world: no `&mut` may be made while it is open
    // (a debug build panics in `tripwire`; a release build refuses the call here).
    if crate::section_view::tripwire() {
        bail!("verdigris world refused: a section view is open (the runtime's worker phase reads it)");
    }
    let missing = WORLD.with_borrow(Option::is_none);
    if missing {
        reset()?;
    }
    crate::section_view::refuse_write(&WORLD).with_borrow_mut(|w| f(w.as_mut().expect("built above")))
}

#[cfg(test)]
thread_local! {
    /// Failures [`with_world_reported`] would have sent to DM (tests have no BYOND to call).
    pub(crate) static REPORTED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Runs `f` on the world for a caller that has nothing to return the failure to (an unbind, a watch removal, a
/// best-effort sync). A failure is not dropped: it goes to DM's `/proc/byondapi_stack_trace` (counted, logged, raised
/// the first time) with the calling site, so DM and Rust cannot drift silently. After shutdown the world is gone on
/// purpose and nothing is reported.
#[track_caller]
pub fn with_world_reported<T>(f: impl FnOnce(&mut World) -> Result<T>) -> Option<T> {
    let site = std::panic::Location::caller();
    match with_world(f) {
        Ok(v) => Some(v),
        Err(e) => {
            if !SHUT_DOWN.with(std::cell::Cell::get) {
                report_dropped(e.wrap_err(format!(
                    "verdigris best-effort world update failed at {site}"
                )));
            }
            None
        }
    }
}

thread_local! {
    /// How many of the sim's `frame_panics` have been reported to DM.
    static PANICS_REPORTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Reports each frame panic the sim caught since the last call to DM, once, with the panic's message and location.
/// A frame that panicked still published its views (the simulation carries on with a partial frame), so without
/// this the only trace was the `sim.frame_panics` counter.
pub fn report_new_frame_panics() {
    let Ok((count, last)) = with_world(|w| {
        let m = w.sim().metrics();
        Ok((m.frame_panics, m.last_panic.clone()))
    }) else {
        return;
    };
    let seen = PANICS_REPORTED.with(std::cell::Cell::get);
    // A rebuilt world restarts its counters.
    let seen = if count < seen { 0 } else { seen };
    PANICS_REPORTED.with(|c| c.set(count));
    if count > seen {
        report_dropped(eyre!(
            "verdigris frame panicked ({} new, {count} total since the world was built): {}",
            count - seen,
            last.as_deref().unwrap_or("no message")
        ));
    }
}

/// Sends a failure nobody can return to DM's error reporting.
pub fn report_dropped(e: eyre::Report) {
    #[cfg(not(test))]
    auxcallback::report_error(e);
    #[cfg(test)]
    REPORTED.with_borrow_mut(|r| r.push(format!("{e:?}")));
}

/// Entity lifecycle for world components, under [`WORLD_DOMAIN`]: the
/// generic `entity_unbind` reaches the world through this slot.
struct WorldEntities;

fn slot_entity(comp: ComponentRef) -> Option<EntityId> {
    EntityId::from_bits(comp.cell)
}

impl DomainRegistry for WorldEntities {
    fn detach(&mut self, comp: ComponentRef) {
        if let Some(e) = slot_entity(comp) {
            let _ = crate::world::with_world_reported(|w| Ok(w.detach_all(e)));
        }
    }

    fn describe(&self, comp: ComponentRef) -> Vec<(String, String)> {
        let Some(e) = slot_entity(comp) else {
            return Vec::new();
        };
        with_world(|w| {
            Ok(w.describe(e)
                .into_iter()
                .flat_map(|(kind, fields)| {
                    fields
                        .into_iter()
                        .map(move |(f, v)| (format!("{kind}.{f}"), v))
                })
                .collect())
        })
        .unwrap_or_default()
    }
}

/// One world component kind as a reactor watch port: cells are entity
/// handles (`vg_entity` values).
struct WorldKind {
    kind: KindId,
}

/// `cond` with every cell rewritten by `f`.
pub(crate) fn map_cells(
    cond: &Cond,
    f: &dyn Fn(u32) -> Result<u32, String>,
) -> Result<Cond, String> {
    Ok(match cond {
        Cond::Changed { cell, mask } => Cond::Changed {
            cell: f(*cell)?,
            mask: *mask,
        },
        Cond::Threshold { cell, level } => Cond::Threshold {
            cell: f(*cell)?,
            level: *level,
        },
        Cond::Band {
            cell,
            ch,
            unit,
            levels,
            hysteresis,
            start,
        } => Cond::Band {
            cell: f(*cell)?,
            ch: *ch,
            unit: *unit,
            levels: levels.clone(),
            hysteresis: *hysteresis,
            start: *start,
        },
        Cond::Difference { a, b, level, abs } => Cond::Difference {
            a: f(*a)?,
            b: f(*b)?,
            level: *level,
            abs: *abs,
        },
        Cond::ThresholdSet { cell, ch } => Cond::ThresholdSet {
            cell: f(*cell)?,
            ch: *ch,
        },
        Cond::Any(children) => Cond::Any(
            children
                .iter()
                .map(|c| map_cells(c, f))
                .collect::<Result<_, _>>()?,
        ),
        Cond::All(children) => Cond::All(
            children
                .iter()
                .map(|c| map_cells(c, f))
                .collect::<Result<_, _>>()?,
        ),
    })
}

/// A `vg_entity` value's slot index (the row the world's stores use).
#[allow(clippy::cast_precision_loss)]
fn entity_row(cell: u32) -> Result<u32, String> {
    entity::decode(cell as f32)
        .map(EntityId::index)
        .map_err(|e| e.to_string())
}

impl DomainRegistry for WorldKind {
    fn channels(&self) -> Vec<vg_core::channel::ChannelInfo> {
        with_world(|w| w.channels(self.kind).map_err(|e| eyre!("{e}"))).unwrap_or_default()
    }

    fn watch(&mut self, sub: Subscriber, lane: Lane, cond: &Cond) -> Result<(u8, WatchId), String> {
        let rows = map_cells(cond, &entity_row)?;
        with_world(|w| {
            w.watch(self.kind, sub, lane, &rows)
                .map_err(|e| eyre!("{e}"))
        })
        .map(|id| (0, id))
        .map_err(|e| e.to_string())
    }

    fn unwatch(&mut self, _port: u8, id: WatchId) {
        let _ = crate::world::with_world_reported(|w| Ok(w.unwatch(self.kind, id)));
    }

    fn add_entry(
        &mut self,
        _port: u8,
        id: WatchId,
        entry: vg_core::watch::SetEntry,
    ) -> Result<(), String> {
        with_world(|w| {
            w.add_watch_entry(self.kind, id, entry)
                .map_err(|e| eyre!("{e}"))
        })
        .map_err(|e| e.to_string())
    }

    fn remove_entry(&mut self, _port: u8, id: WatchId, payload: u32) {
        let _ =
            crate::world::with_world_reported(|w| Ok(w.remove_watch_entry(self.kind, id, payload)));
    }

    /// This kind's watch wakes, with DM's `vg_entity` value as the source
    /// (the stores report the entity's slot).
    fn take_wakes(&mut self, out: &mut Vec<Wake>) {
        let _ = crate::world::with_world_reported(|w| {
            let mut wakes = Vec::new();
            w.drain_kind_wakes(self.kind, &mut wakes);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            out.extend(wakes.into_iter().filter_map(|wk| {
                let e = w.entities().at(wk.source)?;
                Some(Wake {
                    source: entity::entity_value(e) as u32,
                    ..wk
                })
            }));
            Ok(())
        });
    }
}

// --- Binds -------------------------------------------------------------------------

fn field(v: &HostValue) -> Result<FieldId> {
    FieldId::try_from(whole(v, "field id")?).map_err(|_| eyre!("field id out of range"))
}

fn kind(w: &World, code: &HostValue) -> Result<KindId> {
    let code = whole(code, "kind code")?;
    w.kind_by_code(code)
        .ok_or_else(|| eyre!("no component kind with code {code}"))
}

pub(crate) fn list(values: impl IntoIterator<Item = f32>) -> Result<HostValue> {
    #[cfg(feature = "inproc")]
    {
        crate::arg::number_list(&values.into_iter().collect::<Vec<_>>())
    }
    #[cfg(feature = "byond")]
    {
        let items: Vec<HostValue> = values.into_iter().map(HostValue::from).collect();
        Ok(crate::held::hand_list(&items)?)
    }
}

fn text_list(values: impl IntoIterator<Item = String>) -> Result<HostValue> {
    let items = values
        .into_iter()
        .map(crate::held::Held::new_str)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(crate::held::hand_owned_list(items)?)
}

/// Attaches component `code` to `entity` (0: a new entity), seeded from its
/// defaults with `init` (`[field, value, ...]`) applied as validated
/// writes. Returns the entity handle.
/// @dm-signature (entity: num, code: num, init: list(num)) -> num
#[auxmacros::bind("/proc/vg_component_bind")]
fn component_bind(entity: HostValue, code: HostValue, init: HostValue) -> Result<HostValue> {
    let e = entity::bind_or_reuse(num(&entity)?)?;
    let pairs = if init.is_list() {
        init.held_list()?
    } else {
        HeldList::default()
    };
    let mut values = Vec::with_capacity(pairs.len() / 2);
    for pair in pairs.chunks(2) {
        let [f, v] = pair else {
            bail!("init must be [field, value, ...]");
        };
        values.push((field(f)?, None, f64::from(num(v)?)));
    }
    with_world(|w| {
        let k = kind(w, &code)?;
        w.bind(Some(e), k, &values).map_err(|err| eyre!("{err}"))?;
        w.entities_mut()
            .attach(e, WORLD_DOMAIN, ComponentRef::new(0, e.bits()))
            .map_err(|err| eyre!("{err}"))?;
        Ok(())
    })?;
    Ok(HostValue::from(entity::entity_value(e)))
}

/// [`component_bind`] for many entities in one call and one world lock.
/// `fields` is `[field id, ...]`; `rows` is flat, `stride = length(fields) + 1`
/// values per row: `[entity (0: a new entity), value for each field...]`.
/// Returns the list of entity handles, in row order. One bad row fails the
/// whole call (nothing is half-bound past the failing row).
/// @dm-signature (code: num, fields: list(num), rows: list(num)) -> list
#[auxmacros::bind("/proc/vg_component_bind_list")]
fn component_bind_list(
    code: HostValue,
    fields: HostValue,
    rows: HostValue,
) -> Result<HostValue> {
    let field_ids = fields
        .held_list()?
        .iter()
        .map(field)
        .collect::<Result<Vec<_>>>()?;
    if field_ids.is_empty() {
        bail!("fields must name at least one field");
    }
    let values = rows.held_list()?;
    let stride = field_ids.len() + 1;
    if values.len() % stride != 0 {
        bail!("rows must be flat entity, value... records of {stride} values");
    }
    // Entities are minted before the world is borrowed (as `component_bind` does).
    let entities = values
        .chunks_exact(stride)
        .map(|row| entity::bind_or_reuse(num(&row[0])?))
        .collect::<Result<Vec<_>>>()?;
    let mut handles = Vec::with_capacity(entities.len());
    with_world(|w| {
        let k = kind(w, &code)?;
        for (row, e) in values.chunks_exact(stride).zip(entities.iter().copied()) {
            let mut init = Vec::with_capacity(field_ids.len());
            for (f, v) in field_ids.iter().zip(&row[1..]) {
                init.push((*f, None, f64::from(num(v)?)));
            }
            w.bind(Some(e), k, &init).map_err(|err| eyre!("{err}"))?;
            w.entities_mut()
                .attach(e, WORLD_DOMAIN, ComponentRef::new(0, e.bits()))
                .map_err(|err| eyre!("{err}"))?;
            handles.push(entity::entity_value(e));
        }
        Ok(())
    })?;
    list(handles)
}

/// Detaches one component.
/// @dm-signature (entity: num, code: num) -> null
#[auxmacros::bind("/proc/vg_component_detach")]
fn component_detach(entity: HostValue, code: HostValue) -> Result<HostValue> {
    let e = entity::decode(num(&entity)?)?;
    with_world(|w| {
        let k = kind(w, &code)?;
        w.detach(e, k).map_err(|err| eyre!("{err}"))
    })?;
    Ok(HostValue::null())
}

/// Whether `entity` has component `code` (never a runtime).
/// @dm-signature (entity: num, code: num) -> num
#[auxmacros::bind("/proc/vg_component_has")]
fn component_has(entity: HostValue, code: HostValue) -> Result<HostValue> {
    let Ok(e) = entity::decode(num(&entity)?) else {
        return Ok(HostValue::from(0.0f32));
    };
    let has = with_world(|w| Ok(kind(w, &code).is_ok_and(|k| w.has(e, k))))?;
    Ok(HostValue::from(if has { 1.0f32 } else { 0.0 }))
}

/// One field (element `index` of an array field; 0 otherwise).
/// @dm-signature (entity: num, code: num, field_id: num, index: num) -> num
#[auxmacros::bind("/proc/vg_component_get")]
fn component_get(
    entity: HostValue,
    code: HostValue,
    field_id: HostValue,
    index: HostValue,
) -> Result<HostValue> {
    let e = entity::decode(num(&entity)?)?;
    let f = field(&field_id)?;
    let i = if index.is_null() {
        0
    } else {
        whole(&index, "index")? as usize
    };
    #[allow(clippy::cast_possible_truncation)]
    let v = with_world(|w| {
        let k = kind(w, &code)?;
        w.get(e, k, f, i).map_err(|err| eyre!("{err}"))
    })? as f32;
    Ok(HostValue::from(v))
}

/// Several fields in one call (a query group): one number per field id.
/// @dm-signature (entity: num, code: num, fields: list(num)) -> list
#[auxmacros::bind("/proc/vg_component_get_many")]
fn component_get_many(
    entity: HostValue,
    code: HostValue,
    fields: HostValue,
) -> Result<HostValue> {
    let e = entity::decode(num(&entity)?)?;
    let ids = fields
        .held_list()?
        .iter()
        .map(field)
        .collect::<Result<Vec<_>>>()?;
    let values = with_world(|w| {
        let k = kind(w, &code)?;
        ids.iter()
            .map(|&f| {
                #[allow(clippy::cast_possible_truncation)]
                w.get(e, k, f, 0)
                    .map(|v| v as f32)
                    .map_err(|err| eyre!("{err}"))
            })
            .collect::<Result<Vec<f32>>>()
    })?;
    list(values)
}

/// A validated write (`index` < 0 or null: the whole field). Returns the
/// value DM now reads back.
/// @dm-signature (entity: num, code: num, field_id: num, index: num, value: num) -> num
#[auxmacros::bind("/proc/vg_component_set")]
fn component_set(
    entity: HostValue,
    code: HostValue,
    field_id: HostValue,
    index: HostValue,
    value: HostValue,
) -> Result<HostValue> {
    let e = entity::decode(num(&entity)?)?;
    let f = field(&field_id)?;
    let i = if index.is_null() || num(&index)? < 0.0 {
        None
    } else {
        Some(whole(&index, "index")? as usize)
    };
    let v = f64::from(num(&value)?);
    #[allow(clippy::cast_possible_truncation)]
    let stored = with_world(|w| {
        let k = kind(w, &code)?;
        w.set(e, k, f, i, v).map_err(|err| eyre!("{err}"))?;
        w.get(e, k, f, i.unwrap_or(0)).map_err(|err| eyre!("{err}"))
    })? as f32;
    Ok(HostValue::from(stored))
}

/// Take reconciliation on a conserved field: adds `delta` to the owner's
/// current value. Returns the shortfall of a removal.
/// @dm-signature (entity: num, code: num, field_id: num, index: num, delta: num) -> num
#[auxmacros::bind("/proc/vg_component_adjust")]
fn component_adjust(
    entity: HostValue,
    code: HostValue,
    field_id: HostValue,
    index: HostValue,
    delta: HostValue,
) -> Result<HostValue> {
    let e = entity::decode(num(&entity)?)?;
    let f = field(&field_id)?;
    let i = if index.is_null() {
        0
    } else {
        whole(&index, "index")? as usize
    };
    let d = f64::from(num(&delta)?);
    let shortfall = with_world(|w| {
        let k = kind(w, &code)?;
        w.adjust(e, k, f, i, d).map_err(|err| eyre!("{err}"))
    })?;
    Ok(HostValue::from(shortfall))
}

/// Pacing: feeds `seconds` of game time to the world's pacer and runs a
/// step when one is owed. The pipe devices' jobs are staged only when a step is due and written back after it;
/// returns the report of the step (`device handle, moles, power_w, target_reached` per device that moved gas or
/// drew power). With `force`, a step runs now whatever the pacer owes (a deterministic step for a test that built
/// a device by hand). Driven by [`crate::frame`] only.
pub(crate) fn pace(seconds: f64, force: bool) -> Result<Vec<f32>> {
    // The heat exchange law reads the mixture probes only when a step runs: building them walks every gas coupling
    // and loads its mixture, so a frame that only advances the pacer (most of them: the step is PIPE_DEVICE_PERIOD,
    // the frame a tick) skips it.
    let due = force || with_world(|w| Ok(w.step_due(Seconds(seconds))))?;
    let mut lap = PaceLaps::start();
    let probes = due.then(crate::heat::mixture_probes);
    lap.lap("pace_probes");
    with_world(|w| {
        if let Some(probes) = probes {
            w.set_global(probes).map_err(|e| eyre!("{e}"))?;
        }
        if due {
            crate::pipes::stage_devices(w)?;
        }
        lap.lap("pace_stage");
        if force {
            w.step_blocking();
            lap.lap("pace_forced_wait");
        } else {
            // A pending worker frame defers dispatch instead of blocking.
            // Distinguish these ticks from completed steps in slow-frame traces.
            if !w.tick(Seconds(seconds)) && due {
                lap.lap("pace_deferred");
                crate::metrics::registry().counter("frame.deferred_steps").inc();
            } else {
                lap.lap(if due { "pace_step" } else { "pace_tick" });
            }
        }
        let applied = if due {
            crate::pipes::apply_devices(w)
        } else {
            Vec::new()
        };
        lap.lap("pace_apply");
        Ok(applied)
    })
    .inspect(|_| {
        report_new_frame_panics();
        if due {
            // The heat network's edges, over the world time since their last step (exact for any interval).
            if let Ok((now, dt)) = with_world(|w| Ok((w.now(), w.dt().0))) {
                crate::heat_net::step(now, dt);
            }
        }
    })
}

/// Cumulative wall time of the parts of [`pace`] (`frame.us.pace_*`): the world's tick bookkeeping on frames that
/// step nothing, the step itself, and the per-step staging around it.
struct PaceLaps(std::time::Instant);

impl PaceLaps {
    fn start() -> Self {
        Self(std::time::Instant::now())
    }

    fn lap(&mut self, part: &'static str) {
        let now = std::time::Instant::now();
        #[allow(clippy::cast_possible_truncation)]
        crate::frame::trace_lap(part, (now - self.0).as_micros() as u64);
        self.0 = now;
    }
}

/// Changes the world's step length (the gas publication cadence: a rupture asks
/// for a short step for a while, the last grant to expire restores the default).
/// Every law integrates the new `dt` from the next step on. Returns the step
/// length now in effect, in seconds; a non-finite or non-positive `seconds` is
/// refused and the current length is returned.
/// @dm-health returns num
/// @dm-signature (seconds: num) -> num
#[auxmacros::bind("/proc/vg_world_set_dt")]
fn world_set_dt(seconds: HostValue) -> Result<HostValue> {
    let s = f64::from(num(&seconds)?);
    let now = with_world(|w| {
        let _ = w.set_dt(Seconds(s));
        Ok(w.dt().0)
    })?;
    #[allow(clippy::cast_possible_truncation)]
    Ok(HostValue::from(now as f32))
}

/// Every typed event since the last call, as `vg_core::event`'s wire form
/// (`header, entity, len, payload...` per record). Taken by
/// [`crate::frame`], which turns each into a NOTICE record.
pub(crate) fn take_events() -> Result<Vec<f32>> {
    let mut events = with_world(|w| Ok(w.drain_events()))?;
    crate::heat::apply_mixture_heat(&events);
    Ok(events.take())
}

/// Conservation violations since the last call, as text (empty: none).
/// @dm-signature () -> list
#[auxmacros::bind("/proc/vg_world_violations")]
fn world_violations() -> Result<HostValue> {
    let v = with_world(|w| Ok(w.violations()))?;
    text_list(v.into_iter().map(|v| v.to_string()))
}

/// Per-law statistics, as `name phase stepped awake` lines.
/// @dm-signature () -> list
#[auxmacros::bind("/proc/vg_world_laws")]
fn world_laws() -> Result<HostValue> {
    let stats = with_world(|w| Ok(w.law_stats()))?;
    text_list(stats.into_iter().map(|s| {
        format!(
            "{} {:?} stepped={} awake={}",
            s.name, s.phase, s.stepped, s.awake
        )
    }))
}

/// Sizes the world's one grid (every per-turf field: turf gas, solid heat)
/// for the map, `(maxx, maxy, maxz)`. Builds the world on the first call
/// (or while the grid is still the 2x2x2 placeholder); once the world holds
/// state, a later call is a no-op and cells past the z headroom are ignored
/// (rebuilding would wipe every other domain's state to grow the grid).
/// @dm-signature (max_x: num, max_y: num, max_z: num) -> null
#[auxmacros::bind("/proc/auxmos_configure_world")]
fn configure_world(max_x: HostValue, max_y: HostValue, max_z: HostValue) -> Result<HostValue> {
    let max_x = whole(&max_x, "max_x")?.max(1);
    let max_y = whole(&max_y, "max_y")?.max(1);
    let max_z = whole(&max_z, "max_z")?.max(1);
    configure_dims(max_x, max_y, max_z)?;
    Ok(HostValue::null())
}

/// [`configure_world`]'s rules. The first real size builds the world; later calls are fine while they keep the plane
/// size and stay inside the z capacity it was built with (`increment_max_z`, SSair's re-check). Anything else used to be
/// a silent no-op that left gas handles or cells missing; it is an error now.
fn configure_dims(max_x: u32, max_y: u32, max_z: u32) -> Result<()> {
    crate::gas::mix::check_turf_cells(max_x, max_y, max_z)?;
    let dims = GridDims::new(max_x, max_y, z_capacity(max_z))
        .ok_or_else(|| eyre!("grid {max_x}x{max_y}x{max_z} does not fit a u32 index"))?;
    let built = WORLD.with_borrow(|w| {
        w.as_ref()
            .and_then(|w| w.grid().ok().map(|g| g.dims()))
            .filter(|d| *d != GridDims::new(2, 2, 2).expect("fits"))
    });
    match built {
        None => {
            eprintln!(
                "verdigris: world configured for {max_x}x{max_y}x{max_z} (z capacity {})",
                dims.max_z()
            );
            PENDING_DIMS.with(|d| d.set(dims));
            reset()
        }
        Some(have) if have.max_x() == max_x && have.max_y() == max_y && max_z <= have.max_z() => {
            Ok(())
        }
        Some(have) => Err(eyre!(
            "vg_configure_world({max_x}, {max_y}, {max_z}) after the world was built for {}x{}x{} (z capacity): the native tables are sized once per world",
            have.max_x(),
            have.max_y(),
            have.max_z()
        )),
    }
}

/// Runs `steps` world steps now, each waiting for its worker frame
/// (deterministic, no pacing: tests and admin tools).
/// @dm-signature (steps: num) -> null
#[auxmacros::bind("/proc/world_run_steps")]
fn world_run_steps(steps: HostValue) -> Result<HostValue> {
    let n = whole(&steps, "steps")?.min(100_000);
    crate::frame::note_steps(n as u64);
    for _ in 0..n {
        let probes = crate::heat::mixture_probes();
        with_world(|w| {
            w.set_global(probes).map_err(|e| eyre!("{e}"))?;
            w.step_blocking();
            Ok(())
        })?;
        let (now, dt) = with_world(|w| Ok((w.now(), w.dt().0)))?;
        crate::heat_net::step(now, dt);
    }
    Ok(HostValue::null())
}

/// Host shutdown (`world/Del()`): waits for the running frame, drops the
/// world (joining the frame threads) and joins the job threads, so no
/// verdigris thread outlives the DLL. Every later world call fails.
pub fn shutdown() {
    if let Some(mut w) = WORLD.with_borrow_mut(Option::take) {
        w.shutdown();
        drop(w);
    }
    vg_gas::gate::reset_custom();
    SHUT_DOWN.with(|s| s.set(true));
    #[cfg(windows)]
    crate::frame::stop_address_sampler();
    crate::jobs::shutdown();
    crate::log_writer::stop();
}

/// Undoes [`shutdown`] for a new `world/New()`. BYOND keeps the library
/// loaded across a soft reboot (`world.Reboot()`) but runs `world/Del()`, so
/// without this every world call after a reboot fails. The world itself is
/// rebuilt lazily on first use.
///
/// # Errors
/// If the job threads cannot be restarted.
pub fn revive() -> Result<()> {
    SHUT_DOWN.with(|s| s.set(false));
    crate::jobs::reset();
    crate::jobs::restart()
}

/// @dm-signature () -> null
#[auxmacros::bind("/proc/vg_shutdown")]
fn world_shutdown() -> Result<HostValue> {
    shutdown();
    Ok(HostValue::null())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_joins_the_threads_and_refuses_later_calls() {
        with_world(|w| {
            w.step_blocking();
            Ok(())
        })
        .unwrap();
        shutdown();
        assert!(WORLD.with_borrow(Option::is_none));
        assert!(
            with_world(|_| Ok(())).is_err(),
            "the world was rebuilt after shutdown"
        );
        revive().unwrap();
        with_world(|w| {
            w.step_blocking();
            Ok(())
        })
        .expect("a revived world (soft reboot) runs again");
    }

    #[test]
    fn configure_refuses_a_map_without_gas_handles_and_a_changed_size() {
        assert!(
            configure_dims(4096, 4096, 2).is_err(),
            "more turfs than gas handles"
        );
        reset().unwrap();
        crate::section_view::refuse_write(&WORLD).with_borrow_mut(|w| *w = None);
        configure_dims(20, 20, 3).unwrap();
        configure_dims(20, 20, 4).expect("growing z inside the capacity is fine");
        let e = configure_dims(30, 20, 3).unwrap_err().to_string();
        assert!(e.contains("sized once"), "{e}");
        assert!(configure_dims(20, 20, 100_000).is_err());
    }

    #[test]
    fn a_best_effort_failure_is_reported_with_its_site_and_not_after_shutdown() {
        REPORTED.with_borrow_mut(Vec::clear);
        let r: Option<()> = with_world_reported(|_| Err(eyre!("boom")));
        assert!(r.is_none());
        let reported = REPORTED.with_borrow(Clone::clone);
        assert_eq!(reported.len(), 1, "{reported:?}");
        assert!(
            reported[0].contains("boom") && reported[0].contains("world.rs"),
            "{}",
            reported[0]
        );
        assert_eq!(with_world_reported(|_| Ok(5)), Some(5));
        shutdown();
        let _ = with_world_reported(|_| Ok(()));
        assert_eq!(
            REPORTED.with_borrow(Vec::len),
            1,
            "a shut-down world is not an error to report"
        );
        revive().unwrap();
    }
}

/// The size in bytes of a file, from its metadata: no read. Null when the file does not exist. The build-time map template
/// bounds (`build_time_template_bounds()`) check by size that a map is the one the build measured, without loading it.
/// @dm-signature (path: text) -> num
#[auxmacros::bind("/proc/vg_file_size")]
fn file_size(path: HostValue) -> Result<HostValue> {
    let path = path.get_string()?;
    #[allow(clippy::cast_precision_loss)]
    Ok(std::fs::metadata(&path)
        .map_or_else(|_| HostValue::null(), |m| HostValue::from(m.len() as f32)))
}

#[cfg(feature = "inproc")]
#[path = "network_checkpoint.rs"]
pub mod checkpoint;

/// Complete pending worker writes before the next recorded host call.
#[cfg(feature = "inproc")]
pub fn checkpoint_barrier() {
    crate::section_view::refuse_write(&WORLD).with_borrow_mut(|world| {
        if let Some(w) = world.as_mut() {
            w.checkpoint_barrier();
        }
    });
}
