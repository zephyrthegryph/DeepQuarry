//! The real verdigris binds through the runtime's native registration, on x86_64 with no BYOND present.

use std::collections::HashMap;
use std::sync::Mutex;

use bevy_ecs::prelude::{Entity, World};
use rustydream_ecs::{DmValue, EcsVmError, GeneratedRuntime};
use rustydream_natives_verdigris::{self as natives, EcsWorldAccess};

/// A runtime whose entities are bags of named fields: enough for binds that read and write datum vars.
#[derive(Default)]
struct FieldRuntime {
    fields: Mutex<HashMap<(Entity, String), DmValue>>,
}

impl GeneratedRuntime for FieldRuntime {
    fn initialize_entity(&self, _: &mut World, _: Entity, _: u32) -> Result<(), EcsVmError> {
        Ok(())
    }
    fn load_field(&self, _: &World, entity: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        Ok(self
            .fields
            .lock()
            .unwrap()
            .get(&(entity, name.to_owned()))
            .cloned()
            .unwrap_or(DmValue::Null))
    }
    fn store_field(&self, _: &mut World, entity: Entity, name: &str, value: DmValue) -> Result<(), EcsVmError> {
        self.fields.lock().unwrap().insert((entity, name.to_owned()), value);
        Ok(())
    }
    fn transition_entity(&self, _: &mut World, _: Entity, _: u32, _: u32) -> Result<(), EcsVmError> {
        Ok(())
    }
    fn is_subtype(&self, type_id: u32, expected: u32) -> bool {
        type_id == expected
    }
}

fn num(v: f64) -> DmValue {
    DmValue::Number(v)
}

#[test]
fn every_bind_is_in_the_table() {
    let rows = natives::registered_binds();
    // One row per generated `/proc/vg_*` in code/__defines/verdigris/_bindings.dm (255 in vg-ffi plus the 4 material_power binds).
    assert_eq!(rows.len(), 259, "the linker dropped binds or the table is stale");
    assert!(rows.iter().any(|r| r.0 == "byond:total_moles_hook_ffi" && r.2 == 1 && r.3 == 1));
    assert!(rows.iter().any(|r| r.0 == "byond:solve_material_power_graph_ffi"));
    let mut names: Vec<_> = rows.iter().map(|r| r.0.clone()).collect();
    names.dedup();
    assert_eq!(names.len(), rows.len(), "two binds share a symbol");
}

#[test]
fn install_registers_every_bind_as_an_external_native() {
    use rustydream_ecs::MetadataRuntime;
    let runtime = MetadataRuntime::from_program(&Default::default()).unwrap();
    natives::install(runtime).expect("every bind registers once");
}

#[test]
fn version_and_abi_binds_answer_without_a_world() {
    let runtime = FieldRuntime::default();
    let mut world = World::new();
    let abi = natives::call(&runtime, &EcsWorldAccess::default(), &mut world, "byond:verdigris_abi_ffi", &[]).unwrap();
    let DmValue::String(abi) = abi else { panic!("abi is text") };
    assert_eq!(abi.len(), 16);
}

#[test]
fn cave_generation_returns_one_cell_per_tile() {
    let runtime = FieldRuntime::default();
    let mut world = World::new();
    let out = natives::call(&runtime, &EcsWorldAccess::default(), &mut world,
        "byond:generate_automata_ffi",
        &[num(20.0), num(10.0), num(3.0), num(45.0)],
    )
    .unwrap();
    let DmValue::List(list) = out else { panic!("generate_automata returns a list") };
    assert_eq!(list.len(), 200);
    assert!(list.values().iter().all(|v| matches!(v, DmValue::Number(n) if *n == 0.0 || *n == 1.0)));
}

#[test]
fn gas_mixture_round_trips_through_an_arena_slot_and_datum_vars() {
    let runtime = FieldRuntime::default();
    let mut world = World::new();
    let datum = world.spawn_empty().id();
    runtime.store_field(&mut world, datum, "initial_volume", num(2500.0)).unwrap();

    natives::call(&runtime, &EcsWorldAccess::default(), &mut world, "byond:register_gasmixture_hook_ffi", &[DmValue::Entity(datum)])
        .unwrap();
    // The bind wrote its arena handle and generation into the datum's vars, the way it does under BYOND.
    let handle = runtime.load_field(&world, datum, "_extools_pointer_gasmixture").unwrap();
    assert!(matches!(handle, DmValue::Number(n) if n >= 0.0), "{handle:?}");

    let volume = natives::call(&runtime, &EcsWorldAccess::default(), &mut world, "byond:return_volume_hook_ffi", &[DmValue::Entity(datum)]).unwrap();
    assert_eq!(volume, num(2500.0));

    natives::call(&runtime, &EcsWorldAccess::default(), &mut world, "byond:set_temperature_hook_ffi", &[DmValue::Entity(datum), num(300.0)])
        .unwrap();
    let t = natives::call(&runtime, &EcsWorldAccess::default(), &mut world, "byond:return_temperature_hook_ffi", &[DmValue::Entity(datum)])
        .unwrap();
    assert_eq!(t, num(300.0));

    natives::call(&runtime, &EcsWorldAccess::default(), &mut world, "byond:unregister_gasmixture_hook_ffi", &[DmValue::Entity(datum)]).unwrap();
}

#[test]
fn a_bind_that_needs_a_dm_proc_fails_by_name() {
    let runtime = FieldRuntime::default();
    let mut world = World::new();
    let datum = world.spawn_empty().id();
    // `register_gasmixture_hook` needs `initial_volume`; a plain datum without it is a bind error, not a panic.
    let err = natives::call(&runtime, &EcsWorldAccess::default(), &mut world, "byond:register_gasmixture_hook_ffi", &[DmValue::Entity(datum)])
        .unwrap_err();
    assert!(format!("{err}").contains("register_gasmixture_hook"), "{err}");
}
