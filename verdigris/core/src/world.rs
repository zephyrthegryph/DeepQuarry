//! The driver (`rust_architecture.md` §4.2–§4.9): **one** `World` per DLL.
//!
//! A domain registers declarations and laws with a [`WorldBuilder`]:
//!
//! ```ignore
//! let mut b = WorldBuilder::new(WorldConfig::default());
//! b.add_component::<Apc>();
//! b.add_network::<Cables>(Ownership::Main);
//! b.add_law::<ApcTick>();
//! b.add_law::<PowerBalance>().after::<ApcTick>();
//! b.conserve("energy", Tolerance::default());
//! let mut world = b.build()?;
//! ```
//!
//! and nothing else: no domain constructs a `Sim`, paces itself, keeps a
//! key/handle table, diffs display state or encodes a list for DM.
//!
//! # What the world owns
//!
//! - **Identity**: the one [`EntityTable`]. Every component row is indexed
//!   by its entity's slot ([`crate::store`]).
//! - **Stores**: one per component kind, in the phase its [`Ownership`]
//!   names. Worker kinds are domains of the one [`Sim`]; main kinds live on
//!   the main thread.
//! - **Networks** ([`NetworkHost`]) and **globals**, each in one phase.
//! - **Pacing**: the only [`Pacer`] (fixed dt, idle skip, backlog cap).
//! - **Laws**: compiled into [`Task`]s per phase, in declared order, with
//!   their read/write sets from their [`Query`] types, iterating only awake
//!   items ([`Activity`], `Settle::Sleep`, timers, wakes), on their
//!   [`Period`](crate::law::Period).
//! - **Events**: every law's typed events, concatenated into one wire list
//!   ([`World::drain_events`]).
//! - **Watches**: every component kind is watchable ([`World::watch`]);
//!   fired wakes are drained with [`World::drain_wakes`].
//! - **Conservation**: declared quantities are summed over every conserved
//!   component field, network payload and registered source after each
//!   frame and checked against the sources/sinks laws recorded plus DM's
//!   writes (crossings), per phase ([`World::violations`]).
//!
//! # One step
//!
//! [`World::tick`] (called once per DM tick) reclaims a finished frame,
//! pins every worker kind's newest view, collects the finished frame's
//! events, wakes and violations, feeds the elapsed time to the pacer, and,
//! if a step is owed and no frame is running, runs the **main phase**
//! (network commits, main-owned laws, main watches and conservation)
//! synchronously and dispatches the **worker phase** frame on the pool. The
//! two phases run in lockstep, one step per tick at most; DM never waits.

mod subscriptions;

/// A deferred write to a worker global ([`World::set_global`]).
type GlobalWrite = Box<dyn FnOnce(&mut Resources) + Send>;

pub use subscriptions::Subscription;

use std::any::{Any, TypeId};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::activity::Activity;
use crate::channel::{ChannelInfo, Channels, channel_infos, validate_channels};
use crate::component::{Component, ComponentError, FieldId, FieldRole, Ownership, Schema};
use crate::conservation::{Conserved, Ledger, Tolerance, Totals, Violation};
use crate::entity::{EntityError, EntityId, EntityTable};
use crate::event::EventSink;
use crate::field::law::FieldIds;
use crate::field::{FieldConfig, FieldKey, FieldKind};
use crate::frame::{FrameInfo, Ref, Res, ResourceId, Resources, Task, TaskCtx, run_sequential};
use crate::grid::{Grid, GridDims};
use crate::law::{Effects, Law, LawCtx, OrderCycle, Pacer, Settle, order_laws};
use crate::network::{NetworkHost, NetworkKind, RegionEvent, host::Transition};
use crate::outbox::{EventKind, Lane, Outbox, Subscriber, Wake, WatchId};
use crate::owner::{Applied, Domain, DomainKey, DomainState, PortError};
use crate::query::{
    Access, Anchor, At, Catalog, ColumnSource, FrameData, Item, LawError, Phase, Query, QueryInit,
    RowsFn, WriteQuery,
};
use crate::sim::{BuildError, Sim, SimBuilder, SimConfig, WatchKey};
use crate::store::{MainKind, WorkerKind, kind_layout};
use crate::units::Seconds;
use crate::watch::{Cond, SetEntry, WatchError, WatchPort, WatchState};

/// A registered component kind, by registration order.
pub type KindId = u16;

/// The code DM uses for a kind: `domain << 8 | kind`.
#[must_use]
pub const fn kind_code(domain: u8, kind: u16) -> u32 {
    ((domain as u32) << 8) | (kind as u32 & 0xff)
}

/// World options.
#[derive(Clone, Debug)]
pub struct WorldConfig {
    /// Simulated seconds per step.
    pub dt: Seconds,
    /// Pacer batch limit. The asynchronous world dispatches at most one
    /// frame per tick and preserves the remaining elapsed seconds.
    pub backlog_cap: u32,
    pub sim: SimConfig,
    /// Sum and check declared conserved quantities after every step. On in
    /// debug and test builds by default: the sums visit every conserved row.
    pub check_conservation: bool,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            dt: Seconds(1.0),
            backlog_cap: 2,
            sim: SimConfig::default(),
            check_conservation: cfg!(debug_assertions),
        }
    }
}

/// Why a world call failed.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldError {
    Entity(EntityError),
    Component(ComponentError),
    /// No kind is registered under that id or code.
    NoKind(u32),
    Watch(WatchError),
    Port(PortError),
    /// The data is owned by a worker frame and cannot be borrowed directly.
    WorkerOwned(&'static str),
}

impl fmt::Display for WorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entity(e) => write!(f, "{e}"),
            Self::Component(e) => write!(f, "{e}"),
            Self::NoKind(k) => write!(f, "no component kind {k}"),
            Self::Watch(e) => write!(f, "{e}"),
            Self::Port(e) => write!(f, "{e}"),
            Self::WorkerOwned(what) => {
                write!(f, "{what} is worker-owned; edit it through the queued path")
            }
        }
    }
}

impl std::error::Error for WorldError {}

impl From<EntityError> for WorldError {
    fn from(e: EntityError) -> Self {
        Self::Entity(e)
    }
}
impl From<ComponentError> for WorldError {
    fn from(e: ComponentError) -> Self {
        Self::Component(e)
    }
}
impl From<WatchError> for WorldError {
    fn from(e: WatchError) -> Self {
        Self::Watch(e)
    }
}
impl From<PortError> for WorldError {
    fn from(e: PortError) -> Self {
        Self::Port(e)
    }
}

/// Why [`WorldBuilder::build`] failed.
#[derive(Debug)]
pub enum WorldBuildError {
    Law(LawError),
    Sim(BuildError),
}

impl fmt::Display for WorldBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Law(e) => write!(f, "{e}"),
            Self::Sim(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for WorldBuildError {}

impl From<LawError> for WorldBuildError {
    fn from(e: LawError) -> Self {
        Self::Law(e)
    }
}
impl From<BuildError> for WorldBuildError {
    fn from(e: BuildError) -> Self {
        Self::Sim(e)
    }
}

// --- Per-phase driver resources ---------------------------------------------

/// Entities woken for the coming step, by slot index: binds, DM writes and
/// laws' [`LawCtx::wake_entity`]. Every row law reads it and wakes the ones
/// it holds.
#[derive(Debug, Default)]
pub struct FrameWakes {
    pub entities: Vec<u32>,
}

/// What a phase's step produced for the main thread.
#[derive(Debug, Default)]
pub struct FrameOut {
    pub events: EventSink,
    pub violations: Vec<Violation>,
}

/// A `ThresholdSet` entry crossing (`vg_core::watch`'s `Cond::ThresholdSet`,
/// `rust_architecture.md` §4.8): a component or field kind's own
/// [`Outbox`] carries these as plain [`crate::outbox::Event`]s alongside
/// its wakes, and [`World::drain_threshold_crossings`] is where they
/// finally surface to DM -- the driver did not thread them through before
/// (only wakes), so a `ThresholdSet` watch would fire its wake but its
/// payload/entered/generation had nowhere to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ThresholdCrossing {
    /// The watch's own table index (as in [`Wake::watch`]'s `index`; not
    /// generation-checked here, same as a `Wake` -- a caller matching this
    /// against a still-registered watch, as `crate::outbox::Event::key` for
    /// `EventKind::ThresholdCrossed`, must drop one for a watch it no
    /// longer owns).
    pub watch: u32,
    pub payload: u32,
    pub entered: bool,
    pub generation: u32,
}

fn push_crossings(events: &[crate::outbox::Event], out: &mut Vec<ThresholdCrossing>) {
    out.extend(
        events
            .iter()
            .filter(|e| e.kind == EventKind::ThresholdCrossed)
            .map(|e| ThresholdCrossing {
                watch: e.key,
                payload: e.extra,
                entered: e.value > 0.5,
                generation: e.generation,
            }),
    );
}

/// Per-phase conservation state.
#[derive(Default)]
struct Conservation {
    ledger: Ledger,
    totals: Totals,
    /// Cumulative crossings seen so far, by `(kind index, quantity)`.
    seen: Vec<((usize, &'static str), f64)>,
    declared: Vec<(&'static str, Tolerance)>,
}

impl Conservation {
    fn credit_crossings(&mut self, kind: usize, cumulative: &[(&'static str, f64)]) {
        for &(name, total) in cumulative {
            let key = (kind, name);
            let last = match self.seen.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => std::mem::replace(v, total),
                None => {
                    self.seen.push((key, total));
                    0.0
                }
            };
            let delta = total - last;
            if delta != 0.0 {
                self.ledger.source(name, delta);
            }
        }
    }
}

/// One law's worker-side state.
#[derive(Default)]
struct LawState {
    activity: Activity,
    /// Network anchors: the revision each item last ran at, by slot index.
    seen: Vec<u64>,
    /// `(simulated microseconds due, item)`.
    timers: BinaryHeap<Reverse<(u64, u32)>>,
    fx: Effects,
    items: Vec<Item>,
    scratch: Vec<u32>,
    /// Items stepped in the last run.
    stepped: u32,
}

/// A law's per-run statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LawStats {
    pub name: &'static str,
    pub phase: Phase,
    /// Items stepped in the law's last run.
    pub stepped: u32,
    /// Items awake now.
    pub awake: u32,
}

/// Network slot index of an anchor item (raw handles carry 20 index bits;
/// entity indices have 19, so this is the identity for rows).
const fn slot_of(index: u32) -> u32 {
    index & ((1 << crate::slot::INDEX_BITS) - 1)
}

#[derive(Clone, Copy)]
enum PlanAnchor {
    Rows {
        rows: ResourceId,
        get: RowsFn,
    },
    Network {
        host: ResourceId,
        list: crate::query::ListFn,
        revision: crate::query::RevFn,
    },
    Cells {
        state: ResourceId,
        list: crate::query::ListFn,
        also: Option<(ResourceId, crate::query::ListFn)>,
    },
    Global,
}

#[allow(clippy::too_many_lines)]
fn law_task<L: Law>(
    anchor: PlanAnchor,
    access: Access,
    r_state: <L::Reads as Query>::State,
    w_state: <L::Writes as Query>::State,
    state: Res<LawState>,
    wakes: Res<FrameWakes>,
    clock: Arc<StepClock>,
) -> Task
where
    L::Reads: Query,
    L::Writes: WriteQuery,
{
    let period = L::PERIOD.frames();
    let mut task_access = access.clone();
    task_access.write(state.id());
    task_access.read(wakes.id());
    let run = move |ctx: &TaskCtx<'_>| {
        // One dt and one now for the whole step: the clock only moves
        // between steps (`World::set_dt`).
        let base_dt = clock.dt();
        let law_dt = Seconds(base_dt * f64::from(period));
        let now = clock.time();
        let now_us = to_micros(now);
        let woken = ctx.read(wakes);
        let mut guard = ctx.write(state);
        let ls = &mut *guard;
        let mut frame = FrameData::lock(ctx, &access);
        while let Some(&Reverse((due, item))) = ls.timers.peek() {
            if due > now_us {
                break;
            }
            ls.timers.pop();
            ls.activity.wake_grow(slot_of(item));
        }
        ls.stepped = 0;
        let step_one = |ls: &mut LawState,
                        frame: &mut FrameData<'_>,
                        at: At,
                        entity_value: f32|
         -> Option<Settle> {
            let reads = <L::Reads as Query>::fetch(&r_state, frame, at)?;
            let mut writes = <L::Writes as Query>::fetch(&w_state, frame, at)?;
            ls.fx.begin(at.index, entity_value, now);
            let settle = {
                let mut lc = LawCtx::new(&reads, &mut writes, &mut ls.fx);
                L::step(&mut lc, law_dt)
            };
            writes.write(&w_state, frame, at);
            ls.stepped += 1;
            Some(settle)
        };
        match anchor {
            PlanAnchor::Rows { rows, get } => {
                {
                    let held = get(&frame, rows);
                    for &e in &woken.entities {
                        if held.contains(e) {
                            ls.activity.wake_grow(e);
                        }
                    }
                    ls.scratch.clear();
                    ls.scratch.extend(ls.activity.iter());
                    ls.items.clear();
                    for &i in &ls.scratch {
                        ls.items.push(Item {
                            at: At {
                                index: i,
                                entity: Some(i),
                            },
                            revision: u64::from(held.contains(i)),
                            entity_value: held.entity_value(i),
                        });
                    }
                }
                let items = std::mem::take(&mut ls.items);
                for item in &items {
                    let i = item.at.index;
                    if item.revision == 0 {
                        ls.activity.sleep(i);
                        continue;
                    }
                    match step_one(ls, &mut frame, item.at, item.entity_value) {
                        Some(Settle::Active) => {}
                        Some(Settle::Sleep) | None => {
                            ls.activity.sleep(i);
                        }
                    }
                }
                ls.items = items;
            }
            PlanAnchor::Network {
                host,
                list,
                revision,
            } => {
                ls.items.clear();
                list(&frame, host, &mut ls.items);
                let items = std::mem::take(&mut ls.items);
                for item in &items {
                    let slot = slot_of(item.at.index) as usize;
                    if ls.seen.len() <= slot {
                        ls.seen.resize(slot + 1, u64::MAX);
                    }
                    #[allow(clippy::cast_possible_truncation)]
                    let awake = ls.activity.is_awake(slot as u32);
                    if !awake && ls.seen[slot] == item.revision {
                        continue;
                    }
                    let settle = step_one(ls, &mut frame, item.at, item.entity_value);
                    ls.seen[slot] = revision(&frame, host, item.at.index);
                    #[allow(clippy::cast_possible_truncation)]
                    match settle {
                        Some(Settle::Active) => {
                            ls.activity.wake_grow(slot as u32);
                        }
                        Some(Settle::Sleep) | None => {
                            ls.activity.sleep(slot as u32);
                        }
                    }
                }
                ls.items = items;
            }
            PlanAnchor::Cells { state, list, also } => {
                ls.items.clear();
                list(&frame, state, &mut ls.items);
                if let Some((state2, list2)) = also {
                    list2(&frame, state2, &mut ls.items);
                    ls.items.sort_unstable_by_key(|i| i.at.index);
                    ls.items.dedup_by_key(|i| i.at.index);
                }
                let items = std::mem::take(&mut ls.items);
                for item in &items {
                    let _ = step_one(ls, &mut frame, item.at, 0.0);
                }
                ls.items = items;
            }
            PlanAnchor::Global => {
                let _ = step_one(
                    ls,
                    &mut frame,
                    At {
                        index: 0,
                        entity: None,
                    },
                    0.0,
                );
            }
        }
        for i in std::mem::take(&mut ls.fx.wakes) {
            ls.activity.wake_grow(slot_of(i));
        }
        for (at, i) in std::mem::take(&mut ls.fx.timers) {
            // Never earlier than the next step.
            let next = to_micros(now + base_dt).max(now_us + 1);
            ls.timers.push(Reverse((to_micros(at).max(next), i)));
        }
    };
    let mut task = Task::new(L::NAME, run).every(period);
    for id in task_access.reads {
        task = task.reads(id);
    }
    for id in task_access.writes {
        task = task.writes(id);
    }
    task
}

// --- Kinds -------------------------------------------------------------------------

/// The type-erased operations the world performs on one component kind.
trait KindDyn: Any {
    fn name(&self) -> &'static str;
    fn schema(&self) -> Schema;
    fn code(&self) -> u32;
    fn owner(&self) -> Ownership;
    fn column(&self, phase: Phase) -> ColumnSource;
    fn holds(&self, main: &Resources, e: EntityId) -> bool;
    fn bind(
        &mut self,
        sim: &mut Sim,
        main: &mut Resources,
        e: EntityId,
        init: &[(FieldId, Option<usize>, f64)],
    ) -> Result<(), WorldError>;
    fn unbind(&mut self, sim: &mut Sim, main: &mut Resources, e: EntityId);
    fn get(
        &self,
        sim: &Sim,
        main: &Resources,
        e: EntityId,
        field: FieldId,
        index: usize,
    ) -> Result<f64, WorldError>;
    fn set(
        &mut self,
        sim: &mut Sim,
        main: &mut Resources,
        e: EntityId,
        field: FieldId,
        index: Option<usize>,
        value: f64,
    ) -> Result<(), WorldError>;
    fn adjust(
        &mut self,
        sim: &mut Sim,
        main: &mut Resources,
        e: EntityId,
        field: FieldId,
        index: usize,
        delta: f64,
    ) -> Result<f32, WorldError>;
    fn describe(&self, sim: &Sim, main: &Resources, e: EntityId) -> Vec<(String, String)>;
    /// At dispatch: mirror rows (and a main-owned store's snapshot) into
    /// the worker side.
    fn sync(&mut self, main: &mut Resources, worker: &mut Resources);
    /// At the start of a tick: pin the worker view for main-phase readers
    /// and collect fired watch wakes and `ThresholdSet` crossings.
    fn begin_tick(
        &mut self,
        sim: &mut Sim,
        main: &mut Resources,
        wakes: &mut Vec<Wake>,
        crossings: &mut Vec<ThresholdCrossing>,
    );
    /// After the main phase: evaluate main-owned watches.
    fn after_main(
        &mut self,
        main: &Resources,
        wakes: &mut Vec<Wake>,
        crossings: &mut Vec<ThresholdCrossing>,
    );
    fn channels(&self) -> Vec<ChannelInfo>;
    fn watch(
        &mut self,
        sim: &mut Sim,
        sub: Subscriber,
        lane: Lane,
        cond: &Cond,
    ) -> Result<WatchId, WorldError>;
    fn unwatch(&mut self, sim: &mut Sim, id: WatchId) -> Result<(), WorldError>;
    /// Adds (or replaces, by payload) an entry of a `ThresholdSet` watch.
    fn add_entry(&mut self, sim: &mut Sim, id: WatchId, entry: SetEntry) -> Result<(), WorldError>;
    /// Removes a `ThresholdSet` entry.
    fn remove_entry(&mut self, sim: &mut Sim, id: WatchId, payload: u32) -> Result<(), WorldError>;
    fn as_any(&self) -> &dyn Any;
    #[cfg(feature = "serde")]
    fn as_kind_mut(&mut self) -> &mut dyn Any;
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(bound(serialize = "C: serde::Serialize", deserialize = "C: serde::Deserialize<'de>")))]
struct MainWatches<C: Component> {
    state: WatchState<C::Kind>,
    port: WatchPort<C::Kind>,
    out: Outbox<C>,
}

struct KindEntry<C: Component> {
    main: Res<MainKind<C>>,
    worker: Res<WorkerKind<C>>,
    /// Worker-owned kinds: the domain in the one `Sim`.
    domain: Option<DomainKey<C::Kind>>,
    worker_watches: Option<WatchKey<C::Kind>>,
    main_watches: Option<MainWatches<C>>,
}

/// Applies a DM command to one row of kind `C` (either owner).
fn submit_row<C: Component>(
    main_res: Res<MainKind<C>>,
    domain: Option<DomainKey<C::Kind>>,
    sim: &mut Sim,
    main: &mut Resources,
    e: EntityId,
    cmd: &<C::Kind as Domain>::Command,
) -> Result<Applied, WorldError> {
    if !main.get(main_res).rows.holds(e) {
        return Err(ComponentError::Missing { kind: C::NAME }.into());
    }
    match domain {
        Some(key) => Ok(sim.port(key).submit(e.index(), cmd.clone())?),
        None => main
            .get_mut(main_res)
            .apply(e.index(), cmd)
            .ok_or(ComponentError::Missing { kind: C::NAME }.into()),
    }
}

impl<C: Component> KindEntry<C> {
    fn value(&self, sim: &Sim, main: &Resources, e: EntityId) -> Result<C, WorldError> {
        let mk = main.get(self.main);
        if !mk.rows.holds(e) {
            return Err(ComponentError::Missing { kind: C::NAME }.into());
        }
        match self.domain {
            Some(key) => sim
                .port_ref(key)
                .read(e.index())
                .ok_or(WorldError::Port(PortError::OutOfRange(e.index()))),
            None => mk
                .get(e.index())
                .ok_or(ComponentError::Missing { kind: C::NAME }.into()),
        }
    }
}

impl<C: Component> KindDyn for KindEntry<C> {
    fn name(&self) -> &'static str {
        C::NAME
    }
    fn schema(&self) -> Schema {
        Schema::of::<C>()
    }
    fn code(&self) -> u32 {
        kind_code(C::DOMAIN_ID, C::KIND)
    }
    fn owner(&self) -> Ownership {
        C::OWNER
    }
    fn column(&self, phase: Phase) -> ColumnSource {
        match (C::OWNER, phase, self.domain) {
            (Ownership::Worker, Phase::Worker, Some(key)) => ColumnSource::WorkerStore {
                store: key.state().id(),
                rows: self.worker.id(),
            },
            (Ownership::Worker, _, _) => ColumnSource::View {
                kind: self.main.id(),
            },
            (Ownership::Main, Phase::Main, _) => ColumnSource::MainStore {
                kind: self.main.id(),
            },
            (Ownership::Main, Phase::Worker, _) => ColumnSource::Snapshot {
                rows: self.worker.id(),
            },
        }
    }
    fn holds(&self, main: &Resources, e: EntityId) -> bool {
        main.get(self.main).rows.holds(e)
    }
    fn bind(
        &mut self,
        sim: &mut Sim,
        main: &mut Resources,
        e: EntityId,
        init: &[(FieldId, Option<usize>, f64)],
    ) -> Result<(), WorldError> {
        let mut value = C::default();
        for &(field, index, v) in init {
            let cmd = C::set_command(field, index, v)?;
            <C::Kind as Domain>::apply(&mut value, &cmd);
        }
        if let Some(key) = self.domain {
            sim.port(key).put(e.index(), value.clone())?;
        }
        main.get_mut(self.main).bind(e, value);
        Ok(())
    }
    fn unbind(&mut self, sim: &mut Sim, main: &mut Resources, e: EntityId) {
        let mk = main.get_mut(self.main);
        if !mk.rows.holds(e) {
            return;
        }
        mk.unbind(e.index());
        if let Some(key) = self.domain {
            let _ = sim.port(key).take(e.index());
        }
    }
    fn get(
        &self,
        sim: &Sim,
        main: &Resources,
        e: EntityId,
        field: FieldId,
        index: usize,
    ) -> Result<f64, WorldError> {
        self.value(sim, main, e)?
            .get_field(field, index)
            .ok_or(ComponentError::NoField { field }.into())
    }
    fn set(
        &mut self,
        sim: &mut Sim,
        main: &mut Resources,
        e: EntityId,
        field: FieldId,
        index: Option<usize>,
        value: f64,
    ) -> Result<(), WorldError> {
        let cmd = C::set_command(field, index, value)?;
        submit_row::<C>(self.main, self.domain, sim, main, e, &cmd).map(|_| ())
    }
    fn adjust(
        &mut self,
        sim: &mut Sim,
        main: &mut Resources,
        e: EntityId,
        field: FieldId,
        index: usize,
        delta: f64,
    ) -> Result<f32, WorldError> {
        let cmd = C::adjust_command(field, index, delta)?;
        submit_row::<C>(self.main, self.domain, sim, main, e, &cmd).map(|a| a.shortfall)
    }
    fn describe(&self, sim: &Sim, main: &Resources, e: EntityId) -> Vec<(String, String)> {
        let Ok(v) = self.value(sim, main, e) else {
            return Vec::new();
        };
        C::FIELDS
            .iter()
            .enumerate()
            .map(|(i, f)| {
                #[allow(clippy::cast_possible_truncation)]
                let id = i as FieldId;
                let unit = f.unit.map(|u| format!(" {u}")).unwrap_or_default();
                let text = if !f.numeric {
                    "(opaque)".to_owned()
                } else if f.len > 1 {
                    let parts: Vec<String> = (0..usize::from(f.len))
                        .filter_map(|k| v.get_field(id, k))
                        .map(|x| format!("{x}"))
                        .collect();
                    format!("[{}]{unit}", parts.join(", "))
                } else {
                    v.get_field(id, 0)
                        .map_or_else(|| "?".to_owned(), |x| format!("{x}{unit}"))
                };
                let marker = if f.role == FieldRole::Computed {
                    "="
                } else {
                    ""
                };
                (format!("{}{marker}", f.name), text)
            })
            .collect()
    }
    fn sync(&mut self, main: &mut Resources, worker: &mut Resources) {
        let wk = worker.get_mut(self.worker);
        main.get_mut(self.main).sync_worker(wk);
    }
    fn begin_tick(
        &mut self,
        sim: &mut Sim,
        main: &mut Resources,
        wakes: &mut Vec<Wake>,
        crossings: &mut Vec<ThresholdCrossing>,
    ) {
        if let Some(key) = self.domain {
            let view = std::sync::Arc::clone(sim.port_ref(key).pinned());
            main.get_mut(self.main).set_view(view);
            let out = sim.drain(key);
            wakes.extend_from_slice(out.wakes());
            push_crossings(out.events(), crossings);
        }
    }
    fn after_main(
        &mut self,
        main: &Resources,
        wakes: &mut Vec<Wake>,
        crossings: &mut Vec<ThresholdCrossing>,
    ) {
        let Some(w) = &mut self.main_watches else {
            return;
        };
        let mk = main.get(self.main);
        let Some(store) = mk.store() else {
            return;
        };
        w.port.dispatch(&mut w.state);
        w.state.evaluate(store, &mut w.out);
        w.port.filter(&mut w.out);
        wakes.extend_from_slice(w.out.wakes());
        push_crossings(w.out.events(), crossings);
        w.out = Outbox::default();
    }
    fn channels(&self) -> Vec<ChannelInfo> {
        channel_infos::<C::Kind>()
    }
    fn watch(
        &mut self,
        sim: &mut Sim,
        sub: Subscriber,
        lane: Lane,
        cond: &Cond,
    ) -> Result<WatchId, WorldError> {
        if let Some(wk) = self.worker_watches {
            return Ok(sim.watches(wk).watch(sub, lane, cond)?);
        }
        match &mut self.main_watches {
            Some(w) => Ok(w.port.watch(sub, lane, cond)?),
            None => Err(WorldError::Watch(WatchError::BadSubscriber(sub))),
        }
    }
    fn unwatch(&mut self, sim: &mut Sim, id: WatchId) -> Result<(), WorldError> {
        if let Some(wk) = self.worker_watches {
            return Ok(sim.watches(wk).unwatch(id)?);
        }
        match &mut self.main_watches {
            Some(w) => Ok(w.port.unwatch(id)?),
            None => Err(WorldError::Watch(WatchError::StaleWatch(id))),
        }
    }
    fn add_entry(&mut self, sim: &mut Sim, id: WatchId, entry: SetEntry) -> Result<(), WorldError> {
        if let Some(wk) = self.worker_watches {
            return Ok(sim.watches(wk).add_entry(id, entry)?);
        }
        match &mut self.main_watches {
            Some(w) => Ok(w.port.add_entry(id, entry)?),
            None => Err(WorldError::Watch(WatchError::StaleWatch(id))),
        }
    }
    fn remove_entry(&mut self, sim: &mut Sim, id: WatchId, payload: u32) -> Result<(), WorldError> {
        if let Some(wk) = self.worker_watches {
            return Ok(sim.watches(wk).remove_entry(id, payload)?);
        }
        match &mut self.main_watches {
            Some(w) => Ok(w.port.remove_entry(id, payload)?),
            None => Err(WorldError::Watch(WatchError::StaleWatch(id))),
        }
    }
    #[cfg(feature = "serde")]
    fn as_kind_mut(&mut self) -> &mut dyn Any { self }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// --- Networks ------------------------------------------------------------------

trait NetDyn: Any {
    fn phase(&self) -> Phase;
    fn resource(&self) -> ResourceId;
    /// Commits pending topology in `res` (the network's phase resources)
    /// and keeps the transitions for DM.
    fn commit(&mut self, res: &mut Resources);
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

type NetEdit<K> = Box<dyn FnOnce(&mut NetworkHost<K>) + Send>;

struct NetEntry<K: NetworkKind> {
    phase: Phase,
    host: Res<NetworkHost<K>>,
    /// Worker-owned: DM edits queued until the next dispatch.
    queued: Vec<NetEdit<K>>,
    transitions: Vec<Transition>,
    events: Vec<RegionEvent<K>>,
}

impl<K: NetworkKind> NetDyn for NetEntry<K> {
    fn phase(&self) -> Phase {
        self.phase
    }
    fn resource(&self) -> ResourceId {
        self.host.id()
    }
    fn commit(&mut self, res: &mut Resources) {
        let host = res.get_mut(self.host);
        for edit in self.queued.drain(..) {
            edit(host);
        }
        let events = host.commit();
        if !events.is_empty() {
            self.transitions.extend(host.transitions(&events));
            self.events.extend(events);
        }
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

// --- Field watches -------------------------------------------------------------

trait FieldWatchDyn: Any {
    fn field(&self) -> TypeId;
    fn drain(&self, sim: &mut Sim, out: &mut Vec<Wake>, crossings: &mut Vec<ThresholdCrossing>);
    fn watch(
        &self,
        sim: &mut Sim,
        sub: Subscriber,
        lane: Lane,
        cond: &Cond,
    ) -> Result<WatchId, WatchError>;
    fn unwatch(&self, sim: &mut Sim, id: WatchId) -> Result<(), WatchError>;
    fn add_entry(&self, sim: &mut Sim, id: WatchId, entry: SetEntry) -> Result<(), WatchError>;
    fn remove_entry(&self, sim: &mut Sim, id: WatchId, payload: u32) -> Result<(), WatchError>;
    fn channels(&self) -> Vec<ChannelInfo>;
}

struct FieldWatches<K: FieldKind + Channels> {
    key: WatchKey<K>,
}

impl<K: FieldKind + Channels> FieldWatchDyn for FieldWatches<K> {
    fn field(&self) -> TypeId {
        TypeId::of::<K>()
    }
    fn drain(&self, sim: &mut Sim, out: &mut Vec<Wake>, crossings: &mut Vec<ThresholdCrossing>) {
        let o = sim.drain(self.key.domain());
        out.extend_from_slice(o.wakes());
        push_crossings(o.events(), crossings);
    }
    fn watch(
        &self,
        sim: &mut Sim,
        sub: Subscriber,
        lane: Lane,
        cond: &Cond,
    ) -> Result<WatchId, WatchError> {
        sim.watches(self.key).watch(sub, lane, cond)
    }
    fn unwatch(&self, sim: &mut Sim, id: WatchId) -> Result<(), WatchError> {
        sim.watches(self.key).unwatch(id)
    }
    fn add_entry(&self, sim: &mut Sim, id: WatchId, entry: SetEntry) -> Result<(), WatchError> {
        sim.watches(self.key).add_entry(id, entry)
    }
    fn remove_entry(&self, sim: &mut Sim, id: WatchId, payload: u32) -> Result<(), WatchError> {
        sim.watches(self.key).remove_entry(id, payload)
    }
    fn channels(&self) -> Vec<ChannelInfo> {
        channel_infos::<K>()
    }
}

// --- Builder ---------------------------------------------------------------------

type ConserveFn =
    Box<dyn Fn(&FrameData<'_>, &mut Totals, &mut Vec<(usize, &'static str, f64)>) + Send + Sync>;

struct ConserveSource {
    phase: Phase,
    access: Access,
    sum: ConserveFn,
}

/// The world's step clock, shared with every law task: the simulated seconds
/// per step (which [`World::set_dt`] can change between steps) and the
/// simulated time at the start of the step. Written only on the main thread
/// while no frame runs, so a law sees one `dt` and one `now` for a whole step.
#[derive(Debug)]
pub struct StepClock {
    dt_bits: AtomicU64,
    time_bits: AtomicU64,
}

impl StepClock {
    fn new(dt: f64) -> Self {
        Self {
            dt_bits: AtomicU64::new(dt.to_bits()),
            time_bits: AtomicU64::new(0.0f64.to_bits()),
        }
    }

    /// Simulated seconds per step for the step in progress.
    #[must_use]
    pub fn dt(&self) -> f64 {
        f64::from_bits(self.dt_bits.load(Ordering::Acquire))
    }

    /// Simulated time at the start of the step in progress, s.
    #[must_use]
    pub fn time(&self) -> f64 {
        f64::from_bits(self.time_bits.load(Ordering::Acquire))
    }

    fn begin_step(&self, dt: f64) {
        self.dt_bits.store(dt.to_bits(), Ordering::Release);
    }

    fn end_step(&self) {
        let t = self.time() + self.dt();
        self.time_bits.store(t.to_bits(), Ordering::Release);
    }
}

/// Simulated seconds as whole microseconds, the unit law timers are kept in
/// (a step length that changes mid-run cannot be a frame count).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn to_micros(seconds: f64) -> u64 {
    (seconds * 1e6).round().max(0.0) as u64
}

type LawBuildFn = Box<
    dyn for<'a> FnOnce(
        &dyn Catalog,
        &mut PhaseBuild<'a>,
        Arc<StepClock>,
    ) -> Result<(Task, Res<LawState>), LawError>,
>;

type PhaseOfFn = Box<dyn Fn(&WorldBuilder) -> Result<Phase, LawError>>;

struct LawDecl {
    name: &'static str,
    phase_of: PhaseOfFn,
    build: LawBuildFn,
}

/// Where one law's resources and task go while building.
enum Target<'a> {
    Main(&'a mut Resources),
    Worker(&'a mut SimBuilder),
}

/// One phase while building a law.
struct PhaseBuild<'a> {
    phase: Phase,
    target: Target<'a>,
    wakes: Res<FrameWakes>,
}

impl PhaseBuild<'_> {
    fn insert<T: Any + Send + Sync>(&mut self, name: String, value: T) -> Res<T> {
        match &mut self.target {
            Target::Main(m) => m.insert(name, value),
            Target::Worker(s) => s.add_resource(name, value),
        }
    }
}

/// Registers kinds, networks, globals and laws, then builds the [`World`].
pub struct WorldBuilder {
    clock: Arc<StepClock>,
    config: WorldConfig,
    sim: SimBuilder,
    main: Resources,
    kinds: Vec<Box<dyn KindDyn>>,
    kind_types: HashMap<TypeId, KindId>,
    networks: Vec<Box<dyn NetDyn>>,
    net_types: HashMap<TypeId, usize>,
    globals: HashMap<TypeId, (ResourceId, Phase)>,
    fields: HashMap<TypeId, FieldIds>,
    field_watches: Vec<Box<dyn FieldWatchDyn>>,
    laws: Vec<LawDecl>,
    after: Vec<(&'static str, &'static str)>,
    sources: Vec<ConserveSource>,
    declared: Vec<(&'static str, Tolerance)>,
    main_wakes: Res<FrameWakes>,
    worker_wakes: Res<FrameWakes>,
    main_out: Res<FrameOut>,
    worker_out: Res<FrameOut>,
    /// `(main, worker snapshot)`.
    grid: Option<(Res<Grid>, Res<Grid>)>,
}

/// A registered law, for declaring its order.
pub struct LawRef<'a> {
    builder: &'a mut WorldBuilder,
    name: &'static str,
}

impl LawRef<'_> {
    /// This law runs after `A` (in the same phase; across phases the main
    /// phase always runs first).
    #[must_use]
    pub fn after<A: Law>(self) -> Self {
        self.builder.after.push((self.name, A::NAME));
        self
    }

    /// This law runs before `B`.
    #[must_use]
    pub fn before<B: Law>(self) -> Self {
        self.builder.after.push((B::NAME, self.name));
        self
    }
}

struct CatalogView<'a> {
    kinds: &'a [Box<dyn KindDyn>],
    kind_types: &'a HashMap<TypeId, KindId>,
    networks: &'a [Box<dyn NetDyn>],
    net_types: &'a HashMap<TypeId, usize>,
    globals: &'a HashMap<TypeId, (ResourceId, Phase)>,
    fields: &'a HashMap<TypeId, FieldIds>,
    grid: Option<ResourceId>,
}

impl Catalog for CatalogView<'_> {
    fn column(&self, component: TypeId, phase: Phase) -> Option<ColumnSource> {
        let k = *self.kind_types.get(&component)?;
        Some(self.kinds[usize::from(k)].column(phase))
    }
    fn network(&self, kind: TypeId) -> Option<(ResourceId, Phase)> {
        let n = &self.networks[*self.net_types.get(&kind)?];
        Some((n.resource(), n.phase()))
    }
    fn global(&self, ty: TypeId) -> Option<(ResourceId, Phase)> {
        self.globals.get(&ty).copied()
    }
    fn field(&self, field: TypeId) -> Option<FieldIds> {
        self.fields.get(&field).copied()
    }
    fn grid(&self) -> Option<ResourceId> {
        self.grid
    }
}

impl WorldBuilder {
    #[must_use]
    pub fn new(config: WorldConfig) -> Self {
        let mut sim = SimBuilder::new(config.sim.clone());
        let mut main = Resources::new();
        let main_wakes = main.insert("wakes:main", FrameWakes::default());
        let main_out = main.insert("out:main", FrameOut::default());
        let worker_wakes = sim.add_resource("wakes:worker", FrameWakes::default());
        let worker_out = sim.add_resource("out:worker", FrameOut::default());
        Self {
            clock: Arc::new(StepClock::new(config.dt.0)),
            config,
            sim,
            main,
            kinds: Vec::new(),
            kind_types: HashMap::new(),
            networks: Vec::new(),
            net_types: HashMap::new(),
            globals: HashMap::new(),
            fields: HashMap::new(),
            field_watches: Vec::new(),
            laws: Vec::new(),
            after: Vec::new(),
            sources: Vec::new(),
            declared: Vec::new(),
            main_wakes,
            worker_wakes,
            main_out,
            worker_out,
            grid: None,
        }
    }

    /// Registers component `C` like [`add_component`](Self::add_component) and turns on its row write stamps
    /// ([`World::row_stamp`]): for a kind whose rows other code caches results over.
    pub fn add_stamped_component<C: Component>(&mut self) -> KindId {
        let k = self.add_component::<C>();
        let entry = self.kinds[usize::from(k)]
            .as_any()
            .downcast_ref::<KindEntry<C>>()
            .expect("kind type");
        let main = entry.main;
        self.main.get_mut(main).enable_stamps();
        k
    }

    /// Registers component `C` (idempotent). Its rows live in the phase its
    /// `owner` names; every kind is watchable, and conserved fields join
    /// the conservation check of any quantity declared with
    /// [`conserve`](Self::conserve).
    pub fn add_component<C: Component>(&mut self) -> KindId {
        if let Some(&k) = self.kind_types.get(&TypeId::of::<C>()) {
            return k;
        }
        let main = self.main.insert(
            format!("kind:{}", C::NAME),
            MainKind::<C>::new(C::OWNER == Ownership::Main),
        );
        let worker = self
            .sim
            .add_resource(format!("kind:{}", C::NAME), WorkerKind::<C>::default());
        let watchable =
            validate_channels::<C::Kind>().is_ok() && !<C::Kind as Channels>::CHANNELS.is_empty();
        let (domain, worker_watches, main_watches) = match C::OWNER {
            Ownership::Worker => {
                let key = self.sim.add_domain::<C::Kind>(kind_layout());
                let wk = watchable.then(|| self.sim.add_watches(key));
                (Some(key), wk, None)
            }
            Ownership::Main => (
                None,
                None,
                watchable.then(|| MainWatches {
                    state: WatchState::new(kind_layout()),
                    port: WatchPort::new(kind_layout()),
                    out: Outbox::default(),
                }),
            ),
        };
        let kind_index = self.kinds.len();
        if C::OWNER == Ownership::Main && <C::Kind as Domain>::CONSERVES {
            let mut access = Access::default();
            access.read(main.id());
            let main_id = main.id();
            self.sources.push(ConserveSource {
                phase: Phase::Main,
                access,
                sum: Box::new(move |frame, totals, crossings| {
                    let mk = frame.get::<MainKind<C>>(main_id);
                    for i in mk.rows.iter() {
                        if let Some(v) = mk.get_ref(i) {
                            v.conserved(&mut |n, a| totals.add(n, a));
                        }
                    }
                    for &(n, v) in mk.crossings() {
                        crossings.push((kind_index, n, v));
                    }
                }),
            });
        }
        if C::OWNER == Ownership::Worker && <C::Kind as Domain>::CONSERVES {
            let key = domain.expect("worker kind has a domain");
            let mut access = Access::default();
            access.read(key.state().id());
            access.read(worker.id());
            let (store_id, rows_id) = (key.state().id(), worker.id());
            self.sources.push(ConserveSource {
                phase: Phase::Worker,
                access,
                sum: Box::new(move |frame, totals, crossings| {
                    let st = frame.get::<DomainState<C::Kind>>(store_id);
                    let rows = &frame.get::<WorkerKind<C>>(rows_id).rows;
                    for i in rows.iter() {
                        st.store
                            .with(i, |v| v.conserved(&mut |n, a| totals.add(n, a)));
                    }
                    for &(n, v) in st.crossings() {
                        crossings.push((kind_index, n, v));
                    }
                }),
            });
        }
        #[allow(clippy::cast_possible_truncation)]
        let id = self.kinds.len() as KindId;
        self.kinds.push(Box::new(KindEntry::<C> {
            main,
            worker,
            domain,
            worker_watches,
            main_watches,
        }));
        self.kind_types.insert(TypeId::of::<C>(), id);
        id
    }

    /// Registers network kind `K`, owned by `owner`'s phase: a main-owned
    /// network (pipes and cables, which DM edits and reads synchronously)
    /// is committed and stepped on the main thread; a worker-owned one in
    /// frames, with DM edits queued to the next dispatch.
    pub fn add_network<K: NetworkKind>(&mut self, owner: Ownership) {
        if self.net_types.contains_key(&TypeId::of::<K>()) {
            return;
        }
        let phase = Phase::of(owner);
        let name = format!("net:{}", K::NAME);
        let host = match phase {
            Phase::Main => self.main.insert(name, NetworkHost::<K>::new()),
            Phase::Worker => self.sim.add_resource(name, NetworkHost::<K>::new()),
        };
        self.net_types
            .insert(TypeId::of::<K>(), self.networks.len());
        self.networks.push(Box::new(NetEntry::<K> {
            phase,
            host,
            queued: Vec::new(),
            transitions: Vec::new(),
            events: Vec::new(),
        }));
    }

    /// Adds network `K`'s payloads to the conservation check.
    pub fn conserve_network<K: NetworkKind>(&mut self)
    where
        K::Payload: Conserved,
    {
        let Some(&n) = self.net_types.get(&TypeId::of::<K>()) else {
            return;
        };
        let entry = &self.networks[n];
        let (phase, id) = (entry.phase(), entry.resource());
        let mut access = Access::default();
        access.read(id);
        self.sources.push(ConserveSource {
            phase,
            access,
            sum: Box::new(move |frame, totals, _| {
                totals.add_source(frame.get::<NetworkHost<K>>(id));
            }),
        });
    }

    /// Registers a global resource in `owner`'s phase: state a once-per-step
    /// law reads or writes through [`crate::query::Global`] (which needs
    /// `Clone + PartialEq`), or host state the FFI layer keeps in the world
    /// instead of a static ([`World::global_mut`]).
    pub fn add_global<T: Any + Send + Sync>(&mut self, owner: Ownership, value: T) {
        let phase = Phase::of(owner);
        let name = format!("global:{}", std::any::type_name::<T>());
        let id = match phase {
            Phase::Main => self.main.insert(name, value).id(),
            Phase::Worker => self.sim.add_resource(name, value).id(),
        };
        self.globals.insert(TypeId::of::<T>(), (id, phase));
    }

    /// Gives the world its one [`Grid`] (block layers and z links,
    /// `rust_architecture.md` §4.6). DM edits it on the main thread
    /// ([`World::edit_grid`]); worker readers (fields) see a copy-on-write
    /// snapshot taken at each dispatch that follows a change.
    pub fn add_grid(&mut self, dims: GridDims) -> Res<Grid> {
        let main = self.main.insert("grid:main", Grid::new(dims));
        let worker = self.sim.add_resource("grid:worker", Grid::new(dims));
        self.grid = Some((main, worker));
        worker
    }

    /// Registers field kind `K` over the world's grid (its blocked faces
    /// come from layer `K::BLOCK`), with its quantities in the conservation
    /// check when `K::QUANTITY_NAMES` names them.
    ///
    /// # Panics
    /// If no grid was added first ([`add_grid`](Self::add_grid)).
    pub fn add_field<K: FieldKind>(&mut self, config: FieldConfig) -> FieldKey<K> {
        let (_, grid) = self.grid.expect("add_grid before add_field");
        let dims = self.main.get(self.grid.expect("checked").0).dims();
        let key = crate::field::add_clocked_field::<K>(
            &mut self.sim,
            dims,
            config,
            Some(grid),
            Some(self.clock.clone()),
        );
        self.fields.insert(
            TypeId::of::<K>(),
            FieldIds {
                cells: key.cells.state().id(),
                geometry: key.geometry.state().id(),
                state: key.state.id(),
            },
        );
        if !K::QUANTITY_NAMES.is_empty() {
            // Crossings are keyed by source; fields use keys from the top so
            // they never meet a component kind's index.
            let crossing_key = usize::MAX - self.sources.len();
            let (cells, geom, state) = (
                key.cells.state().id(),
                key.geometry.state().id(),
                key.state.id(),
            );
            let mut access = Access::default();
            access.read(cells);
            access.read(geom);
            access.read(state);
            self.sources.push(ConserveSource {
                phase: Phase::Worker,
                access,
                sum: Box::new(move |frame, totals, crossings| {
                    let c = frame.get::<DomainState<K>>(cells);
                    let g = frame.get::<DomainState<crate::field::Geometry<K>>>(geom);
                    let st = frame.get::<crate::field::FieldState<K>>(state);
                    let sums = crate::field::FieldState::<K>::totals(&c.store, &g.store);
                    for ((name, sum), reservoir) in
                        K::QUANTITY_NAMES.iter().zip(sums).zip(st.ledger())
                    {
                        totals.add(name, sum + reservoir);
                    }
                    for &(n, v) in c.crossings() {
                        crossings.push((crossing_key, n, v));
                    }
                }),
            });
        }
        key
    }

    /// Makes field `K`'s cells watchable (conditions over its channels;
    /// cells are `CellId`s): heat's turf temperature watches, gas's turf
    /// thresholds. Fired wakes arrive through [`World::drain_wakes`] with
    /// every other watch's.
    pub fn watch_field<K: FieldKind + Channels>(&mut self, key: FieldKey<K>) {
        let wk = self.sim.add_watches(key.cells);
        self.field_watches
            .push(Box::new(FieldWatches::<K> { key: wk }));
    }

    /// Adds any worker resource that holds conserved quantities (a field's
    /// state, say) to the conservation check.
    pub fn conserve_resource<T: Conserved + Any + Send + Sync>(
        &mut self,
        phase: Phase,
        res: Res<T>,
    ) {
        let mut access = Access::default();
        access.read(res.id());
        let id = res.id();
        self.sources.push(ConserveSource {
            phase,
            access,
            sum: Box::new(move |frame, totals, _| totals.add_source(frame.get::<T>(id))),
        });
    }

    /// Declares a conserved quantity the driver checks after every step
    /// (when [`WorldConfig::check_conservation`] is on).
    pub fn conserve(&mut self, quantity: &'static str, tolerance: Tolerance) -> &mut Self {
        if !self.declared.iter().any(|(n, _)| *n == quantity) {
            self.declared.push((quantity, tolerance));
        }
        self
    }

    /// Registers law `L`. Its phase follows its anchor: the owner of the
    /// component, network or global it iterates. Order within a phase is
    /// registration order unless constrained with
    /// [`LawRef::after`]/[`LawRef::before`].
    pub fn add_law<L: Law>(&mut self) -> LawRef<'_>
    where
        L::Reads: Query,
        L::Writes: WriteQuery,
    {
        let anchor = <L::Writes as Query>::anchor().or_else(<L::Reads as Query>::anchor);
        let phase_of = Box::new(move |b: &WorldBuilder| -> Result<Phase, LawError> {
            let unregistered = |what| LawError::Unregistered { law: L::NAME, what };
            match anchor {
                None => Err(LawError::NoAnchor { law: L::NAME }),
                Some(Anchor::Rows {
                    component, name, ..
                }) => {
                    let k = b
                        .kind_types
                        .get(&component)
                        .ok_or_else(|| unregistered(name))?;
                    Ok(Phase::of(b.kinds[usize::from(*k)].owner()))
                }
                Some(Anchor::Network { kind, name, .. }) => {
                    let n = b.net_types.get(&kind).ok_or_else(|| unregistered(name))?;
                    Ok(b.networks[*n].phase())
                }
                Some(Anchor::Cells { field, name, .. }) => b
                    .fields
                    .get(&field)
                    .map(|_| Phase::Worker)
                    .ok_or_else(|| unregistered(name)),
                Some(Anchor::Global { ty, name }) => b
                    .globals
                    .get(&ty)
                    .map(|g| g.1)
                    .ok_or_else(|| unregistered(name)),
            }
        });
        let build: LawBuildFn = Box::new(move |catalog, pb, clock| {
            let mut access = Access::default();
            let mut init = QueryInit {
                catalog,
                phase: pb.phase,
                access: &mut access,
                law: L::NAME,
            };
            let r_state = <L::Reads as Query>::init(&mut init, false)?;
            let w_state = <L::Writes as Query>::init(&mut init, true)?;
            let plan = match anchor.ok_or(LawError::NoAnchor { law: L::NAME })? {
                Anchor::Rows { resolve, name, .. } => {
                    let (rows, get) = resolve(catalog, pb.phase).ok_or(LawError::Unregistered {
                        law: L::NAME,
                        what: name,
                    })?;
                    access.read(rows);
                    PlanAnchor::Rows { rows, get }
                }
                Anchor::Network {
                    kind,
                    name,
                    list,
                    revision,
                } => {
                    let (host, _) = catalog.network(kind).ok_or(LawError::Unregistered {
                        law: L::NAME,
                        what: name,
                    })?;
                    access.read(host);
                    PlanAnchor::Network {
                        host,
                        list,
                        revision,
                    }
                }
                Anchor::Cells {
                    field,
                    name,
                    list,
                    also,
                } => {
                    let unregistered = LawError::Unregistered {
                        law: L::NAME,
                        what: name,
                    };
                    let ids = catalog.field(field).ok_or(unregistered.clone())?;
                    access.read(ids.state);
                    let also = match also {
                        Some((f2, l2)) => {
                            let ids2 = catalog.field(f2).ok_or(unregistered)?;
                            access.read(ids2.state);
                            Some((ids2.state, l2))
                        }
                        None => None,
                    };
                    PlanAnchor::Cells {
                        state: ids.state,
                        list,
                        also,
                    }
                }
                Anchor::Global { .. } => PlanAnchor::Global,
            };
            let state = pb.insert(format!("law:{}", L::NAME), LawState::default());
            let task = law_task::<L>(plan, access, r_state, w_state, state, pb.wakes, clock);
            Ok((task, state))
        });
        self.laws.push(LawDecl {
            name: L::NAME,
            phase_of,
            build,
        });
        LawRef {
            builder: self,
            name: L::NAME,
        }
    }

    /// The frame builder, for registering things the world does not wrap
    /// (a [`crate::field::FieldKind`] via `field::add_field`, extra
    /// resources).
    pub fn sim(&mut self) -> &mut SimBuilder {
        &mut self.sim
    }

    /// Builds the world: instantiates every law in declared order per phase
    /// and appends each phase's collect and conservation tasks.
    ///
    /// # Errors
    /// [`WorldBuildError`] for a law that names unregistered or other-phase
    /// data, an ordering cycle, or a bad sim configuration.
    #[allow(clippy::too_many_lines)]
    pub fn build(mut self) -> Result<World, WorldBuildError> {
        // Order laws.
        let names: Vec<&'static str> = self.laws.iter().map(|l| l.name).collect();
        let order =
            order_laws(&names, &self.after).map_err(|c: OrderCycle| LawError::Ordering(c))?;
        let mut phases = Vec::with_capacity(self.laws.len());
        for l in &self.laws {
            phases.push((l.phase_of)(&self)?);
        }
        let mut decls: Vec<Option<(LawDecl, Phase)>> =
            self.laws.drain(..).zip(phases).map(Some).collect();
        let clock = self.clock.clone();
        let mut main_tasks = Vec::new();
        let mut main_laws = Vec::new();
        let mut worker_laws = Vec::new();
        let mut law_meta = Vec::new();
        {
            let catalog = CatalogView {
                kinds: &self.kinds,
                kind_types: &self.kind_types,
                networks: &self.networks,
                net_types: &self.net_types,
                globals: &self.globals,
                fields: &self.fields,
                grid: self.grid.map(|(_, worker)| worker.id()),
            };
            for name in order {
                let i = names
                    .iter()
                    .position(|n| *n == name)
                    .expect("ordered from names");
                let (decl, phase) = decls[i].take().expect("each law once");
                let mut pb = PhaseBuild {
                    phase,
                    target: match phase {
                        Phase::Main => Target::Main(&mut self.main),
                        Phase::Worker => Target::Worker(&mut self.sim),
                    },
                    wakes: match phase {
                        Phase::Main => self.main_wakes,
                        Phase::Worker => self.worker_wakes,
                    },
                };
                let (task, state) = (decl.build)(&catalog, &mut pb, Arc::clone(&clock))?;
                law_meta.push((decl.name, phase, state));
                match phase {
                    Phase::Main => {
                        main_tasks.push(task);
                        main_laws.push(state);
                    }
                    Phase::Worker => {
                        self.sim.add_task(task);
                        worker_laws.push(state);
                    }
                }
            }
        }

        // Conservation state and the per-phase collect/check tasks.
        let check = self.config.check_conservation;
        let declared = self.declared.clone();
        let main_cons = self.main.insert(
            "conservation:main",
            Conservation {
                declared: declared.clone(),
                ..Conservation::default()
            },
        );
        let worker_cons = self.sim.add_resource(
            "conservation:worker",
            Conservation {
                declared,
                ..Conservation::default()
            },
        );
        let mut main_sources = Vec::new();
        let mut worker_sources = Vec::new();
        for s in self.sources.drain(..) {
            match s.phase {
                Phase::Main => main_sources.push(s),
                Phase::Worker => worker_sources.push(s),
            }
        }
        main_tasks.push(collect_task(
            "collect:main",
            &main_laws,
            self.main_wakes,
            self.main_out,
            main_cons,
        ));
        let main_check =
            check.then(|| conserve_task("conserve:main", main_sources, main_cons, self.main_out));
        self.sim.add_task(collect_task(
            "collect:worker",
            &worker_laws,
            self.worker_wakes,
            self.worker_out,
            worker_cons,
        ));
        if check {
            self.sim.add_task(conserve_task(
                "conserve:worker",
                worker_sources,
                worker_cons,
                self.worker_out,
            ));
        }

        let sim = self.sim.build()?;
        let kind_count = self.kinds.len();
        Ok(World {
            pacer: Pacer::new(self.config.dt, self.config.backlog_cap),
            clock,
            config: self.config,
            sim,
            main: self.main,
            main_tasks,
            main_check,
            #[cfg(feature = "serde")]
            checkpoints: (main_cons, worker_cons),
            entities: EntityTable::new(),
            kinds: self.kinds,
            kind_types: self.kind_types,
            networks: self.networks,
            net_types: self.net_types,
            globals: self.globals,
            laws: law_meta,
            field_wakes: self.field_watches.iter().map(|_| Vec::new()).collect(),
            field_watches: self.field_watches,
            main_wakes: self.main_wakes,
            worker_wakes: self.worker_wakes,
            main_out: self.main_out,
            worker_out: self.worker_out,
            pending_worker_wakes: Vec::new(),
            grid: self.grid,
            grid_synced: 0,
            frame: 0,
            events: EventSink::new(),
            wakes: (0..kind_count).map(|_| Vec::new()).collect(),
            threshold_crossings: Vec::new(),
            violations: Vec::new(),
            subs: subscriptions::Subscriptions::default(),
            pending_globals: Vec::new(),
        })
    }
}

fn collect_task(
    name: &str,
    laws: &[Res<LawState>],
    wakes: Res<FrameWakes>,
    out: Res<FrameOut>,
    cons: Res<Conservation>,
) -> Task {
    let laws: Vec<Res<LawState>> = laws.to_vec();
    let ids: Vec<ResourceId> = laws.iter().map(|l| l.id()).collect();
    let mut task = Task::new(name, move |ctx| {
        let mut next = Vec::new();
        let mut o = ctx.write(out);
        let mut c = ctx.write(cons);
        for &l in &laws {
            let mut ls = ctx.write(l);
            o.events.append(&mut ls.fx.events);
            next.extend(ls.fx.entity_wakes.drain(..).map(EntityId::index));
            c.ledger.absorb(&mut ls.fx.ledger);
        }
        next.sort_unstable();
        next.dedup();
        ctx.write(wakes).entities = next;
    })
    .writes(wakes.id())
    .writes(out.id())
    .writes(cons.id());
    for id in ids {
        task = task.writes(id);
    }
    task
}

fn conserve_task(
    name: &str,
    sources: Vec<ConserveSource>,
    cons: Res<Conservation>,
    out: Res<FrameOut>,
) -> Task {
    let mut access = Access::default();
    for s in &sources {
        for &r in &s.access.reads {
            access.read(r);
        }
    }
    let sums: Vec<ConserveFn> = sources.into_iter().map(|s| s.sum).collect();
    let data_access = access.clone();
    let mut task = Task::new(name, move |ctx| {
        let frame = FrameData::lock(ctx, &data_access);
        let mut c = ctx.write(cons);
        let c = &mut *c;
        c.totals.clear();
        let mut crossings = Vec::new();
        for sum in &sums {
            sum(&frame, &mut c.totals, &mut crossings);
        }
        for (kind, name, total) in crossings {
            c.credit_crossings(kind, &[(name, total)]);
        }
        let declared = c.declared.clone();
        let violations = c.ledger.check_all(&c.totals, &declared);
        if !violations.is_empty() {
            ctx.write(out).violations.extend(violations);
        }
    })
    .writes(cons.id())
    .writes(out.id());
    for r in access.reads {
        task = task.reads(r);
    }
    task
}

// --- World ------------------------------------------------------------------------

/// The one simulation world (see the module docs).
pub struct World {
    config: WorldConfig,
    pacer: Pacer,
    clock: Arc<StepClock>,
    sim: Sim,
    main: Resources,
    main_tasks: Vec<Task>,
    main_check: Option<Task>,
    #[cfg(feature = "serde")]
    checkpoints: (Res<Conservation>, Res<Conservation>),
    entities: EntityTable,
    kinds: Vec<Box<dyn KindDyn>>,
    kind_types: HashMap<TypeId, KindId>,
    networks: Vec<Box<dyn NetDyn>>,
    net_types: HashMap<TypeId, usize>,
    globals: HashMap<TypeId, (ResourceId, Phase)>,
    laws: Vec<(&'static str, Phase, Res<LawState>)>,
    field_watches: Vec<Box<dyn FieldWatchDyn>>,
    /// Fired wakes of each watched field, parallel to `field_watches`
    /// ([`World::drain_field_wakes`]).
    field_wakes: Vec<Vec<Wake>>,
    main_wakes: Res<FrameWakes>,
    worker_wakes: Res<FrameWakes>,
    main_out: Res<FrameOut>,
    worker_out: Res<FrameOut>,
    /// DM-originated wakes for the next worker frame.
    pending_worker_wakes: Vec<u32>,
    grid: Option<(Res<Grid>, Res<Grid>)>,
    /// The main grid's revision at the last worker snapshot.
    grid_synced: u64,
    /// Steps completed by the main phase (== frames dispatched).
    frame: u64,
    events: EventSink,
    /// Fired watch wakes, per component kind.
    wakes: Vec<Vec<Wake>>,
    threshold_crossings: Vec<ThresholdCrossing>,
    violations: Vec<Violation>,
    /// DM timers, keys, rate models and watch records.
    subs: subscriptions::Subscriptions,
    /// Worker-global writes from the main thread, applied at the next dispatch.
    pending_globals: Vec<GlobalWrite>,
}

/// The world-owned identities and scheduling state. Shared handles stay
/// attached to the rebuilt worker pool and receive their saved values.
#[cfg(feature = "serde")]
#[derive(serde::Deserialize)]
pub struct WorldSchedule {
    entities: EntityTable,
    subscriptions: subscriptions::Subscriptions,
    frame: u64,
    dt: u64,
    time: u64,
    pacer: Pacer,
    events: EventSink,
    wakes: Vec<Vec<Wake>>,
    field_wakes: Vec<Vec<Wake>>,
    crossings: Vec<ThresholdCrossing>,
    pending: Vec<u32>,
}

#[cfg(feature = "serde")]
mod checkpoint;
#[cfg(feature = "serde")]
pub use checkpoint::{KindImage, SimulationImage};

impl World {
    #[cfg(feature = "serde")]
    pub fn save_schedule(&self) -> impl serde::Serialize + '_ {
        (
            &self.entities, &self.subs, self.frame,
            self.clock.dt_bits.load(std::sync::atomic::Ordering::Relaxed),
            self.clock.time_bits.load(std::sync::atomic::Ordering::Relaxed),
            &self.pacer, &self.events, &self.wakes, &self.field_wakes,
            &self.threshold_crossings, &self.pending_worker_wakes,
        )
    }

    #[cfg(feature = "serde")]
    pub fn restore_schedule(&mut self, data: WorldSchedule) -> Result<(), &'static str> {
        if self.wakes.len() != data.wakes.len() || self.field_wakes.len() != data.field_wakes.len() {
            return Err("incompatible native scheduler schema");
        }
        self.entities = data.entities;
        self.subs = data.subscriptions;
        self.frame = data.frame;
        self.clock.dt_bits.store(data.dt, std::sync::atomic::Ordering::Relaxed);
        self.clock.time_bits.store(data.time, std::sync::atomic::Ordering::Relaxed);
        self.pacer = data.pacer;
        self.events = data.events;
        self.wakes = data.wakes;
        self.field_wakes = data.field_wakes;
        self.threshold_crossings = data.crossings;
        self.pending_worker_wakes = data.pending;
        Ok(())
    }

    // ---- Stepping ------------------------------------------------------

    /// Compute independent outputs from borrowed, immutable input and join before
    /// returning. The callback receives the starting index and a disjoint slice. Keep
    /// host calls and ordered reductions on the main thread after the batch. Small
    /// batches and calls during a worker frame run inline ([`crate::pool::Pool::batch_mut`]).
    pub fn batch_mut<T: Send>(
        &self,
        output: &mut [T],
        grain: usize,
        f: impl Fn(usize, &mut [T]) + Sync,
    ) {
        self.sim.batch_mut(output, grain, f);
    }

    /// One DM tick (see the module docs). Returns whether a step ran.
    pub fn tick(&mut self, elapsed: Seconds) -> bool {
        self.begin_tick();
        self.pacer.accrue(elapsed);
        if self.pacer.carry() < self.pacer.dt().0 || self.sim.frame_running() {
            return false;
        }
        if self.step() {
            self.pacer.debit_step();
            true
        } else {
            false
        }
    }

    /// Runs one step now regardless of pacing and waits for its worker
    /// frame (tests, replay, shutdown; never on a DM tick).
    /// Host shutdown: waits for the running frame and joins the frame
    /// threads. The world must not step afterwards.
    pub fn shutdown(&mut self) {
        self.sim.shutdown();
    }

    /// Whether [`tick`](Self::tick) with `elapsed` more seconds would owe a step now (a caller that stages per-step
    /// data does it only then). A worker frame still running can still defer the step.
    #[must_use]
    pub fn step_due(&self, elapsed: Seconds) -> bool {
        self.pacer.carry() + elapsed.0.max(0.0) >= self.pacer.dt().0
    }

    /// Join an already dispatched frame without advancing the pacer or running
    /// another step. Used only by disk checkpoint recording and replay.
    pub fn checkpoint_barrier(&mut self) {
        self.sim.wait_for_frame();
    }

    pub fn step_blocking(&mut self) {
        self.sim.wait_for_frame();
        self.begin_tick();
        self.step();
        self.sim.wait_for_frame();
        self.begin_tick();
    }

    fn begin_tick(&mut self) {
        self.sim.begin_tick();
        let (sim, main, kinds, wakes, crossings) = (
            &mut self.sim,
            &mut self.main,
            &mut self.kinds,
            &mut self.wakes,
            &mut self.threshold_crossings,
        );
        for (k, wakes) in kinds.iter_mut().zip(wakes.iter_mut()) {
            k.begin_tick(sim, main, wakes, crossings);
        }
        for (f, out) in self.field_watches.iter().zip(&mut self.field_wakes) {
            f.drain(sim, out, crossings);
        }
        let out = self.worker_out;
        let (events, violations) = (&mut self.events, &mut self.violations);
        sim.with_idle_world(|res| {
            let o = res.get_mut(out);
            events.append(&mut o.events);
            violations.append(&mut o.violations);
        });
    }

    /// The main phase, then the worker dispatch. Returns whether the step
    /// ran (the worker frame could be dispatched).
    fn step(&mut self) -> bool {
        if self.sim.frame_running() {
            return false;
        }
        let frame = self.sim.next_frame();
        // A new step length takes effect here, between frames, never inside one.
        self.clock.begin_step(self.pacer.dt().0);
        // Main phase: commits, laws, collect, conservation, watches.
        for n in &mut self.networks {
            if n.phase() == Phase::Main {
                n.commit(&mut self.main);
            }
        }
        let info = FrameInfo {
            frame,
            seed: self.config.sim.seed,
        };
        run_sequential(&self.main_tasks, &self.main, info);
        if let Some(check) = &self.main_check {
            run_sequential(std::slice::from_ref(check), &self.main, info);
        }
        {
            let o = self.main.get_mut(self.main_out);
            self.events.append(&mut o.events);
            self.violations.append(&mut o.violations);
        }
        for (k, wakes) in self.kinds.iter_mut().zip(self.wakes.iter_mut()) {
            k.after_main(&self.main, wakes, &mut self.threshold_crossings);
        }
        // Worker phase.
        let (main, kinds, networks) = (&mut self.main, &mut self.kinds, &mut self.networks);
        let (pending, wakes_res, out) = (
            &mut self.pending_worker_wakes,
            self.worker_wakes,
            self.worker_out,
        );
        let (events, violations) = (&mut self.events, &mut self.violations);
        let (grid, grid_synced) = (self.grid, &mut self.grid_synced);
        let pending_globals = &mut self.pending_globals;
        let dispatched = self.sim.dispatch_frame_with(|res| {
            for set in pending_globals.drain(..) {
                set(res);
            }
            if let Some((main_grid, worker_grid)) = grid {
                let g = main.get(main_grid);
                if g.revision() != *grid_synced {
                    *grid_synced = g.revision();
                    let snapshot = g.clone();
                    drop(g);
                    *res.get_mut(worker_grid) = snapshot;
                }
            }
            for k in kinds.iter_mut() {
                k.sync(main, res);
            }
            for n in networks.iter_mut() {
                if n.phase() == Phase::Worker {
                    n.commit(res);
                }
            }
            let w = res.get_mut(wakes_res);
            w.entities.append(pending);
            w.entities.sort_unstable();
            w.entities.dedup();
            let o = res.get_mut(out);
            events.append(&mut o.events);
            violations.append(&mut o.violations);
        });
        if dispatched {
            self.clock.end_step();
            self.frame = frame + 1;
        }
        dispatched
    }

    /// Runs steps (waiting for each frame) until every DM command is in a
    /// pinned view. Tests and replay only.
    pub fn settle(&mut self) {
        self.sim.settle();
        self.begin_tick();
    }

    /// Simulated time of the next step, s.
    #[must_use]
    pub fn now(&self) -> f64 {
        self.clock.time()
    }

    /// The simulated seconds per step in effect.
    #[must_use]
    pub fn dt(&self) -> Seconds {
        self.pacer.dt()
    }

    /// Changes the step length: every law integrates the new `dt` from the
    /// next step on, and law timers (kept in simulated time) keep their
    /// meaning. Returns `false`, changing nothing, for a non-finite or
    /// non-positive `dt`. Laws with a longer [`Period`](crate::law::Period)
    /// run every `n` steps of the new length.
    pub fn set_dt(&mut self, dt: Seconds) -> bool {
        self.pacer.set_dt(dt)
    }

    /// Steps run so far.
    #[must_use]
    pub const fn frame(&self) -> u64 {
        self.frame
    }

    #[must_use]
    pub const fn config(&self) -> &WorldConfig {
        &self.config
    }

    /// The underlying frame driver (metrics, fields registered through
    /// [`WorldBuilder::sim`]).
    #[must_use]
    pub const fn sim(&self) -> &Sim {
        &self.sim
    }

    pub fn sim_mut(&mut self) -> &mut Sim {
        &mut self.sim
    }

    // ---- Identity ------------------------------------------------------------

    #[must_use]
    pub const fn entities(&self) -> &EntityTable {
        &self.entities
    }

    /// The entity table, for hosts not yet on the world that attach their
    /// own per-domain slots ([`crate::entity::ComponentRef`]).
    pub fn entities_mut(&mut self) -> &mut EntityTable {
        &mut self.entities
    }

    /// A new entity with no components (a reactor token, a probe): the
    /// generic handle every subsystem uses instead of its own slab.
    ///
    /// # Errors
    /// [`EntityError::Full`].
    pub fn spawn(&mut self) -> Result<EntityId, WorldError> {
        Ok(self.entities.bind()?)
    }

    /// Detaches every component the entity has (in this world) and frees it.
    ///
    /// # Errors
    /// A stale or unknown entity.
    pub fn despawn(&mut self, entity: EntityId) -> Result<(), WorldError> {
        self.detach_all(entity)?;
        self.entities.unbind(entity)?;
        Ok(())
    }

    /// Detaches every component the entity has in this world, leaving the
    /// entity itself (other attachments are the caller's).
    ///
    /// # Errors
    /// A stale or unknown entity.
    pub fn detach_all(&mut self, entity: EntityId) -> Result<(), WorldError> {
        if !self.entities.contains(entity) {
            return Err(EntityError::Stale.into());
        }
        let (sim, main) = (&mut self.sim, &mut self.main);
        for k in &mut self.kinds {
            k.unbind(sim, main, entity);
        }
        Ok(())
    }

    // ---- Kinds ----------------------------------------------------------------

    /// The id of registered component `C`.
    #[must_use]
    pub fn kind_of<C: Component>(&self) -> Option<KindId> {
        self.kind_types.get(&TypeId::of::<C>()).copied()
    }

    /// The kind DM names by `domain << 8 | kind` ([`kind_code`]).
    #[must_use]
    pub fn kind_by_code(&self, code: u32) -> Option<KindId> {
        #[allow(clippy::cast_possible_truncation)]
        self.kinds
            .iter()
            .position(|k| k.code() == code)
            .map(|i| i as KindId)
    }

    /// Every registered kind's schema.
    pub fn schemas(&self) -> impl Iterator<Item = (KindId, Schema)> + '_ {
        #[allow(clippy::cast_possible_truncation)]
        self.kinds
            .iter()
            .enumerate()
            .map(|(i, k)| (i as KindId, k.schema()))
    }

    fn kind(&self, kind: KindId) -> Result<&dyn KindDyn, WorldError> {
        self.kinds
            .get(usize::from(kind))
            .map(AsRef::as_ref)
            .ok_or(WorldError::NoKind(u32::from(kind)))
    }

    fn live(&self, entity: EntityId) -> Result<(), WorldError> {
        if self.entities.contains(entity) {
            Ok(())
        } else {
            Err(EntityError::Stale.into())
        }
    }

    fn wake(&mut self, kind: KindId, entity: EntityId) {
        let phase = Phase::of(self.kinds[usize::from(kind)].owner());
        match phase {
            Phase::Worker => self.pending_worker_wakes.push(entity.index()),
            Phase::Main => self
                .main
                .get_mut(self.main_wakes)
                .entities
                .push(entity.index()),
        }
    }

    /// Binds `kind` to `entity` (a fresh entity if `None`), starting from
    /// the component's defaults with `init` applied as DM writes (validated
    /// like any `set`). Returns the entity.
    ///
    /// # Errors
    /// A stale entity, an unknown kind or a rejected init value.
    pub fn bind(
        &mut self,
        entity: Option<EntityId>,
        kind: KindId,
        init: &[(FieldId, Option<usize>, f64)],
    ) -> Result<EntityId, WorldError> {
        self.kind(kind)?;
        let e = match entity {
            Some(e) => {
                self.live(e)?;
                e
            }
            None => self.entities.bind()?,
        };
        let (sim, main) = (&mut self.sim, &mut self.main);
        if let Err(err) = self.kinds[usize::from(kind)].bind(sim, main, e, init) {
            if entity.is_none() {
                let _ = self.entities.unbind(e);
            }
            return Err(err);
        }
        self.wake(kind, e);
        Ok(e)
    }

    /// Typed bind of a whole value.
    ///
    /// # Errors
    /// As [`bind`](Self::bind).
    pub fn bind_value<C: Component>(
        &mut self,
        entity: Option<EntityId>,
        value: C,
    ) -> Result<EntityId, WorldError> {
        let kind = self
            .kind_of::<C>()
            .ok_or(WorldError::NoKind(kind_code(C::DOMAIN_ID, C::KIND)))?;
        let e = self.bind(entity, kind, &[])?;
        self.put(e, value)?;
        Ok(e)
    }

    /// Detaches `kind` from `entity`.
    ///
    /// # Errors
    /// A stale entity or unknown kind.
    pub fn detach(&mut self, entity: EntityId, kind: KindId) -> Result<(), WorldError> {
        self.live(entity)?;
        self.kind(kind)?;
        let (sim, main) = (&mut self.sim, &mut self.main);
        self.kinds[usize::from(kind)].unbind(sim, main, entity);
        Ok(())
    }

    /// Whether `entity` has a `kind` component.
    #[must_use]
    pub fn has(&self, entity: EntityId, kind: KindId) -> bool {
        self.kind(kind).is_ok_and(|k| k.holds(&self.main, entity))
    }

    /// Wakes `entity`'s `kind` row without writing it: for a caller that
    /// changed something a law reads through a [`crate::query::Foreign`]/
    /// [`crate::query::Foreign2`] join (the join's own entity, not the
    /// anchor row) rather than the row itself, so the anchor's activity
    /// wouldn't otherwise move. A network-region join wakes generically
    /// through the region's own revision (`rust_architecture.md` §4.5);
    /// this is the entity-join equivalent for a caller that knows which
    /// anchors depend on what it changed (heat's coupling side tables,
    /// `verdigris/ffi/src/heat.rs`).
    ///
    /// # Errors
    /// A stale entity or unknown kind.
    pub fn wake_row(&mut self, entity: EntityId, kind: KindId) -> Result<(), WorldError> {
        self.live(entity)?;
        self.kind(kind)?;
        self.wake(kind, entity);
        Ok(())
    }

    /// Every kind attached to `entity`.
    pub fn kinds_of(&self, entity: EntityId) -> impl Iterator<Item = KindId> + '_ {
        #[allow(clippy::cast_possible_truncation)]
        self.kinds
            .iter()
            .enumerate()
            .filter(move |(_, k)| k.holds(&self.main, entity))
            .map(|(i, _)| i as KindId)
    }

    /// DM's read of one field (what DM sees now: its own writes over the
    /// pinned frame).
    ///
    /// # Errors
    /// A stale entity, missing component or unknown field.
    pub fn get(
        &self,
        entity: EntityId,
        kind: KindId,
        field: FieldId,
        index: usize,
    ) -> Result<f64, WorldError> {
        self.live(entity)?;
        self.kind(kind)?
            .get(&self.sim, &self.main, entity, field, index)
    }

    /// DM's write of one field (validated; wakes the entity's laws).
    ///
    /// # Errors
    /// A stale entity, missing component, read-only field or rejected
    /// value.
    pub fn set(
        &mut self,
        entity: EntityId,
        kind: KindId,
        field: FieldId,
        index: Option<usize>,
        value: f64,
    ) -> Result<(), WorldError> {
        self.live(entity)?;
        self.kind(kind)?;
        let (sim, main) = (&mut self.sim, &mut self.main);
        self.kinds[usize::from(kind)].set(sim, main, entity, field, index, value)?;
        self.wake(kind, entity);
        Ok(())
    }

    /// DM's take/give on a conserved field (take reconciliation, §4.2):
    /// adds `delta` to the owner's current value; returns the removal
    /// shortfall as DM's view saw it.
    ///
    /// # Errors
    /// As [`set`](Self::set), or a field that is not conserved.
    pub fn adjust(
        &mut self,
        entity: EntityId,
        kind: KindId,
        field: FieldId,
        index: usize,
        delta: f64,
    ) -> Result<f32, WorldError> {
        self.live(entity)?;
        self.kind(kind)?;
        let (sim, main) = (&mut self.sim, &mut self.main);
        let shortfall =
            self.kinds[usize::from(kind)].adjust(sim, main, entity, field, index, delta)?;
        self.wake(kind, entity);
        Ok(shortfall)
    }

    /// Typed read of a whole row.
    #[must_use]
    pub fn read<C: Component>(&self, entity: EntityId) -> Option<C> {
        let k = self.kind_of::<C>()?;
        let entry = self.kinds[usize::from(k)]
            .as_any()
            .downcast_ref::<KindEntry<C>>()?;
        entry.value(&self.sim, &self.main, entity).ok()
    }

    /// The write stamp of `entity`'s `C` row (`None`: no such row, or `C` was not registered with
    /// [`WorldBuilder::add_stamped_component`]). It moves on every change to the row, whoever writes it (DM, a bridge, a
    /// law), and never repeats; a row that is unbound and bound again gets a fresh one.
    #[must_use]
    pub fn row_stamp<C: Component>(&self, entity: EntityId) -> Option<u64> {
        let k = self.kind_of::<C>()?;
        let entry = self.kinds[usize::from(k)]
            .as_any()
            .downcast_ref::<KindEntry<C>>()?;
        let mk = self.main.get(entry.main);
        (mk.rows.holds(entity) && mk.is_stamping()).then(|| mk.stamp(entity.index()))
    }

    /// Visit the same readable rows as `entities_with` followed by `read`
    /// and `row_stamp`, in order, resolving the component kind only once.
    pub fn visit_rows<C: Component>(&self, mut visit: impl FnMut(EntityId, C, Option<u64>)) {
        let Some(k) = self.kind_of::<C>() else { return };
        let Some(entry) = self.kinds[usize::from(k)]
            .as_any()
            .downcast_ref::<KindEntry<C>>()
        else {
            return;
        };
        let main = self.main.get(entry.main);
        for entity in main.rows.entities() {
            if let Ok(row) = entry.value(&self.sim, &self.main, entity) {
                let stamp = main.is_stamping().then(|| main.stamp(entity.index()));
                visit(entity, row, stamp);
            }
        }
    }

    /// Every entity currently holding component `C`, ascending by index. A
    /// main-owned kind's rows are immediately authoritative (DM writes are
    /// synchronous); a worker-owned kind's reflect the last dispatch, same
    /// as any other main-thread read of one (`World::read`'s own limits).
    #[must_use]
    pub fn entities_with<C: Component>(&self) -> Vec<EntityId> {
        let Some(k) = self.kind_of::<C>() else {
            return Vec::new();
        };
        let Some(entry) = self.kinds[usize::from(k)]
            .as_any()
            .downcast_ref::<KindEntry<C>>()
        else {
            return Vec::new();
        };
        self.main.get(entry.main).rows.entities().collect()
    }

    /// Typed command (a law-free write from Rust: tests, bridges).
    ///
    /// # Errors
    /// A stale entity or missing component.
    pub fn submit<C: Component>(
        &mut self,
        entity: EntityId,
        cmd: &<C::Kind as Domain>::Command,
    ) -> Result<Applied, WorldError> {
        self.live(entity)?;
        let k = self
            .kind_of::<C>()
            .ok_or(WorldError::NoKind(kind_code(C::DOMAIN_ID, C::KIND)))?;
        let entry = self.kinds[usize::from(k)]
            .as_any()
            .downcast_ref::<KindEntry<C>>()
            .expect("kind type");
        let (main_res, domain) = (entry.main, entry.domain);
        let applied =
            submit_row::<C>(main_res, domain, &mut self.sim, &mut self.main, entity, cmd)?;
        self.wake(k, entity);
        Ok(applied)
    }

    /// Replaces a whole row (a transfer in: `Op::Put` for worker kinds).
    ///
    /// # Errors
    /// A stale entity or missing component.
    pub fn put<C: Component>(&mut self, entity: EntityId, value: C) -> Result<(), WorldError> {
        self.live(entity)?;
        let k = self
            .kind_of::<C>()
            .ok_or(WorldError::NoKind(kind_code(C::DOMAIN_ID, C::KIND)))?;
        let entry = self.kinds[usize::from(k)]
            .as_any()
            .downcast_ref::<KindEntry<C>>()
            .expect("kind type");
        let (main_res, domain) = (entry.main, entry.domain);
        let mk = self.main.get_mut(main_res);
        if !mk.rows.holds(entity) {
            return Err(ComponentError::Missing { kind: C::NAME }.into());
        }
        match domain {
            Some(key) => self.sim.port(key).put(entity.index(), value)?,
            None => {
                mk.replace(entity.index(), value);
            }
        }
        self.wake(k, entity);
        Ok(())
    }

    /// `vg_describe`: every attached component's fields as text.
    #[must_use]
    pub fn describe(&self, entity: EntityId) -> Vec<(&'static str, Vec<(String, String)>)> {
        self.kinds
            .iter()
            .filter(|k| k.holds(&self.main, entity))
            .map(|k| (k.name(), k.describe(&self.sim, &self.main, entity)))
            .collect()
    }

    // ---- Watches and events ------------------------------------------------------

    /// Registers a watch on `kind`'s rows (a condition over its field
    /// channels; cells are entity slot indices). Fired wakes arrive through
    /// [`drain_wakes`](Self::drain_wakes).
    ///
    /// # Errors
    /// An unknown kind, a kind without channels, or an invalid condition.
    pub fn watch(
        &mut self,
        kind: KindId,
        subscriber: Subscriber,
        lane: Lane,
        cond: &Cond,
    ) -> Result<WatchId, WorldError> {
        self.kind(kind)?;
        self.kinds[usize::from(kind)].watch(&mut self.sim, subscriber, lane, cond)
    }

    /// Removes a watch.
    ///
    /// # Errors
    /// An unknown kind or a stale watch.
    pub fn unwatch(&mut self, kind: KindId, id: WatchId) -> Result<(), WorldError> {
        self.kind(kind)?;
        self.kinds[usize::from(kind)].unwatch(&mut self.sim, id)
    }

    /// Adds (or replaces, by payload) an entry of a `ThresholdSet` watch on
    /// `kind`'s rows.
    ///
    /// # Errors
    /// An unknown kind or a stale watch.
    pub fn add_watch_entry(
        &mut self,
        kind: KindId,
        id: WatchId,
        entry: SetEntry,
    ) -> Result<(), WorldError> {
        self.kind(kind)?;
        self.kinds[usize::from(kind)].add_entry(&mut self.sim, id, entry)
    }

    /// Removes a `ThresholdSet` entry.
    ///
    /// # Errors
    /// An unknown kind or a stale watch.
    pub fn remove_watch_entry(
        &mut self,
        kind: KindId,
        id: WatchId,
        payload: u32,
    ) -> Result<(), WorldError> {
        self.kind(kind)?;
        self.kinds[usize::from(kind)].remove_entry(&mut self.sim, id, payload)
    }

    /// Registers a watch on field `K`'s cells (see
    /// [`WorldBuilder::watch_field`]).
    ///
    /// # Errors
    /// The field is not watched, or the condition is invalid.
    pub fn watch_cells<K: FieldKind>(
        &mut self,
        subscriber: Subscriber,
        lane: Lane,
        cond: &Cond,
    ) -> Result<WatchId, WorldError> {
        let w = self
            .field_watches
            .iter()
            .find(|w| w.field() == TypeId::of::<K>())
            .ok_or(WorldError::NoKind(0))?;
        Ok(w.watch(&mut self.sim, subscriber, lane, cond)?)
    }

    /// Field `K`'s watch channels (for validating DM conditions).
    ///
    /// # Errors
    /// The field is not watched.
    pub fn cell_channels<K: FieldKind>(&self) -> Result<Vec<ChannelInfo>, WorldError> {
        self.field_watches
            .iter()
            .find(|w| w.field() == TypeId::of::<K>())
            .map(|w| w.channels())
            .ok_or(WorldError::NoKind(0))
    }

    /// Removes a field watch.
    ///
    /// # Errors
    /// The field is not watched, or the watch is stale.
    pub fn unwatch_cells<K: FieldKind>(&mut self, id: WatchId) -> Result<(), WorldError> {
        let w = self
            .field_watches
            .iter()
            .find(|w| w.field() == TypeId::of::<K>())
            .ok_or(WorldError::NoKind(0))?;
        Ok(w.unwatch(&mut self.sim, id)?)
    }

    /// Adds (or replaces, by payload) an entry of a `ThresholdSet` watch on
    /// field `K`'s cells.
    ///
    /// # Errors
    /// The field is not watched, or the watch is stale.
    pub fn add_field_watch_entry<K: FieldKind>(
        &mut self,
        id: WatchId,
        entry: SetEntry,
    ) -> Result<(), WorldError> {
        let w = self
            .field_watches
            .iter()
            .find(|w| w.field() == TypeId::of::<K>())
            .ok_or(WorldError::NoKind(0))?;
        Ok(w.add_entry(&mut self.sim, id, entry)?)
    }

    /// Removes a `ThresholdSet` entry on field `K`'s cells.
    ///
    /// # Errors
    /// The field is not watched, or the watch is stale.
    pub fn remove_field_watch_entry<K: FieldKind>(
        &mut self,
        id: WatchId,
        payload: u32,
    ) -> Result<(), WorldError> {
        let w = self
            .field_watches
            .iter()
            .find(|w| w.field() == TypeId::of::<K>())
            .ok_or(WorldError::NoKind(0))?;
        Ok(w.remove_entry(&mut self.sim, id, payload)?)
    }

    /// `kind`'s watch channels (one per numeric field).
    ///
    /// # Errors
    /// An unknown kind.
    pub fn channels(&self, kind: KindId) -> Result<Vec<ChannelInfo>, WorldError> {
        Ok(self.kind(kind)?.channels())
    }

    /// The events produced since the last drain, without draining them.
    #[must_use]
    pub const fn events(&self) -> &EventSink {
        &self.events
    }

    /// Every typed event produced since the last drain, in wire form
    /// ([`crate::event`]): the one event list DM receives.
    pub fn drain_events(&mut self) -> EventSink {
        std::mem::take(&mut self.events)
    }

    /// Appends a typed event as though a [`Law`] on this `World` had
    /// [`emit`](crate::law::LawCtx::emit)ted it -- for a domain whose
    /// engine isn't on this `World` yet (still its own driver, `gas`'s
    /// `GasWorld`/turf field) but whose events are, so the frame outbox
    /// is the one path DM ever sees a typed event through
    /// (`rust_architecture.md` §4.8, §2: "no other `Vec<f32>` encoding
    /// anywhere"). `entity`: the `vg_entity` value the event is about, or
    /// `0.0` for one that isn't (a region, a field cell).
    pub fn push_event<E: crate::event::Event>(&mut self, entity: f32, event: &E) {
        self.events.push(entity, event);
    }

    /// Evaluates main-owned kinds' watches now: DM writes their rows
    /// synchronously, so a watch on one need not wait for the next step
    /// (the scheduler's per-tick drain calls this).
    pub fn evaluate_main_watches(&mut self) {
        for (k, wakes) in self.kinds.iter_mut().zip(self.wakes.iter_mut()) {
            k.after_main(&self.main, wakes, &mut self.threshold_crossings);
        }
    }

    /// Every component-kind watch wake fired since the last drain (feed
    /// them to the reactor's lanes). Field watches drain separately
    /// ([`drain_field_wakes`](Self::drain_field_wakes)): their sources are
    /// cells, not entity rows.
    pub fn drain_wakes(&mut self, out: &mut Vec<Wake>) {
        for w in &mut self.wakes {
            out.append(w);
        }
    }

    /// The watch wakes of component `kind` fired since the last drain.
    pub fn drain_kind_wakes(&mut self, kind: KindId, out: &mut Vec<Wake>) {
        if let Some(w) = self.wakes.get_mut(usize::from(kind)) {
            out.append(w);
        }
    }

    /// Every wake of field `K`'s cell watches fired since the last drain
    /// (`source`: the cell).
    pub fn drain_field_wakes<K: FieldKind>(&mut self, out: &mut Vec<Wake>) {
        if let Some(i) = self
            .field_watches
            .iter()
            .position(|w| w.field() == TypeId::of::<K>())
        {
            out.append(&mut self.field_wakes[i]);
        }
    }

    /// Every `ThresholdSet` crossing fired since the last drain (a
    /// component or field kind's own watch, not a domain event -- see
    /// [`ThresholdCrossing`]).
    pub fn drain_threshold_crossings(&mut self) -> Vec<ThresholdCrossing> {
        std::mem::take(&mut self.threshold_crossings)
    }

    /// Conservation violations found since the last call.
    pub fn violations(&mut self) -> Vec<Violation> {
        std::mem::take(&mut self.violations)
    }

    /// Per-law statistics (items stepped last run, items awake).
    #[must_use]
    pub fn law_stats(&mut self) -> Vec<LawStats> {
        let laws = self.laws.clone();
        let main = &self.main;
        let mut out = Vec::with_capacity(laws.len());
        for (name, phase, state) in laws {
            let stat = |ls: &LawState| LawStats {
                name,
                phase,
                stepped: ls.stepped,
                awake: ls.activity.awake_count(),
            };
            let s = match phase {
                Phase::Main => Some(stat(&main.get(state))),
                Phase::Worker => self.sim.with_idle_world(|res| stat(res.get_mut(state))),
            };
            if let Some(s) = s {
                out.push(s);
            }
        }
        out
    }

    // ---- Networks and globals ------------------------------------------------------

    fn net_entry<K: NetworkKind>(&mut self) -> Option<&mut NetEntry<K>> {
        let n = *self.net_types.get(&TypeId::of::<K>())?;
        self.networks[n].as_any_mut().downcast_mut::<NetEntry<K>>()
    }

    /// A network and its unconsumed notifications form one checkpoint.
    /// Pending split/merge edits live inside the host itself.
    #[cfg(feature = "serde")]
    pub fn checkpoint_network<K: NetworkKind, R>(
        &mut self,
        write: impl FnOnce(&NetworkHost<K>, &[Transition], &[RegionEvent<K>]) -> R,
    ) -> Result<R, WorldError> {
        let n = *self.net_types.get(&TypeId::of::<K>()).ok_or(WorldError::NoKind(0))?;
        let e = self.networks[n].as_any_mut().downcast_mut::<NetEntry<K>>().ok_or(WorldError::NoKind(0))?;
        if e.phase != Phase::Main || !e.queued.is_empty() {
            return Err(WorldError::WorkerOwned(K::NAME));
        }
        Ok(write(&self.main.get(e.host), &e.transitions, &e.events))
    }

    #[cfg(feature = "serde")]
    pub fn restore_network<K: NetworkKind>(
        &mut self, host: NetworkHost<K>, transitions: Vec<Transition>, events: Vec<RegionEvent<K>>,
    ) -> Result<(), WorldError> {
        let e = self.net_entry::<K>().ok_or(WorldError::NoKind(0))?;
        if e.phase != Phase::Main || !e.queued.is_empty() {
            return Err(WorldError::WorkerOwned(K::NAME));
        }
        e.transitions = transitions;
        e.events = events;
        let key = e.host;
        *self.main.get_mut(key) = host;
        Ok(())
    }

    /// Shared access to a main-owned network.
    ///
    /// # Errors
    /// [`WorldError::WorkerOwned`] for a worker network, `NoKind` if
    /// unregistered.
    pub fn network<K: NetworkKind>(&self) -> Result<Ref<'_, NetworkHost<K>>, WorldError> {
        let n = *self
            .net_types
            .get(&TypeId::of::<K>())
            .ok_or(WorldError::NoKind(0))?;
        let entry = &self.networks[n];
        if entry.phase() != Phase::Main {
            return Err(WorldError::WorkerOwned(K::NAME));
        }
        Ok(self
            .main
            .get(Res::<NetworkHost<K>>::from_id(entry.resource())))
    }

    /// Edits a network: at once for a main-owned network (DM binds nodes,
    /// reads and writes region payloads synchronously), queued to the next
    /// dispatch for a worker-owned one. Topology is committed at the next
    /// step either way.
    ///
    /// # Errors
    /// `NoKind` if unregistered.
    pub fn edit_network<K: NetworkKind>(
        &mut self,
        edit: impl FnOnce(&mut NetworkHost<K>) + Send + 'static,
    ) -> Result<(), WorldError> {
        let entry = self.net_entry::<K>().ok_or(WorldError::NoKind(0))?;
        match entry.phase {
            Phase::Main => {
                let host = entry.host;
                edit(self.main.get_mut(host));
            }
            Phase::Worker => entry.queued.push(Box::new(edit)),
        }
        Ok(())
    }

    /// Commits a main-owned network's pending topology now (DM wants the
    /// new regions this tick rather than at the next step).
    pub fn commit_network<K: NetworkKind>(&mut self) {
        let Some(&n) = self.net_types.get(&TypeId::of::<K>()) else {
            return;
        };
        if self.networks[n].phase() == Phase::Main {
            self.networks[n].commit(&mut self.main);
        }
    }

    /// Region transitions since the last drain (DM rebuilds wrappers).
    pub fn drain_transitions<K: NetworkKind>(&mut self) -> Vec<Transition> {
        self.net_entry::<K>()
            .map(|e| std::mem::take(&mut e.transitions))
            .unwrap_or_default()
    }

    /// Raw region events since the last drain.
    pub fn drain_region_events<K: NetworkKind>(&mut self) -> Vec<RegionEvent<K>> {
        self.net_entry::<K>()
            .map(|e| std::mem::take(&mut e.events))
            .unwrap_or_default()
    }

    /// What DM sees in cell `cell` of field `K` now: its own writes this
    /// tick over the pinned frame (the field-read half of the probe
    /// facility; component fields are read with [`get`](Self::get)).
    #[must_use]
    pub fn read_cell<K: FieldKind>(&self, key: FieldKey<K>, cell: u32) -> Option<K::Value> {
        self.sim.port_ref(key.cells).read(cell)
    }

    /// Submits a source/sink command to one field cell (DM adding heat,
    /// gas...). It applies to what DM reads at once and to the worker in
    /// the next frame.
    ///
    /// # Errors
    /// A cell outside the field.
    pub fn submit_cell<K: FieldKind>(
        &mut self,
        key: FieldKey<K>,
        cell: u32,
        cmd: K::Command,
    ) -> Result<Applied, WorldError> {
        Ok(self.sim.port(key.cells).submit(cell, cmd)?)
    }

    /// Reserve worker inventory before crediting a different owner. Joins
    /// only an already-dispatched frame. No new step or law is run here.
    /// Ordinary sources and reads remain asynchronous.
    ///
    /// # Errors
    /// A cell outside the field. No command is queued on failure.
    pub fn reserve_cell<K: FieldKind>(
        &mut self,
        key: FieldKey<K>,
        cell: u32,
        cmd: K::Command,
    ) -> Result<bool, WorldError> {
        self.pin_reservation(key);
        let port = self.sim.port(key.cells);
        let mut state = port.read(cell).ok_or(PortError::OutOfRange(cell))?;
        if !K::reserve(&mut state, &cmd) {
            return Ok(false);
        }
        port.submit(cell, cmd)?;
        Ok(true)
    }

    fn pin_reservation<K: FieldKind>(&mut self, key: FieldKey<K>) {
        if !self.sim.port_ref(key.cells).is_fallback() {
            if self.sim.frame_running() {
                let started = std::time::Instant::now();
                self.sim.wait_for_frame();
                if std::env::var_os("VG_FIELD_PROFILE").is_some() {
                    eprintln!(
                        "[field-reservation] name={} wait_us={}",
                        K::NAME,
                        started.elapsed().as_micros()
                    );
                }
            }
            self.sim.port(key.cells).pin_if_pending();
        }
    }

    /// Validate the whole transaction, including repeated debits to one cell,
    /// against the latest owner view and all earlier pending commands.
    ///
    /// # Errors
    /// A cell outside the field. No command is queued on failure.
    pub fn reserve_cells<K: FieldKind>(
        &mut self,
        key: FieldKey<K>,
        commands: Vec<(u32, K::Command)>,
    ) -> Result<bool, WorldError> {
        if commands.is_empty() {
            return Ok(true);
        }
        if commands.len() == 1 {
            let (cell, cmd) = commands.into_iter().next().expect("one command");
            return self.reserve_cell(key, cell, cmd);
        }
        self.pin_reservation(key);
        let port = self.sim.port(key.cells);
        let mut scratch = crate::overlay::CellMap::default();
        for (cell, command) in &commands {
            let state = match scratch.entry(*cell) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(port.read(*cell).ok_or(PortError::OutOfRange(*cell))?)
                }
            };
            if !K::reserve(state, command) {
                return Ok(false);
            }
        }
        for (cell, command) in commands {
            port.submit(cell, command)?;
        }
        Ok(true)
    }

    /// The world's grid (main thread, authoritative).
    ///
    /// # Errors
    /// `NoKind(0)` if the world has no grid.
    pub fn grid(&self) -> Result<Ref<'_, Grid>, WorldError> {
        let (main, _) = self.grid.ok_or(WorldError::NoKind(0))?;
        Ok(self.main.get(main))
    }

    /// Edits the grid (a door closing, a wall built, z links at map load).
    /// Worker readers see the change from the next dispatch.
    ///
    /// # Errors
    /// `NoKind(0)` if the world has no grid.
    pub fn edit_grid<R>(&mut self, edit: impl FnOnce(&mut Grid) -> R) -> Result<R, WorldError> {
        let (main, _) = self.grid.ok_or(WorldError::NoKind(0))?;
        Ok(edit(self.main.get_mut(main)))
    }

    /// A main-owned global.
    ///
    /// # Errors
    /// Unregistered or worker-owned.
    pub fn global<T: Any + Send + Sync>(&self) -> Result<Ref<'_, T>, WorldError> {
        let &(id, phase) = self
            .globals
            .get(&TypeId::of::<T>())
            .ok_or(WorldError::NoKind(0))?;
        if phase != Phase::Main {
            return Err(WorldError::WorkerOwned(std::any::type_name::<T>()));
        }
        Ok(self.main.get(Res::<T>::from_id(id)))
    }

    /// Replaces a global: now for a main-owned one, at the next worker
    /// dispatch for a worker-owned one (the main thread's input to worker
    /// laws, e.g. state it owns that a worker law reads).
    ///
    /// # Errors
    /// Unregistered.
    pub fn set_global<T: Any + Send + Sync>(&mut self, value: T) -> Result<(), WorldError> {
        let &(id, phase) = self
            .globals
            .get(&TypeId::of::<T>())
            .ok_or(WorldError::NoKind(0))?;
        let res = Res::<T>::from_id(id);
        match phase {
            Phase::Main => *self.main.get_mut(res) = value,
            Phase::Worker => self
                .pending_globals
                .push(Box::new(move |r: &mut Resources| *r.get_mut(res) = value)),
        }
        Ok(())
    }

    /// Mutable access to a main-owned global.
    ///
    /// # Errors
    /// Unregistered or worker-owned.
    pub fn global_mut<T: Any + Send + Sync>(&mut self) -> Result<&mut T, WorldError> {
        let &(id, phase) = self
            .globals
            .get(&TypeId::of::<T>())
            .ok_or(WorldError::NoKind(0))?;
        if phase != Phase::Main {
            return Err(WorldError::WorkerOwned(std::any::type_name::<T>()));
        }
        Ok(self.main.get_mut(Res::<T>::from_id(id)))
    }
}
