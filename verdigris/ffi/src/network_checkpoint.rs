//! Borrow graphs in place. Region generations, pending changes and unread
//! deliveries are part of the save boundary, including on an idle grid.
use super::WORLD;
use serde::{Serialize, Serializer};
use vg_core::network::{NetworkHost, RegionEvent, Transition};
use vg_gas::pipes::Pipes;
use vg_power::kind::Cables;

macro_rules! field_writer {
    ($writer:ident, $kind:ty) => {
        struct $writer<'a, 'b>(
            &'a std::cell::RefCell<&'b mut vg_core::sim::Sim>,
            vg_core::field::FieldKey<$kind>,
        );
        impl Serialize for $writer<'_, '_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.0.borrow_mut().serialize_field(self.1, serializer)
            }
        }
    };
}
field_writer!(SaveGas, vg_gas::cell::TurfGas);
field_writer!(SaveHeat, vg_heat::SolidHeat);

struct FieldSave;
impl Serialize for FieldSave {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        crate::section_view::refuse_write(&WORLD).with_borrow_mut(|slot| {
            let Some(w) = slot.as_mut() else {
                return serializer.serialize_none();
            };
            let gas = crate::gas::turf_key().map_err(serde::ser::Error::custom)?;
            let heat = crate::heat::field().map_err(serde::ser::Error::custom)?;
            let sim = std::cell::RefCell::new(w.sim_mut());
            serializer.serialize_some(&(SaveGas(&sim, gas), SaveHeat(&sim, heat)))
        })
    }
}

// Fail closed if a component is added without being included in the schema.
macro_rules! component_image {
    ($($name:ident: $kind:ty),+ $(,)?) => {
        #[derive(serde::Deserialize)]
        struct Components {
            $($name: Box<vg_core::world::KindImage<$kind>>,)+
            jobs: vg_gas::laws::DeviceJobs,
        }

        struct SaveKind<C>(std::marker::PhantomData<C>);
        $(impl Serialize for SaveKind<$kind> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                crate::section_view::refuse_write(&WORLD).with_borrow_mut(|slot| slot.as_mut().unwrap().serialize_kind::<$kind, S>(serializer))
            }
        })+

        struct SaveComponents;
        impl Serialize for SaveComponents {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                use serde::ser::{SerializeTuple, Error};
                let count = [$(stringify!($name)),+].len();
                let Some(actual) = WORLD.with_borrow(|slot| slot.as_ref().map(|w| w.schemas().count()))
                    else { return serializer.serialize_none() };
                if actual != count { return Err(S::Error::custom("native component list changed")); }
                struct Rows;
                impl Serialize for Rows {
                    fn serialize<A: Serializer>(&self, serializer: A) -> Result<A::Ok, A::Error> {
                        let mut out = serializer.serialize_tuple([$(stringify!($name)),+].len() + 1)?;
                        $(out.serialize_element(&SaveKind::<$kind>(std::marker::PhantomData))?;)+
                        WORLD.with_borrow(|slot| {
                            let jobs = slot.as_ref().unwrap().global::<vg_gas::laws::DeviceJobs>().map_err(A::Error::custom)?;
                            out.serialize_element(&*jobs)
                        })?;
                        out.end()
                    }
                }
                serializer.serialize_some(&Rows)
            }
        }

        impl Components {
            fn install(self) -> Result<(), String> {
                super::with_world(|w| {
                    $(w.restore_kind(*self.$name).map_err(eyre::Error::msg)?;)+
                    *w.global_mut::<vg_gas::laws::DeviceJobs>().map_err(|e| eyre::eyre!("{e}"))? = self.jobs;
                    Ok(())
                }).map_err(|e| e.to_string())
            }
        }
    };
}

component_image! {
    probe: crate::sched::Probe,
    pump: vg_gas::kind::pump::Pump,
    volume: vg_gas::kind::devices::VolumePump,
    gate: vg_gas::kind::devices::PassiveGate,
    dp: vg_gas::kind::devices::DpVentPump,
    vent: vg_gas::kind::devices::VentPump,
    scrubber: vg_gas::kind::devices::Scrubber,
    injector: vg_gas::kind::devices::OutletInjector,
    flow: vg_gas::kind::device::DeviceFlow,
    valve: vg_gas::kind::device::DeviceValve,
    body: vg_heat::HeatBody,
    solid: vg_heat::SolidCoupling,
    coupled: vg_heat::BodyCoupling,
    gas: vg_heat::GasCoupling,
    mob: vg_heat::MobHeat,
    regulator: vg_heat::Regulator,
    producer: vg_power::Producer,
    apc: vg_power::Apc,
    smes: vg_power::Smes,
    terminal: vg_power::SmesInputTerminal,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Globals {
    dims: vg_core::grid::GridDims,
    simulation: Option<vg_core::world::SimulationImage<vg_heat::laws::MixtureProbes>>,
    radiation: Option<crate::propagate::RadiationLayer>,
    unsettled: Vec<(u32, String, u32)>,
    jobs: vg_core::jobs::JobImage,
    catalog: vg_gas::gate::CatalogImage,
    roots: crate::gas::Roots,
}

struct GlobalsSave;
impl Serialize for GlobalsSave {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error;
        let simulation = WORLD
            .with_borrow_mut(|slot| {
                slot.as_mut()
                    .map(|w| w.save_simulation::<vg_heat::laws::MixtureProbes>())
                    .transpose()
            })
            .map_err(S::Error::custom)?;
        let radiation = WORLD
            .with_borrow(|slot| {
                slot.as_ref()
                    .map(|w| {
                        w.global::<crate::propagate::RadiationLayer>()
                            .map(|v| crate::propagate::RadiationLayer(v.0.clone()))
                    })
                    .transpose()
            })
            .map_err(S::Error::custom)?;
        Globals {
            dims: super::pending_dims(),
            simulation,
            radiation,
            unsettled: super::UNSETTLED.with_borrow(|u| {
                u.iter()
                    .map(|(&id, &(why, n))| (id, why.to_owned(), n))
                    .collect()
            }),
            jobs: crate::jobs::registry()
                .checkpoint_queue(|plan: &serde_json::Value| {
                    serde_json::to_vec(plan).map_err(|e| e.to_string())
                })
                .map_err(S::Error::custom)?,
            catalog: vg_gas::gate::save_catalog(),
            roots: crate::gas::Roots::save(),
        }
        .serialize(serializer)
    }
}

impl Globals {
    fn install(self) -> Result<(), String> {
        vg_core::panic_site::install();
        super::PENDING_DIMS.set(self.dims);
        vg_gas::gate::restore_catalog(self.catalog);
        if let Some(simulation) = self.simulation {
            super::reset().map_err(|e| e.to_string())?;
            super::with_world(|w| {
                w.restore_simulation(simulation).map_err(eyre::Error::msg)?;
                *w.global_mut::<crate::propagate::RadiationLayer>()
                    .map_err(|e| eyre::eyre!("{e}"))? = self
                    .radiation
                    .ok_or_else(|| eyre::eyre!("missing radiation grid"))?;
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        } else {
            crate::section_view::refuse_write(&WORLD).set(None);
        }
        self.roots.install();
        crate::jobs::registry().restore_queue(self.jobs, |bytes| {
            serde_json::from_slice::<serde_json::Value>(bytes).map_err(|e| e.to_string())
        })?;
        super::UNSETTLED.set(
            self.unsettled
                .into_iter()
                .map(|(id, why, attempts)| {
                    let step = match why.as_str() {
                        "rollback" => "rollback",
                        "clear" => "clear",
                        "pipe re-evaluation" => "pipe re-evaluation",
                        "power re-evaluation" => "power re-evaluation",
                        _ => "restored connection",
                    };
                    (id, (step, attempts))
                })
                .collect(),
        );
        Ok(())
    }
}

struct ScheduleSave;
impl Serialize for ScheduleSave {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        crate::section_view::refuse_write(&WORLD).with_borrow_mut(|slot| {
            let Some(w) = slot.as_mut() else {
                return serializer.serialize_none();
            };
            w.checkpoint_barrier();
            serializer.serialize_some(&w.save_schedule())
        })
    }
}

pub fn save_bridges() -> impl Serialize {
    (
        ScheduleSave,
        crate::frame::SaveLocals,
        crate::gas::SaveLocals,
        crate::gas::SaveWatches,
        crate::gas::mix::SaveLocals,
        crate::heat::SaveLocals,
        crate::pipes::SaveLocals,
        crate::sense::SaveLocals,
        crate::gas::mix::MirrorSave,
        FieldSave,
        SaveComponents,
        GlobalsSave,
    )
}

#[derive(serde::Deserialize)]
pub struct Bridges {
    schedule: Option<vg_core::world::WorldSchedule>,
    frame: crate::frame::SavedLocals,
    regions: crate::gas::SavedLocals,
    air: crate::gas::SavedWatches,
    mix: crate::gas::mix::SavedLocals,
    heat: crate::heat::SavedLocals,
    pipes: crate::pipes::SavedLocals,
    sense: crate::sense::SavedLocals,
    mirror: crate::gas::mix::MirrorState,
    fields: Option<(
        vg_core::sim::FieldImage<vg_gas::cell::TurfGas>,
        vg_core::sim::FieldImage<vg_heat::SolidHeat>,
    )>,
    components: Option<Components>,
    globals: Globals,
}

impl Bridges {
    pub fn install(self) -> Result<(), String> {
        self.globals.install()?;
        if let Some(schedule) = self.schedule {
            super::with_world(|w| w.restore_schedule(schedule).map_err(eyre::Error::msg))
                .map_err(|e| e.to_string())?;
        }
        if let Some(components) = self.components {
            components.install()?;
        }
        self.frame.install();
        self.regions.install();
        self.air.install();
        self.mix.install();
        self.heat.install();
        self.pipes.install();
        self.sense.install();
        self.mirror.install();
        if let Some((gas, heat)) = self.fields {
            super::with_world(|w| {
                w.sim_mut()
                    .restore_field(crate::gas::turf_key()?, gas)
                    .map_err(eyre::Error::msg)?;
                w.sim_mut()
                    .restore_field(crate::heat::field()?, heat)
                    .map_err(eyre::Error::msg)?;
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[test]
fn bridge_checkpoint_roundtrip() {
    super::reset().unwrap();
    let snapshot = bincode::serialize(&save_bridges()).unwrap();
    bincode::deserialize::<Bridges>(&snapshot)
        .unwrap()
        .install()
        .unwrap();
    assert_eq!(snapshot, bincode::serialize(&save_bridges()).unwrap());
}

#[test]
fn checkpoint_restores_live_worker_rows_and_queued_commands() {
    use vg_gas::cell::{GasCell, N};
    super::configure_for_test(4, 3, 1).unwrap();
    let entity = super::with_world(|w| {
        let entity = w.spawn().unwrap();
        w.bind_value(
            Some(entity),
            vg_heat::HeatBody {
                capacity: 10.,
                energy: 230.,
                ..Default::default()
            },
        )
        .unwrap();
        w.bind_value(
            Some(entity),
            vg_power::Producer {
                supply: 77.,
                pulse: 0.,
            },
        )
        .unwrap();
        w.step_blocking();
        let mut mix = [0.; N];
        mix[0] = 90.;
        crate::gas::register_cell(
            w,
            crate::gas::turf_key()?,
            1,
            GasCell::new(mix, 290.),
            2500.,
            false,
            Some(255),
        );
        w.put(
            entity,
            vg_heat::HeatBody {
                capacity: 7.,
                energy: 560.,
                ..Default::default()
            },
        )
        .unwrap();
        Ok(entity)
    })
    .unwrap();
    let bytes = bincode::serialize(&save_bridges()).unwrap();
    let advance = || {
        super::with_world(|w| {
            assert_eq!(w.read::<vg_power::Producer>(entity).unwrap().supply, 77.);
            assert_eq!(w.read::<vg_heat::HeatBody>(entity).unwrap().energy, 560.);
            let cells = crate::gas::turf_key()?.cells;
            assert_eq!(w.sim_mut().port(cells).read(1).unwrap().total, 90.);
            w.step_blocking();
            Ok((
                w.read::<vg_heat::HeatBody>(entity),
                w.sim_mut().port(cells).read(1),
                w.spawn().unwrap(),
            ))
        })
        .unwrap()
    };
    let expected = advance();
    super::configure_for_test(2, 2, 1).unwrap();
    bincode::deserialize::<Bridges>(&bytes)
        .unwrap()
        .install()
        .unwrap();
    assert_eq!(advance(), expected);
}

type Graph<K> = (NetworkHost<K>, Vec<Transition>, Vec<RegionEvent<K>>);
pub type Networks = (Option<Graph<Cables>>, Option<Graph<Pipes>>);

macro_rules! save_graph {
    ($name:ident, $kind:ty) => {
        pub struct $name;

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                crate::section_view::refuse_write(&WORLD).with_borrow_mut(|slot| {
                    let Some(w) = slot.as_mut() else {
                        return serializer.serialize_none();
                    };
                    w.checkpoint_network::<$kind, _>(|h, t, e| {
                        serializer.serialize_some(&(h, t, e))
                    })
                    .map_err(serde::ser::Error::custom)?
                })
            }
        }
    };
}

save_graph!(CableSave, Cables);
save_graph!(PipeSave, Pipes);

pub fn restore_networks(networks: Networks) -> Result<(), String> {
    let ((c, ct, ce), (p, pt, pe)) = match networks {
        (None, None) => return Ok(()),
        (Some(c), Some(p)) => (c, p),
        _ => return Err("incomplete native network pair".into()),
    };
    super::with_world(|w| {
        w.restore_network::<Cables>(c, ct, ce)
            .map_err(|e| eyre::eyre!("{e}"))?;
        w.restore_network::<Pipes>(p, pt, pe)
            .map_err(|e| eyre::eyre!("{e}"))?;
        crate::power::reset_delivery();
        Ok(())
    })
    .map_err(|e| e.to_string())
}

#[test]
fn network_checkpoint_preserves_commit_boundary() {
    use vg_power::kind::PowerNode;
    super::reset().unwrap();
    let save = || bincode::serialize(&(CableSave, PipeSave)).unwrap();
    super::with_world(|w| {
        let a = w.spawn().unwrap();
        let b = w.spawn().unwrap();
        w.edit_network::<Cables>(move |h| {
            h.bind_node(a, 1, 1, PowerNode::Machine).unwrap();
        })
        .unwrap();
        w.commit_network::<Cables>();
        w.edit_network::<Pipes>(move |h| {
            h.bind_node(b, 2, 0, 70.0).unwrap();
        })
        .unwrap();
        Ok(())
    })
    .unwrap();
    let snapshot = save();
    let advance = || {
        super::with_world(|w| {
            let pending = w.drain_transitions::<Cables>();
            assert!(!pending.is_empty());
            assert!(w.drain_transitions::<Cables>().is_empty());
            w.commit_network::<Pipes>();
            assert_eq!(w.network::<Pipes>().unwrap().regions().count(), 1);
            Ok(())
        })
        .unwrap()
    };
    advance();
    let after = save();
    assert_ne!(snapshot, after);
    restore_networks(bincode::deserialize(&snapshot).unwrap()).unwrap();
    assert_eq!(save(), snapshot);
    advance();
    assert_eq!(save(), after);
}
