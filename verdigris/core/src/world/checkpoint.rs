//! Component snapshots use the schema installed by the builder. Resource
//! handles never leave this process. Restore bypasses gameplay setters.
use super::*;
use crate::owner::checkpoint::DomainImage;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(bound(
    deserialize = "C: Deserialize<'de>, <C::Kind as Domain>::Command: Deserialize<'de>"
))]
pub struct KindImage<C: Component> {
    name: String,
    main: MainKind<C>,
    worker: WorkerKind<C>,
    main_watches: Option<MainWatches<C>>,
    domain: Option<DomainImage<C, <C::Kind as Domain>::Command>>,
    watches: Option<(WatchPort<C::Kind>, WatchState<C::Kind>)>,
}

impl World {
    pub fn serialize_kind<C, S>(&mut self, serializer: S) -> Result<S::Ok, S::Error>
    where
        C: Component + Serialize,
        <C::Kind as Domain>::Command: Serialize,
        S: serde::Serializer,
    {
        use serde::ser::{Error, SerializeTuple};
        self.sim.wait_for_frame();
        let k = self
            .kind_of::<C>()
            .ok_or_else(|| S::Error::custom(C::NAME))?;
        let e = self.kinds[usize::from(k)]
            .as_any()
            .downcast_ref::<KindEntry<C>>()
            .ok_or_else(|| S::Error::custom(C::NAME))?;
        let mut out = serializer.serialize_tuple(6)?;
        out.serialize_element(C::NAME)?;
        out.serialize_element(&*self.main.get(e.main))?;
        self.sim
            .with_idle_world(|res| out.serialize_element(&*res.get(e.worker)))
            .ok_or_else(|| S::Error::custom("busy component worker"))??;
        out.serialize_element(&e.main_watches)?;
        out.serialize_element(&e.domain.map(|key| self.sim.save_domain(key)))?;
        if let Some(key) = e.worker_watches {
            let (port, state) = self.sim.save_watch(key.domain());
            out.serialize_element(&Some((port, &*state)))?;
        } else {
            out.serialize_element(&None::<()>)?;
        }
        out.end()
    }

    pub fn restore_kind<C: Component>(&mut self, data: KindImage<C>) -> Result<(), &'static str> {
        self.sim.wait_for_frame();
        let k = self.kind_of::<C>().ok_or(C::NAME)?;
        let e = self.kinds[usize::from(k)]
            .as_kind_mut()
            .downcast_mut::<KindEntry<C>>()
            .ok_or(C::NAME)?;
        if data.name != C::NAME
            || data.domain.is_some() != e.domain.is_some()
            || data.main_watches.is_some() != e.main_watches.is_some()
            || data.watches.is_some() != e.worker_watches.is_some()
        {
            return Err("incompatible component schema");
        }
        *self.main.get_mut(e.main) = data.main;
        self.sim
            .with_idle_world(|res| *res.get_mut(e.worker) = data.worker)
            .ok_or("busy component worker")?;
        e.main_watches = data.main_watches;
        if let (Some(key), Some(domain)) = (e.domain, data.domain) {
            self.sim.restore_domain(key, domain)?;
        }
        if let (Some(key), Some(watches)) = (e.worker_watches, data.watches) {
            self.sim.restore_watch(key.domain(), watches)?;
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct LawImage {
    name: String,
    activity: Activity,
    seen: Vec<u64>,
    timers: BinaryHeap<Reverse<(u64, u32)>>,
    stepped: u32,
}

#[derive(Serialize, Deserialize)]
struct PhaseImage {
    wakes: Vec<u32>,
    events: EventSink,
    violations: Vec<(String, f64, f64, f64)>,
    ledger: crate::conservation::LedgerImage,
    seen: Vec<((usize, String), f64)>,
}

fn violations(data: &[Violation]) -> Vec<(String, f64, f64, f64)> {
    data.iter()
        .map(|v| (v.name.to_owned(), v.delta, v.expected, v.tolerance))
        .collect()
}

fn restore_violations(
    data: Vec<(String, f64, f64, f64)>,
    c: &Conservation,
) -> Result<Vec<Violation>, &'static str> {
    data.into_iter()
        .map(|(n, delta, expected, tolerance)| {
            let &(name, _) = c
                .declared
                .iter()
                .find(|(name, _)| *name == n)
                .ok_or("unknown ledger violation")?;
            Ok(Violation {
                name,
                delta,
                expected,
                tolerance,
            })
        })
        .collect()
}

impl PhaseImage {
    fn read(
        res: &Resources,
        wakes: Res<FrameWakes>,
        out: Res<FrameOut>,
        cons: Res<Conservation>,
    ) -> Self {
        let c = res.get(cons);
        let o = res.get(out);
        Self {
            wakes: res.get(wakes).entities.clone(),
            events: o.events.clone(),
            violations: violations(&o.violations),
            ledger: c.ledger.image(),
            seen: c
                .seen
                .iter()
                .map(|&((i, n), v)| ((i, n.to_owned()), v))
                .collect(),
        }
    }

    fn write(
        self,
        res: &mut Resources,
        wakes: Res<FrameWakes>,
        out: Res<FrameOut>,
        cons: Res<Conservation>,
    ) -> Result<(), &'static str> {
        let c = res.get_mut(cons);
        c.ledger.load_image(self.ledger, &c.declared)?;
        c.seen.clear();
        for ((i, name), value) in self.seen {
            let &(key, _) = c
                .declared
                .iter()
                .find(|(n, _)| *n == name)
                .ok_or("unknown crossing quantity")?;
            c.seen.push(((i, key), value));
        }
        let violations = restore_violations(self.violations, c)?;
        *res.get_mut(out) = FrameOut {
            events: self.events,
            violations,
        };
        res.get_mut(wakes).entities = self.wakes;
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub struct SimulationImage<G> {
    grid: Grid,
    main: PhaseImage,
    worker: PhaseImage,
    laws: Vec<LawImage>,
    violations: Vec<(String, f64, f64, f64)>,
    global: G,
}

impl World {
    pub fn save_simulation<G: Clone + Send + Sync + 'static>(
        &mut self,
    ) -> Result<SimulationImage<G>, &'static str> {
        self.sim.wait_for_frame();
        let &(id, Phase::Worker) = self
            .globals
            .get(&TypeId::of::<G>())
            .ok_or("missing worker global")?
        else {
            return Err("wrong global phase");
        };
        let (main, worker) = self.checkpoints;
        self.sim
            .with_idle_world(|res| {
                // Globals are input to the next worker frame. At the barrier no
                // worker can observe them until that dispatch.
                for set in self.pending_globals.drain(..) {
                    set(res);
                }
                let laws = self
                    .laws
                    .iter()
                    .map(|&(name, phase, key)| {
                        let ls = match phase {
                            Phase::Main => self.main.get(key),
                            Phase::Worker => res.get(key),
                        };
                        LawImage {
                            name: name.to_owned(),
                            activity: ls.activity.clone(),
                            seen: ls.seen.clone(),
                            timers: ls.timers.clone(),
                            stepped: ls.stepped,
                        }
                    })
                    .collect();
                SimulationImage {
                    grid: (*self.main.get(self.grid.expect("grid schema").0)).clone(),
                    main: PhaseImage::read(&self.main, self.main_wakes, self.main_out, main),
                    worker: PhaseImage::read(res, self.worker_wakes, self.worker_out, worker),
                    laws,
                    violations: violations(&self.violations),
                    global: (*res.get(Res::<G>::from_id(id))).clone(),
                }
            })
            .ok_or("worker did not settle")
    }

    pub fn restore_simulation<G: Send + Sync + 'static>(
        &mut self,
        data: SimulationImage<G>,
    ) -> Result<(), &'static str> {
        self.sim.wait_for_frame();
        let &(id, Phase::Worker) = self
            .globals
            .get(&TypeId::of::<G>())
            .ok_or("missing worker global")?
        else {
            return Err("wrong global phase");
        };
        let (main, worker) = self.checkpoints;
        let (grid, shadow) = self.grid.ok_or("missing grid")?;
        if data.grid.dims() != self.main.get(grid).dims() || self.laws.len() != data.laws.len() {
            return Err("simulation schema changed");
        }
        self.pending_globals.clear();
        self.grid_synced = data.grid.revision();
        *self.main.get_mut(grid) = data.grid.clone();
        self.violations = restore_violations(data.violations, &self.main.get(main))?;
        data.main
            .write(&mut self.main, self.main_wakes, self.main_out, main)?;
        self.sim
            .with_idle_world(|res| {
                *res.get_mut(Res::<G>::from_id(id)) = data.global;
                *res.get_mut(shadow) = data.grid;
                data.worker
                    .write(res, self.worker_wakes, self.worker_out, worker)?;
                for (&(name, phase, key), saved) in self.laws.iter().zip(data.laws) {
                    if name != saved.name {
                        return Err("law schema changed");
                    }
                    let ls = match phase {
                        Phase::Main => self.main.get_mut(key),
                        Phase::Worker => res.get_mut(key),
                    };
                    ls.activity = saved.activity;
                    ls.seen = saved.seen;
                    ls.timers = saved.timers;
                    ls.stepped = saved.stepped;
                }
                Ok(())
            })
            .ok_or("worker did not settle")?
    }
}
