//! the OM scheduler's binds (`doc/rewrite/object_model_core.md §4.8`) over the world's own
//! scheduler (`vg_core::world::World`'s subscriptions): every subscription
//! and rate model is a world entity, and DM's token for it is that entity's
//! `vg_entity` value. Watches go through the watch port of a watchable
//! `code` (a component kind code, or [`GAS_HANDLES`]) in the registry.
//!
//! DM holds numbers only: a **subscriber** is the datum's registry index
//! (a `/datum/native_watch/world` handle, < 2^24). Each tick the OM scheduler makes one call,
//! `vg_world_step`, which fires due rate crossings, collects every watch port's wakes, and returns the
//! lanes' wakes for the tick, [`WAKE_STRIDE`] numbers per wake.

// The watch binds take one Rust parameter per DM argument (the generated
// DM call convention); clippy's `too_many_arguments` fires inside the bind
// macro's own expansion, which an item-level allow does not reach.
#![allow(clippy::too_many_arguments)]

use crate::held::HeldRead;
use vg_host::prelude::*;
use eyre::{Result, bail, eyre};
use vg_core::channel::{ChannelId, ChannelInfo, Quantity};
use vg_core::entity::EntityId;
use vg_core::outbox::{Lane, MAX_SUBSCRIBER, Subscriber, Wake, reason};
use vg_core::rate::RateModel;
use vg_core::registry::world_kind_domain;
use vg_core::timer::Tick;
use vg_core::vg;
use vg_core::watch::{Cmp, Cond, Edge, Level};
use vg_core::world::{Subscription, World};

use crate::arg::{num, whole};
use crate::entity::{decode, entity_value};
use crate::registry;
use crate::world::{list, with_world};

/// Numbers per wake returned by `vg_world_step`:
/// `subscriber, lane, reason, source, source_kind`.
/// @dm-define WORLD_WAKE_STRIDE
#[allow(dead_code)] // a DM define only
pub const WAKE_STRIDE: u32 = 5;

/// Reason class: a condition watch (Threshold, Band, Difference, ...).
/// @dm-define WORLD_REASON_CONDITION
pub const REASON_CONDITION: u32 = 0x10_0000;
/// Reason class: a rate model crossed a watched level.
/// @dm-define WORLD_REASON_RATE
pub const REASON_RATE: u32 = 0x80_0000;
/// The bits below the reason classes: channel bits, or a key's mask.
/// @dm-define WORLD_REASON_DETAIL
pub const REASON_DETAIL: u32 = 0x0F_FFFF;

/// The watch code of gas handles (turf air, tanks, pipe networks; cells
/// are `/datum/gas_mixture` arena ids).
/// @dm-define VG_GAS_HANDLES
pub const GAS_HANDLES: u32 = 0x0FFF;

const _: () = {
    assert!(REASON_CONDITION == reason::CONDITION);
    assert!(REASON_RATE == reason::RATE);
    assert!(REASON_DETAIL == reason::CONDITION - 1);
};

/// A DM-written probe: a component with no simulation of its own, so the
/// watch path (registration checks, evaluation, stale filtering, lanes) is
/// exercised end to end from DM tests.
#[vg::component(domain = test_domain, kind = 1, owner = main)]
#[cfg_attr(feature = "inproc", derive(serde::Serialize, serde::Deserialize))]
pub struct Probe {
    #[vg(config, unit = "kPa", default = 0.0, hysteresis = 0.5)]
    kpa: f32,
    #[vg(config, unit = "K", default = 0.0, hysteresis = 0.5)]
    kelvin: f32,
}

// --- Argument helpers ------------------------------------------------------------

fn subscriber(v: &HostValue) -> Result<Subscriber> {
    let s = whole(v, "subscriber")?;
    if s == 0 || s > MAX_SUBSCRIBER {
        bail!("bad subscriber {s}");
    }
    Ok(s)
}

fn lane(v: &HostValue) -> Result<Lane> {
    let id = whole(v, "lane")?;
    Lane::from_id(u8::try_from(id)?).ok_or_else(|| eyre!("bad lane {id}"))
}

fn cmp(v: &HostValue) -> Result<Cmp> {
    match whole(v, "cmp")? {
        0 => Ok(Cmp::Above),
        1 => Ok(Cmp::Below),
        2 => Ok(Cmp::AboveStrict),
        3 => Ok(Cmp::BelowStrict),
        c => Err(eyre!(
            "bad comparison {c} (0 above, 1 below, 2 above strictly, 3 below strictly)"
        )),
    }
}

/// A watched cell: a number (a `vg_entity`, a gas arena id), or a turf datum
/// (the solid field's cell is its ref).
fn cell_arg(v: &HostValue) -> Result<u32> {
    match v.get_number() {
        Ok(_) => whole(v, "cell"),
        Err(_) => Ok(v.get_ref()?),
    }
}

fn token(e: EntityId) -> HostValue {
    HostValue::from(entity_value(e))
}

fn yes(b: bool) -> HostValue {
    HostValue::from(if b { 1.0f32 } else { 0.0 })
}

pub(crate) fn channels(code: u32) -> Result<Vec<ChannelInfo>> {
    registry::with_domain(world_kind_domain(code), |d| d.channels())
        .ok_or_else(|| eyre!("code {code} has no watch port"))
}

fn channel(chans: &[ChannelInfo], v: &HostValue) -> Result<ChannelId> {
    let ch = whole(v, "channel")?;
    if ch as usize >= chans.len() {
        bail!("bad channel {ch}");
    }
    Ok(ChannelId(u8::try_from(ch)?))
}

fn hysteresis(v: &HostValue) -> Result<Option<f32>> {
    let h = num(v)?;
    Ok((h >= 0.0).then_some(h))
}

fn level(
    code: u32,
    ch: &HostValue,
    cmp_v: &HostValue,
    value: &HostValue,
    h: &HostValue,
    both: bool,
) -> Result<Level> {
    let chans = channels(code)?;
    let ch = channel(&chans, ch)?;
    Ok(Level {
        ch,
        cmp: cmp(cmp_v)?,
        limit: Quantity::new(num(value)?, chans[ch.index()].unit),
        hysteresis: hysteresis(h)?,
        edge: if both { Edge::Both } else { Edge::Enter },
    })
}

/// Removes a watch the sense table registered under the hub (no scheduler subscription stands behind it).
pub(crate) fn hub_unwatch(code: u32, port: u8, id: vg_core::outbox::WatchId) {
    registry::with_domain(world_kind_domain(code), |d| d.unwatch(port, id));
}

fn unwatch(what: Subscription) {
    if let Subscription::Watch { code, port, id } = what {
        registry::with_domain(world_kind_domain(code), |d| d.unwatch(port, id));
    }
}

/// Registers `cond` on `code`'s watch port (outside the world borrow: a
/// port may reach the world itself) and records it as a subscription.
fn watch(
    code: &HostValue,
    sub: &HostValue,
    lane_v: &HostValue,
    cond: &Cond,
) -> Result<HostValue> {
    let code = whole(code, "code")?;
    let sub = subscriber(sub)?;
    let lane = lane(lane_v)?;
    let (port, id) = registry::with_domain(world_kind_domain(code), |d| d.watch(sub, lane, cond))
        .ok_or_else(|| eyre!("code {code} has no watch port"))?
        .map_err(|e| eyre!("{e}"))?;
    Ok(token(with_world(|w| {
        w.sched_watch(sub, code, port, id).map_err(|e| eyre!("{e}"))
    })?))
}

fn subscription(v: &HostValue) -> Option<EntityId> {
    decode(num(v).ok()?).ok()
}

// --- Binds ---------------------------------------------------------------------

/// One scheduler step at wheel tick `now`: evaluates the main-owned watches,
/// collects every watch port's wakes (the registry: world kinds, the turf
/// solid, gas handles), fires due timers and rate crossings, dispatches key
/// publications, and returns up to `budget` normal/background wakes (urgent
/// ones always), each with its source resolved for DM: the cell of a watch
/// wake (a gas handle, a component's `vg_entity`, a turf's `ref`), the key
/// id of a key wake (with its kind), or the timer's or rate model's token.
///
/// Also returns the wakes' watch-table owners (`watch index -> subscriber`),
/// which `ThresholdSet` crossings are matched against. Driven by
/// [`crate::frame`] only.
pub(crate) fn step(
    now: Tick,
    budget: usize,
) -> Result<(Vec<Record>, std::collections::HashMap<u32, Subscriber>)> {
    // Phase timings (last step, microseconds) for PERF_PROFILE's rust_metrics.
    let t0 = std::time::Instant::now();
    with_world(|w| {
        w.evaluate_main_watches();
        Ok(())
    })?;
    let t1 = std::time::Instant::now();
    let mut watch_wakes: Vec<Wake> = Vec::new();
    registry::for_each(|id, d| {
        let at = std::time::Instant::now();
        d.take_wakes(&mut watch_wakes);
        #[allow(clippy::cast_possible_truncation)]
        crate::metrics::registry()
            .counter(&format!("frame.us.sched_domain_{id}"))
            .add(at.elapsed().as_micros() as u64);
    });
    // The sense sets' wakes stay here: DM hears their crossings as band records (`crate::sense`), not as lane wakes.
    watch_wakes.retain(|wk| wk.subscriber != crate::sense::SENSE_HUB);
    let owners = watch_wakes
        .iter()
        .map(|wk| (wk.watch.index, wk.subscriber))
        .collect();
    let t2 = std::time::Instant::now();
    let wakes = with_world(|w| Ok(w.sched_step(now, budget, &watch_wakes)))?;
    {
        let metrics = crate::metrics::registry();
        metrics
            .gauge("world_step.evaluate_main_us")
            .set((t1 - t0).as_secs_f64() * 1e6);
        metrics
            .gauge("world_step.domain_wakes_us")
            .set((t2 - t1).as_secs_f64() * 1e6);
        metrics
            .gauge("world_step.sched_us")
            .set(t2.elapsed().as_secs_f64() * 1e6);
        // Cumulative, so a bench window's cost per part is the difference of two marks.
        #[allow(clippy::cast_possible_truncation)]
        {
            metrics
                .counter("frame.us.sched_evaluate")
                .add((t1 - t0).as_micros() as u64);
            metrics
                .counter("frame.us.sched_step")
                .add(t2.elapsed().as_micros() as u64);
        }
    }
    let mut out = Vec::with_capacity(wakes.len());
    for (w, e) in wakes {
        #[allow(clippy::cast_precision_loss)]
        let (source, kind) = match e {
            Some(e) => (entity_value(e), 0.0),
            None => (w.source as f32, 0.0),
        };
        out.push(Record {
            subscriber: w.subscriber,
            lane: w.lane as u8,
            reason: w.reason,
            source,
            kind,
        });
    }
    Ok((out, owners))
}

/// One wake as the frame reports it.
pub(crate) struct Record {
    pub subscriber: Subscriber,
    pub lane: u8,
    pub reason: u32,
    pub source: f32,
    pub kind: f32,
}

/// `qdel(watch)`: drops one subscription. Returns 1 if the token was live.
/// @dm-signature (token_v: num) -> num
#[auxmacros::bind("/proc/world_cancel")]
fn world_cancel(token_v: HostValue) -> Result<HostValue> {
    let Some(e) = subscription(&token_v) else {
        return Ok(yes(false));
    };
    let what = with_world(|w| Ok(w.unsubscribe(e)))?;
    if let Some(what) = what {
        unwatch(what);
    }
    Ok(yes(what.is_some()))
}

/// `watch Destroy()`: drops every subscription and pending wake of `subscriber`.
/// Returns how many subscriptions it had.
/// @dm-signature (sub: num) -> num
#[auxmacros::bind("/proc/world_clear")]
fn world_clear(sub: HostValue) -> Result<HostValue> {
    let sub = subscriber(&sub)?;
    let (n, watches) = with_world(|w| Ok((w.subscriptions(Some(sub)), w.clear_subscriber(sub))))?;
    watches.into_iter().for_each(unwatch);
    #[allow(clippy::cast_precision_loss)]
    Ok(HostValue::from(n as f32))
}

/// Live subscriptions of `subscriber` (tests and the audit).
/// @dm-signature (sub: num) -> num
#[auxmacros::bind("/proc/world_subscriptions")]
fn world_subscriptions(sub: HostValue) -> Result<HostValue> {
    let sub = subscriber(&sub)?;
    #[allow(clippy::cast_precision_loss)]
    with_world(|w| Ok(HostValue::from(w.subscriptions(Some(sub)) as f32)))
}

/// Scheduler counters as a flat list: timers pending (rate crossings), rate
/// crossings fired, rate models, live subscriptions, wakes received, merged,
/// delivered, deferred, 0, backlog urgent/normal/background, 0.
/// @dm-signature () -> list
#[auxmacros::bind("/proc/world_sched_stats")]
fn world_sched_stats() -> Result<HostValue> {
    let v = with_world(|w| {
        let r = w.sched_metrics();
        let (received, merged, delivered, deferred, b) = w.sched_lanes();
        #[allow(clippy::cast_precision_loss)]
        Ok(vec![
            r.timers_pending as f32,
            r.crossings_fired as f32,
            r.models as f32,
            w.subscriptions(None) as f32,
            received as f32,
            merged as f32,
            delivered as f32,
            deferred as f32,
            0.0,
            b[0] as f32,
            b[1] as f32,
            b[2] as f32,
            0.0,
        ])
    })?;
    list(v)
}

// --- Watches ---------------------------------------------------------------------

/// `om_world_on_change`: wakes when any channel in `mask` of `cell` moves past its
/// hysteresis. Returns the token.
/// @dm-signature (code: num, sub: num, lane: num, cell: num, mask: num) -> num
#[auxmacros::bind("/proc/world_watch_changed")]
fn world_watch_changed(
    code: HostValue,
    sub: HostValue,
    lane: HostValue,
    cell: HostValue,
    mask: HostValue,
) -> Result<HostValue> {
    let cond = Cond::Changed {
        cell: cell_arg(&cell)?,
        mask: whole(&mask, "mask")?,
    };
    watch(&code, &sub, &lane, &cond)
}

/// `om_world_when` threshold: `cmp` 0 above / 1 below `value` on channel `ch`;
/// `hysteresis` < 0 takes the channel's; `both_edges` also wakes on leaving.
/// @dm-signature (code: num, sub: num, lane: num, cell: num, ch: num, cmp: num, value: num, hysteresis: num, both_edges: num) -> num
#[auxmacros::bind("/proc/world_watch_threshold")]
fn world_watch_threshold(
    code: HostValue,
    sub: HostValue,
    lane: HostValue,
    cell: HostValue,
    ch: HostValue,
    cmp: HostValue,
    value: HostValue,
    hysteresis: HostValue,
    both_edges: HostValue,
) -> Result<HostValue> {
    let c = whole(&code, "code")?;
    let cond = Cond::Threshold {
        cell: cell_arg(&cell)?,
        level: level(c, &ch, &cmp, &value, &hysteresis, both_edges.is_true())?,
    };
    watch(&code, &sub, &lane, &cond)
}

/// `om_world_when` band: wakes when `cell`'s channel `ch` moves into a
/// different band of the increasing `levels` list (and once at registration).
/// @dm-signature (code: num, sub: num, lane: num, cell: num, ch: num, levels: list(num), hysteresis: num) -> num
#[auxmacros::bind("/proc/world_watch_band")]
fn world_watch_band(
    code: HostValue,
    sub: HostValue,
    lane: HostValue,
    cell: HostValue,
    ch: HostValue,
    levels: HostValue,
    hysteresis: HostValue,
) -> Result<HostValue> {
    let chans = channels(whole(&code, "code")?)?;
    let ch_id = channel(&chans, &ch)?;
    let levels = levels
        .held_list()?
        .iter()
        .map(|v| Ok(v.get_number()?))
        .collect::<Result<Vec<f32>>>()?;
    let cond = Cond::Band {
        cell: cell_arg(&cell)?,
        ch: ch_id,
        unit: chans[ch_id.index()].unit,
        levels,
        hysteresis: self::hysteresis(&hysteresis)?,
        start: None,
    };
    watch(&code, &sub, &lane, &cond)
}

/// `om_world_when` difference: `a - b` (or `|a - b|` with `abs`) on channel
/// `ch` crosses `value` like a threshold.
/// @dm-signature (code: num, sub: num, lane: num, a: num, b: num, ch: num, cmp: num, value: num, hysteresis: num, abs: num) -> num
#[auxmacros::bind("/proc/world_watch_difference")]
fn world_watch_difference(
    code: HostValue,
    sub: HostValue,
    lane: HostValue,
    a: HostValue,
    b: HostValue,
    ch: HostValue,
    cmp: HostValue,
    value: HostValue,
    hysteresis: HostValue,
    abs: HostValue,
) -> Result<HostValue> {
    let c = whole(&code, "code")?;
    let cond = Cond::Difference {
        a: cell_arg(&a)?,
        b: cell_arg(&b)?,
        level: level(c, &ch, &cmp, &value, &hysteresis, false)?,
        abs: abs.is_true(),
    };
    watch(&code, &sub, &lane, &cond)
}

/// `ThresholdSet` watch (the heat ledger's): entries are added with
/// `vg_world_watch_set_add`; every crossing of an entry leaves in the frame
/// outbox as a CROSSED record whose band is the entry's payload.
/// @dm-signature (code: num, sub: num, lane: num, cell: num, ch: num) -> num
#[auxmacros::bind("/proc/world_watch_set")]
fn world_watch_set(
    code: HostValue,
    sub: HostValue,
    lane: HostValue,
    cell: HostValue,
    ch: HostValue,
) -> Result<HostValue> {
    let c = whole(&code, "code")?;
    let chans = channels(c)?;
    let ch_id = channel(&chans, &ch)?;
    let cond = Cond::ThresholdSet {
        cell: cell_arg(&cell)?,
        ch: ch_id,
    };
    watch(&code, &sub, &lane, &cond)
}

/// The watch (registry code, port and id) behind a set watch's token.
fn watch_of(token_v: &HostValue) -> Result<(u32, u8, vg_core::outbox::WatchId)> {
    let e = subscription(token_v).ok_or_else(|| eyre!("bad watch token"))?;
    with_world(|w| Ok(w.sched_watch_of(e)))?.ok_or_else(|| eyre!("stale watch token"))
}

/// Adds (or replaces, by `payload`) an entry of a set watch: crosses
/// `limit` per `cmp` (0 above, 1 below) on channel `ch` (the watch's own), in
/// that channel's unit, reporting `payload` and `generation` (stale generations
/// are dropped on the main thread).
/// @dm-signature (token_v: num, ch: num, payload: num, generation: num, cmp_v: num, limit: num, both_edges: num) -> null
#[auxmacros::bind("/proc/world_watch_set_add")]
fn world_watch_set_add(
    token_v: HostValue,
    ch: HostValue,
    payload: HostValue,
    generation: HostValue,
    cmp_v: HostValue,
    limit: HostValue,
    both_edges: HostValue,
) -> Result<HostValue> {
    let (code, port, id) = watch_of(&token_v)?;
    let chans = channels(code)?;
    let unit = chans[channel(&chans, &ch)?.index()].unit;
    let entry = vg_core::watch::SetEntry {
        payload: whole(&payload, "payload")?,
        generation: whole(&generation, "generation")?,
        cmp: cmp(&cmp_v)?,
        limit: Quantity::new(num(&limit)?, unit),
        hysteresis: None,
        edge: if both_edges.is_true() {
            Edge::Both
        } else {
            Edge::Enter
        },
        start: None,
    };
    registry::with_domain(world_kind_domain(code), |d| d.add_entry(port, id, entry))
        .ok_or_else(|| eyre!("code {code} has no watch port"))?
        .map_err(|e| eyre!("{e}"))?;
    Ok(HostValue::null())
}

/// Removes a set watch's entry by payload.
/// @dm-signature (token_v: num, payload: num) -> null
#[auxmacros::bind("/proc/world_watch_set_remove")]
fn world_watch_set_remove(token_v: HostValue, payload: HostValue) -> Result<HostValue> {
    let (code, port, id) = watch_of(&token_v)?;
    let payload = whole(&payload, "payload")?;
    registry::with_domain(world_kind_domain(code), |d| {
        d.remove_entry(port, id, payload)
    });
    Ok(HostValue::null())
}

/// The index of channel `name` on watch port `code` (`null` if it has none).
/// @dm-signature (code: num, name: text) -> num
#[auxmacros::bind("/proc/world_channel")]
fn world_channel(code: HostValue, name: HostValue) -> Result<HostValue> {
    let chans = channels(whole(&code, "code")?)?;
    let name = name.get_string()?;
    #[allow(clippy::cast_precision_loss)]
    Ok(chans
        .iter()
        .position(|c| c.name.eq_ignore_ascii_case(&name))
        .map_or_else(HostValue::null, |i| HostValue::from(i as f32)))
}

// --- Rate models -------------------------------------------------------------------

fn add_model(model: impl FnOnce(f64) -> RateModel) -> Result<HostValue> {
    #[allow(clippy::cast_precision_loss)]
    let e = with_world(|w| {
        let now = w.sched_now() as f64;
        w.rate_add(model(now)).map_err(|e| eyre!("{e}"))
    })?;
    Ok(token(e))
}

fn bound(v: &HostValue, default: f64) -> f64 {
    v.get_number().map_or(default, f64::from)
}

/// A linear model starting at `v0` now, changing by `rate` per tick,
/// clamped to [`min`, `max`] (null for unbounded). Returns the model id.
/// @dm-signature (v0: num, rate: num, min: num, max: num) -> num
#[auxmacros::bind("/proc/world_rate_linear")]
fn world_rate_linear(
    v0: HostValue,
    rate: HostValue,
    min: HostValue,
    max: HostValue,
) -> Result<HostValue> {
    let (v0, rate) = (f64::from(num(&v0)?), f64::from(num(&rate)?));
    let (min, max) = (bound(&min, f64::NEG_INFINITY), bound(&max, f64::INFINITY));
    add_model(|t0| RateModel::Linear {
        v0,
        rate,
        t0,
        min,
        max,
    })
}

/// A model relaxing from `v0` toward `target` at `k` per tick
/// (`target + (v0 - target) e^(-k t)`). Returns the model id.
/// @dm-signature (v0: num, target: num, k: num) -> num
#[auxmacros::bind("/proc/world_rate_relax")]
fn world_rate_relax(v0: HostValue, target: HostValue, k: HostValue) -> Result<HostValue> {
    let k = f64::from(num(&k)?);
    // `!(k > 0.0)` also rejects NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(k > 0.0) {
        bail!("relax rate must be positive");
    }
    let (v0, target) = (f64::from(num(&v0)?), f64::from(num(&target)?));
    add_model(|t0| RateModel::Relax { target, v0, k, t0 })
}

/// A store with named inflow/outflow terms (`vg_world_rate_set_term`), clamped.
/// @dm-signature (v0: num, min: num, max: num) -> num
#[auxmacros::bind("/proc/world_rate_sum")]
fn world_rate_sum(v0: HostValue, min: HostValue, max: HostValue) -> Result<HostValue> {
    let v0 = f64::from(num(&v0)?);
    let (min, max) = (bound(&min, f64::NEG_INFINITY), bound(&max, f64::INFINITY));
    add_model(|t0| RateModel::Sum {
        v0,
        t0,
        terms: Vec::new(),
        min,
        max,
    })
}

fn update(
    model: &HostValue,
    change: impl FnOnce(&mut RateModel) -> Result<()>,
) -> Result<HostValue> {
    let e = subscription(model).ok_or_else(|| eyre!("bad rate model {model:?}"))?;
    let mut result = Ok(());
    if !with_world(|w| Ok(w.rate_update(e, |m| result = change(m))))? {
        bail!("stale rate model");
    }
    result?;
    Ok(HostValue::null())
}

/// Sets a model's value now (the rate continues from it).
/// @dm-signature (model: num, value: num) -> null
#[auxmacros::bind("/proc/world_rate_set")]
fn world_rate_set(model: HostValue, value: HostValue) -> Result<HostValue> {
    let value = f64::from(num(&value)?);
    update(&model, |m| {
        match m {
            RateModel::Linear { v0, .. }
            | RateModel::Relax { v0, .. }
            | RateModel::Sum { v0, .. } => *v0 = value,
        }
        Ok(())
    })
}

/// Sets a linear model's rate per tick (or a relax model's target).
/// @dm-signature (model: num, rate: num) -> null
#[auxmacros::bind("/proc/world_rate_set_rate")]
fn world_rate_set_rate(model: HostValue, rate: HostValue) -> Result<HostValue> {
    let r = f64::from(num(&rate)?);
    update(&model, |m| {
        match m {
            RateModel::Linear { rate, .. } => *rate = r,
            RateModel::Relax { target, .. } => *target = r,
            RateModel::Sum { .. } => {
                bail!("a sum model's rate is its terms; use vg_world_rate_set_term");
            }
        }
        Ok(())
    })
}

/// Sets (or, with rate 0, removes) term `term` of a sum model.
/// @dm-signature (model: num, term: num, rate: num) -> null
#[auxmacros::bind("/proc/world_rate_set_term")]
fn world_rate_set_term(
    model: HostValue,
    term: HostValue,
    rate: HostValue,
) -> Result<HostValue> {
    let term = whole(&term, "term")?;
    let r = f64::from(num(&rate)?);
    update(&model, |m| {
        let RateModel::Sum { terms, .. } = m else {
            bail!("not a sum model");
        };
        terms.retain(|t| t.0 != term);
        if r != 0.0 {
            terms.push((term, r));
        }
        Ok(())
    })
}

/// The model's value now.
/// @dm-signature (model: num) -> num
#[auxmacros::bind("/proc/world_rate_read")]
fn world_rate_read(model: HostValue) -> Result<HostValue> {
    let e = subscription(&model).ok_or_else(|| eyre!("bad rate model {model:?}"))?;
    #[allow(clippy::cast_possible_truncation)]
    let v = with_world(|w| w.rate_read(e).ok_or_else(|| eyre!("stale rate model")))? as f32;
    Ok(HostValue::from(v))
}

/// Wakes `subscriber` whenever the model enters `cmp level` (0 above: `v >=
/// level`, 1 below), at the exact predicted crossing tick; at once if it
/// already holds. Returns the token.
/// @dm-signature (model: num, sub: num, lane_v: num, cmp_v: num, level: num) -> num
#[auxmacros::bind("/proc/world_rate_watch")]
fn world_rate_watch(
    model: HostValue,
    sub: HostValue,
    lane_v: HostValue,
    cmp_v: HostValue,
    level: HostValue,
) -> Result<HostValue> {
    let e = subscription(&model).ok_or_else(|| eyre!("bad rate model {model:?}"))?;
    let (sub, lane, cmp) = (subscriber(&sub)?, lane(&lane_v)?, cmp(&cmp_v)?);
    let level = f64::from(num(&level)?);
    let t = with_world(|w| {
        w.rate_watch(e, sub, lane, cmp, level)
            .map_err(|_| eyre!("stale rate model or bad level"))
    })?;
    Ok(token(t))
}

/// Removes a model and its watches. Returns 1 if it was live.
/// @dm-signature (model: num) -> num
#[auxmacros::bind("/proc/world_rate_remove")]
fn world_rate_remove(model: HostValue) -> Result<HostValue> {
    let Some(e) = subscription(&model) else {
        return Ok(yes(false));
    };
    with_world(|w: &mut World| Ok(yes(w.rate_remove(e))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gas::mix::{self, MixRef};
    use vg_gas::cell::gas_ch;
    use vg_gas::gas::Mixture;

    #[test]
    fn a_gas_handle_watch_wakes_through_the_scheduler() {
        with_world(|_| Ok(())).unwrap();
        let mut tank = Mixture::from_vol(70.0);
        tank.set_moles(0, 10.0);
        tank.set_temperature(293.15);
        let r = MixRef::Main(mix::alloc(tank.clone()).unwrap());
        let cond = Cond::Changed {
            cell: r.id(),
            mask: gas_ch::PRESSURE.bit(),
        };
        let (port, id) = registry::with_domain(world_kind_domain(GAS_HANDLES), |d| {
            d.watch(7, Lane::Urgent, &cond)
        })
        .unwrap()
        .unwrap();
        with_world(|w| {
            w.sched_watch(7, GAS_HANDLES, port, id)
                .map_err(|e| eyre!("{e}"))
        })
        .unwrap();
        let step = |now| {
            let mut wakes = Vec::new();
            registry::for_each(|_, d| d.take_wakes(&mut wakes));
            with_world(|w| Ok(w.sched_step(now, 100, &wakes))).unwrap()
        };
        assert!(step(1).is_empty());
        let mut after = tank.clone();
        after.set_moles(0, 20.0);
        mix::store(r, &tank, &after);
        let woke = step(2);
        assert_eq!(woke.len(), 1, "{woke:?}");
    }

    /// A band watch on a main-owned mixture's pressure (what `watched(A, WATCH_GAS, ...)` arms): the registration reports the starting
    /// band once, a change inside a band wakes nothing, and a move into another band wakes once, up or down.
    #[test]
    fn a_gas_handle_band_watch_wakes_only_on_a_band_change() {
        with_world(|_| Ok(())).unwrap();
        let mut tank = Mixture::from_vol(70.0);
        tank.set_moles(0, 10.0);
        tank.set_temperature(293.15);
        let r = MixRef::Main(mix::alloc(tank.clone()).unwrap());
        let chans = channels(GAS_HANDLES).unwrap();
        let ch = gas_ch::PRESSURE;
        let cond = Cond::Band {
            cell: r.id(),
            ch,
            unit: chans[ch.index()].unit,
            levels: vec![100.0, 500.0],
            hysteresis: None,
            start: None,
        };
        let (port, id) = registry::with_domain(world_kind_domain(GAS_HANDLES), |d| {
            d.watch(9, Lane::Urgent, &cond)
        })
        .unwrap()
        .unwrap();
        with_world(|w| {
            w.sched_watch(9, GAS_HANDLES, port, id)
                .map_err(|e| eyre!("{e}"))
        })
        .unwrap();
        let step = |now| {
            let mut wakes = Vec::new();
            registry::for_each(|_, d| d.take_wakes(&mut wakes));
            with_world(|w| Ok(w.sched_step(now, 100, &wakes))).unwrap()
        };
        let set = |from: &Mixture, moles: f32| {
            let mut after = from.clone();
            after.set_moles(0, moles);
            mix::store(r, from, &after);
            after
        };
        assert_eq!(
            step(1).len(),
            1,
            "the registration reports the starting band"
        );
        assert!(step(2).is_empty(), "no change, no wake");
        // 348 kPa -> 730 kPa: band 1 -> 2.
        let up = set(&tank, 21.0);
        assert_eq!(step(3).len(), 1, "a move into the next band wakes once");
        // 730 kPa -> 696 kPa: still band 2.
        let inside = set(&up, 20.0);
        assert!(step(4).is_empty(), "a change inside a band wakes nothing");
        // 696 kPa -> 70 kPa: band 2 -> 0.
        let _ = set(&inside, 2.0);
        assert_eq!(step(5).len(), 1, "a fall across two levels wakes once");
    }
}
