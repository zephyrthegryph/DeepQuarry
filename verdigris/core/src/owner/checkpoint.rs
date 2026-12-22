//! Owned decode and borrowed encode for one idle domain. Keep the existing
//! mailbox pair attached to the worker. A save never consumes a publication.
use super::*;
use serde::{Deserialize, Serialize, Serializer};

#[derive(Deserialize)]
pub struct DomainImage<V, C> {
    commands: CommandBuffer<Op<V, C>>,
    overlay: Overlay<V>,
    pinned: Arc<View<V>>,
    inbox: Option<Arc<View<V>>>,
    notifications: Option<Outbox<V>>,
    collected: Outbox<V>,
    fallback: Option<Fallback<V>>,
    ticks: u32,
    journal: Vec<u32>,
    start: u64,
    store: CowStore<V>,
    pending: Batch<Op<V, C>>,
    applied: Seq,
    version: u64,
    shortfall: f64,
    outbox: Outbox<V>,
    crossings: Vec<(String, f64)>,
}

pub(crate) struct SaveDomain<'a, D: Domain>(
    pub &'a MainPort<D>,
    pub crate::frame::Ref<'a, DomainState<D>>,
);

impl<D: Domain> Serialize for SaveDomain<'_, D>
where
    D::Value: Serialize,
    D::Command: Serialize,
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeTuple;
        let Self(p, d) = self;
        let mut out = serializer.serialize_tuple(17)?;
        out.serialize_element(&p.commands)?;
        out.serialize_element(&p.overlay)?;
        out.serialize_element(&p.pinned)?;
        let view = p.inbox.take();
        let saved = out.serialize_element(&view);
        if let Some(view) = view {
            p.inbox.put(view);
        }
        saved?;
        let batch = p.outbox_inbox.collect();
        let saved = out.serialize_element(&batch);
        if let Some(batch) = batch {
            p.outbox_inbox.publish(batch);
        }
        saved?;
        out.serialize_element(&p.collected)?;
        out.serialize_element(&p.fallback)?;
        out.serialize_element(&p.ticks_since_view)?;
        out.serialize_element(&p.journal)?;
        out.serialize_element(&p.journal_start)?;
        out.serialize_element(&d.store)?;
        out.serialize_element(&d.pending)?;
        out.serialize_element(&d.applied_through)?;
        out.serialize_element(&d.version)?;
        out.serialize_element(&d.shortfall_total)?;
        out.serialize_element(&d.outbox)?;
        out.serialize_element(&d.crossings)?;
        out.end()
    }
}

pub(crate) fn previous<D: Domain>(state: &DomainState<D>) -> Option<Arc<dyn Any + Send + Sync>> {
    if state.version == 0 {
        return None;
    }
    Some(Arc::new(View {
        store: state.store.snapshot(),
        version: state.version,
        applied_through: state.applied_through,
        shortfall_total: state.shortfall_total,
    }))
}

pub(crate) fn named_totals<D: Domain>(
    rows: Vec<(String, f64)>,
) -> Result<Vec<(&'static str, f64)>, &'static str> {
    let mut known = Vec::new();
    D::conserved(&D::Value::default(), &mut |name, _| known.push(name));
    rows.into_iter()
        .map(|(name, value)| {
            known
                .iter()
                .copied()
                .find(|n| *n == name)
                .map(|n| (n, value))
                .ok_or("unknown conserved quantity")
        })
        .collect()
}

pub(crate) fn install<D: Domain>(
    p: &mut MainPort<D>,
    d: &mut DomainState<D>,
    x: DomainImage<D::Value, D::Command>,
) -> Result<(), &'static str> {
    d.crossings = named_totals::<D>(x.crossings)?;
    p.commands = x.commands;
    p.overlay = x.overlay;
    p.pinned = x.pinned;
    drop(p.inbox.take());
    if let Some(view) = x.inbox {
        p.inbox.put(view);
    }
    drop(p.outbox_inbox.collect());
    if let Some(batch) = x.notifications {
        p.outbox_inbox.publish(batch);
    }
    p.collected = x.collected;
    p.fallback = x.fallback;
    p.ticks_since_view = x.ticks;
    p.journal = x.journal;
    p.journal_start = x.start;
    d.store = x.store;
    d.pending = x.pending;
    d.applied_through = x.applied;
    d.version = x.version;
    d.shortfall_total = x.shortfall;
    d.outbox = x.outbox;
    Ok(())
}
