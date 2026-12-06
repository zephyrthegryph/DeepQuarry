//! Turf references, DM proc calls and global variables through a world's `WorldAccess`, with a small in-memory world.

use std::collections::HashMap;
use std::sync::Mutex;

use bevy_ecs::prelude::{Entity, World};
use rustydream_ecs::{DmValue, EcsVmError, GeneratedRuntime};
use rustydream_natives_verdigris::{self as natives, EcsWorldAccess, WorldAccess};

#[derive(Default)]
struct FieldRuntime {
    fields: Mutex<HashMap<(Entity, String), DmValue>>,
}

impl GeneratedRuntime for FieldRuntime {
    fn initialize_entity(&self, _: &mut World, _: Entity, _: u32) -> Result<(), EcsVmError> {
        Ok(())
    }
    fn load_field(&self, _: &World, entity: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        Ok(self.fields.lock().unwrap().get(&(entity, name.to_owned())).cloned().unwrap_or(DmValue::Null))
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

/// A `width` x `height` single-level grid of turf entities and a table of DM procs, all in memory.
struct SmallWorld {
    width: u32,
    height: u32,
    turfs: Vec<Entity>,
    positions: HashMap<Entity, (u32, u32, u32)>,
    calls: Mutex<Vec<(String, Vec<DmValue>)>>,
}

impl SmallWorld {
    fn new(world: &mut World, width: u32, height: u32) -> Self {
        let mut turfs = Vec::new();
        let mut positions = HashMap::new();
        for y in 1..=height {
            for x in 1..=width {
                let e = world.spawn_empty().id();
                turfs.push(e);
                positions.insert(e, (x, y, 1));
            }
        }
        Self { width, height, turfs, positions, calls: Mutex::default() }
    }
    fn turf(&self, x: u32, y: u32) -> Entity {
        self.turfs[((y - 1) * self.width + (x - 1)) as usize]
    }
}

impl WorldAccess for SmallWorld {
    fn grid(&self, _: &World) -> Option<[u32; 3]> {
        Some([self.width, self.height, 1])
    }
    fn turf_entity(&self, _: &World, x: u32, y: u32, z: u32) -> Option<Entity> {
        (z == 1 && (1..=self.width).contains(&x) && (1..=self.height).contains(&y)).then(|| self.turf(x, y))
    }
    fn turf_position(&self, _: &World, entity: Entity) -> Option<(u32, u32, u32)> {
        self.positions.get(&entity).copied()
    }
    fn call_proc(
        &self,
        _: &mut World,
        receiver: Option<DmValue>,
        name: &str,
        args: &[DmValue],
    ) -> Option<Result<DmValue, String>> {
        self.calls.lock().unwrap().push((name.to_owned(), args.to_vec()));
        Some(match (name, receiver) {
            ("handle_owner_label", Some(DmValue::Entity(_))) => Ok(DmValue::String("the test datum".into())),
            _ => Err(format!("no proc `{name}` in the test world")),
        })
    }
}

fn configure(runtime: &FieldRuntime, access: &dyn WorldAccess, world: &mut World, w: u32, h: u32) {
    natives::call(runtime, access, world, "byond:configure_world_ffi", &[num(f64::from(w)), num(f64::from(h)), num(1.0)])
        .expect("configure_world");
}

#[test]
fn turf_references_round_trip_between_entities_and_grid_cells() {
    let runtime = FieldRuntime::default();
    let mut world = World::new();
    let small = SmallWorld::new(&mut world, 5, 5);
    configure(&runtime, &small, &mut world, 5, 5);

    // The turf at (3, 3): a bind takes it as a reference (entity -> cell) and answers with the turfs it sees
    // (cell -> entity); every one is a turf of this world, the centre comes first, and its neighbours are among them.
    let centre = small.turf(3, 3);
    let seen = natives::call(&runtime, &small, &mut world, "byond:sight_view_ffi", &[DmValue::Entity(centre), num(1.0)])
        .expect("sight_view");
    let DmValue::List(seen) = seen else { panic!("sight_view returns a list, got {seen:?}") };
    let seen: Vec<Entity> = seen
        .values()
        .into_iter()
        .map(|v| match v {
            DmValue::Entity(e) => e,
            other => panic!("a turf came back as {other:?}"),
        })
        .collect();
    assert_eq!(seen[0], centre, "the centre is first");
    for (x, y) in [(2, 3), (4, 3), (3, 2), (3, 4)] {
        assert!(seen.contains(&small.turf(x, y)), "({x},{y}) is within range 1");
    }
    assert!(seen.iter().all(|e| small.positions.contains_key(e)), "only turfs of the world come back");
    assert!(!seen.contains(&small.turf(1, 1)), "(1,1) is out of range");
}

/// Registers a mixture on `datum`, takes its handle vars, frees it, registers another and writes the old handle vars
/// back: the next read of `datum` is a stale-handle error whose text asks DM for the owner's label.
fn stale_mixture_error(access: &dyn WorldAccess) -> String {
    let runtime = FieldRuntime::default();
    let mut world = World::new();
    let datum = world.spawn_empty().id();
    let other = world.spawn_empty().id();
    for e in [datum, other] {
        runtime.store_field(&mut world, e, "initial_volume", num(2500.0)).unwrap();
    }
    natives::call(&runtime, access, &mut world, "byond:register_gasmixture_hook_ffi", &[DmValue::Entity(datum)]).unwrap();
    let handle_vars: Vec<(String, DmValue)> = runtime
        .fields
        .lock()
        .unwrap()
        .iter()
        .filter(|((e, name), _)| *e == datum && name.starts_with("_extools"))
        .map(|((_, name), v)| (name.clone(), v.clone()))
        .collect();
    assert!(!handle_vars.is_empty(), "register_gasmixture wrote its handle vars");
    natives::call(&runtime, access, &mut world, "byond:unregister_gasmixture_hook_ffi", &[DmValue::Entity(datum)]).unwrap();
    natives::call(&runtime, access, &mut world, "byond:register_gasmixture_hook_ffi", &[DmValue::Entity(other)]).unwrap();
    for (name, value) in handle_vars {
        runtime.store_field(&mut world, datum, &name, value).unwrap();
    }
    let err = natives::call(&runtime, access, &mut world, "byond:return_volume_hook_ffi", &[DmValue::Entity(datum)])
        .expect_err("a stale handle is refused");
    format!("{err}")
}

#[test]
fn a_bind_runs_a_dm_proc_through_the_world() {
    let mut world = World::new();
    let small = SmallWorld::new(&mut world, 2, 2);
    let message = stale_mixture_error(&small);
    assert!(message.contains("stale gas mixture handle"), "{message}");
    assert!(message.contains("the test datum"), "the label came from the DM proc `handle_owner_label`: {message}");
    let calls = small.calls.lock().unwrap();
    assert!(calls.iter().any(|(name, _)| name == "handle_owner_label"), "{calls:?}");
}

#[test]
fn a_world_that_cannot_run_procs_leaves_the_bind_to_its_own_fallback() {
    // The ecs world cannot be re-entered from a native: the proc call fails by name inside the bind, which falls back
    // to "unknown owner" for the label. The stale-handle error itself still comes out whole.
    let message = stale_mixture_error(&EcsWorldAccess::default());
    assert!(message.contains("stale gas mixture handle"), "{message}");
    assert!(message.contains("unknown owner"), "{message}");
}
