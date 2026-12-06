//! `vg_host::Host` over the runtime's values.

use std::cell::RefCell;
use std::collections::HashMap;

use bevy_ecs::prelude::{Entity, Resource, World};
use rustydream_ecs::{DmList, DmValue, EcsVmError, GeneratedRuntime};
use vg_host::{Host, HostError, HostType, HostValue};

use crate::world::{PendingProcCall, PendingProcCalls, WorldAccess};

type Res<T> = Result<T, HostError>;

/// What survives from one native call to the next: string ids and entity ids, so a handle a bind stored (a turf
/// reference, a datum, a string key) means the same thing in the next call. Lists live for one call only.
#[derive(Resource, Default)]
pub struct HostTables {
    strings: Vec<String>,
    string_ids: HashMap<String, u32>,
    entities: Vec<Entity>,
    entity_ids: HashMap<Entity, u32>,
}

/// Messages binds raised through `runtime_error` (BYOND raises them as DM runtimes and keeps going). Drain it to
/// observe them.
#[derive(Resource, Default, Debug)]
pub struct HostRuntimeErrors(pub Vec<String>);

pub(crate) struct RuntimeHost<'a> {
    runtime: &'a dyn GeneratedRuntime,
    access: &'a dyn WorldAccess,
    world: RefCell<&'a mut World>,
    tables: RefCell<HostTables>,
    lists: RefCell<Vec<DmList>>,
    errors: RefCell<Vec<String>>,
}

fn host_err(message: impl Into<String>) -> HostError {
    HostError::Host(message.into())
}

fn vm_err(error: EcsVmError) -> HostError {
    HostError::Host(format!("runtime: {error}"))
}

fn kind_name(value: &DmValue) -> &'static str {
    match value {
        DmValue::Null => "null",
        DmValue::Number(_) => "number",
        DmValue::String(_) => "string",
        DmValue::Entity(_) => "entity",
        DmValue::Type(_) => "type",
        DmValue::Procedure(_) => "procedure",
        DmValue::Resource(_) => "resource",
        DmValue::Tuple(_) => "tuple",
        DmValue::List(_) => "list",
        DmValue::AssociativeList(_) => "associative list",
        DmValue::TypePath(_) => "type path",
        DmValue::ResourcePath(_) => "resource path",
        DmValue::OutputTarget(_) => "output target",
        DmValue::Raw(_) => "raw constant",
    }
}

impl<'a> RuntimeHost<'a> {
    fn string_id(&self, text: &str) -> u32 {
        let mut t = self.tables.borrow_mut();
        if let Some(id) = t.string_ids.get(text) {
            return *id;
        }
        let id = t.strings.len() as u32;
        t.strings.push(text.to_owned());
        t.string_ids.insert(text.to_owned(), id);
        id
    }

    fn entity_id(&self, entity: Entity) -> u32 {
        let mut t = self.tables.borrow_mut();
        if let Some(id) = t.entity_ids.get(&entity) {
            return *id;
        }
        t.entities.push(entity);
        let id = t.entities.len() as u32; // 1-based: 0 is never a live reference
        t.entity_ids.insert(entity, id);
        id
    }

    /// The grid a turf reference is relative to.
    fn grid(&self) -> Res<[u32; 3]> {
        self.access
            .grid(&self.world.borrow())
            .ok_or_else(|| host_err("the world has no turf grid yet (no map is loaded)"))
    }

    /// The reference id of a turf: its cell in the grid (`x-1 + (y-1)*maxx + (z-1)*maxx*maxy`), the same number
    /// verdigris' own cell tables use.
    fn turf_cell(&self, position: (u32, u32, u32)) -> Res<u32> {
        let [max_x, max_y, max_z] = self.grid()?;
        let (x, y, z) = position;
        if x == 0 || y == 0 || z == 0 || x > max_x || y > max_y || z > max_z {
            return Err(host_err(format!("turf ({x},{y},{z}) lies outside the {max_x}x{max_y}x{max_z} grid")));
        }
        Ok((x - 1) + (y - 1) * max_x + (z - 1) * max_x * max_y)
    }

    fn turf_of_cell(&self, cell: u32) -> Res<Entity> {
        let [max_x, max_y, max_z] = self.grid()?;
        let layer = max_x * max_y;
        let z = cell / layer;
        if z >= max_z {
            return Err(host_err(format!("turf cell {cell} lies outside the {max_x}x{max_y}x{max_z} grid")));
        }
        let (x, y) = ((cell % layer) % max_x + 1, (cell % layer) / max_x + 1);
        self.access
            .turf_entity(&self.world.borrow(), x, y, z + 1)
            .ok_or_else(|| host_err(format!("no turf at ({x},{y},{}) for cell {cell}", z + 1)))
    }

    fn entity_of(&self, value: HostValue) -> Res<Entity> {
        if value.get_type() == HostType::Turf as u8 {
            return self.turf_of_cell(value.get_ref()?);
        }
        let id = value.get_ref()?;
        self.tables
            .borrow()
            .entities
            .get((id as usize).wrapping_sub(1))
            .copied()
            .ok_or_else(|| host_err(format!("unknown reference {id}")))
    }

    fn list_handle(&self, list: DmList) -> HostValue {
        let mut lists = self.lists.borrow_mut();
        lists.push(list);
        HostValue::from_raw(HostType::List as u8, (lists.len() - 1) as u32)
    }

    fn list_of(&self, value: HostValue) -> Res<DmList> {
        if !value.is_list() {
            return Err(HostError::NotAList(value));
        }
        self.lists
            .borrow()
            .get(value.raw_bits() as usize)
            .cloned()
            .ok_or_else(|| host_err("stale list handle (lists live for one native call)"))
    }

    /// A DM value as a host handle.
    pub(crate) fn to_host(&self, value: &DmValue) -> Res<HostValue> {
        Ok(match value {
            DmValue::Null => HostValue::null(),
            DmValue::Number(n) => HostValue::new_num(*n as f32),
            DmValue::String(s) | DmValue::TypePath(s) => {
                HostValue::from_raw(HostType::String as u8, self.string_id(s))
            }
            DmValue::Entity(e) => {
                let position = self.access.turf_position(&self.world.borrow(), *e);
                match position {
                    Some(position) => HostValue::new_ref(HostType::Turf, self.turf_cell(position)?),
                    None => HostValue::new_ref(HostType::Obj, self.entity_id(*e)),
                }
            }
            DmValue::List(l) | DmValue::AssociativeList(l) => self.list_handle(l.clone()),
            other => return Err(host_err(format!("a {} cannot be passed to a verdigris bind", kind_name(other)))),
        })
    }

    /// A host handle as a DM value.
    pub(crate) fn to_dm(&self, value: HostValue) -> Res<DmValue> {
        let kind = value.get_type();
        Ok(if value.is_null() {
            DmValue::Null
        } else if value.is_num() {
            DmValue::Number(f64::from(value.get_number()?))
        } else if value.is_str() {
            DmValue::String(self.str_get(value.get_strid()?)?)
        } else if value.is_list() {
            DmValue::List(self.list_of(value)?)
        } else if kind == HostType::World as u8 {
            return Err(host_err("a bind returned the global object, which has no DM value here"));
        } else {
            DmValue::Entity(self.entity_of(value)?)
        })
    }
}

impl RuntimeHost<'_> {
    /// Runs a DM proc through the world, `None` when the world cannot. While it runs the nested code may call natives
    /// again, so the id tables go back into the world for the duration and come back after.
    fn run_proc(&self, receiver: Option<DmValue>, name: &str, args: &[HostValue]) -> Res<Option<HostValue>> {
        let args = args.iter().map(|a| self.to_dm(*a)).collect::<Res<Vec<_>>>()?;
        let mut world = self.world.borrow_mut();
        let tables = self.tables.replace(HostTables::default());
        world.insert_resource(tables);
        let outcome = self.access.call_proc(&mut world, receiver, name, &args);
        let tables = world.remove_resource::<HostTables>().unwrap_or_default();
        drop(world);
        self.tables.replace(tables);
        match outcome {
            None => Ok(None),
            Some(Ok(value)) => self.to_host(&value).map(Some),
            Some(Err(message)) => Err(host_err(format!("DM proc `{name}`: {message}"))),
        }
    }
}

impl Host for RuntimeHost<'_> {
    fn str_new(&self, text: &[u8]) -> Res<u32> {
        Ok(self.string_id(&String::from_utf8_lossy(text)))
    }
    fn str_get(&self, id: u32) -> Res<String> {
        self.tables
            .borrow()
            .strings
            .get(id as usize)
            .cloned()
            .ok_or_else(|| host_err(format!("unknown string id {id}")))
    }
    fn list_new(&self) -> Res<HostValue> {
        Ok(self.list_handle(DmList::new(Vec::new())))
    }
    fn list_len(&self, list: HostValue) -> Res<usize> {
        Ok(self.list_of(list)?.len())
    }
    fn list_read(&self, list: HostValue, key: HostValue) -> Res<HostValue> {
        let value = self.list_of(list)?.get(&self.to_dm(key)?);
        self.to_host(&value)
    }
    fn list_write(&self, list: HostValue, key: HostValue, value: HostValue) -> Res<()> {
        self.list_of(list)?
            .set(self.to_dm(key)?, self.to_dm(value)?)
            .map_err(vm_err)
    }
    fn list_set(&self, list: HostValue, values: &[HostValue]) -> Res<()> {
        let list = self.list_of(list)?;
        let converted: Vec<DmValue> = values.iter().map(|v| self.to_dm(*v)).collect::<Res<_>>()?;
        list.set_len(0);
        for value in converted {
            list.push(value).map_err(vm_err)?;
        }
        Ok(())
    }
    fn list_values(&self, list: HostValue) -> Res<Vec<HostValue>> {
        self.list_of(list)?.values().iter().map(|v| self.to_host(v)).collect()
    }
    fn var_read(&self, obj: HostValue, name: &str) -> Res<HostValue> {
        if obj.get_type() == HostType::World as u8 {
            let value = self.access.global_var(&self.world.borrow(), name).map_err(host_err)?;
            return self.to_host(&value);
        }
        let entity = self.entity_of(obj)?;
        let value = self
            .runtime
            .load_field(&self.world.borrow(), entity, name)
            .map_err(vm_err)?;
        self.to_host(&value)
    }
    fn var_write(&self, obj: HostValue, name: &str, value: HostValue) -> Res<()> {
        if obj.get_type() == HostType::World as u8 {
            let value = self.to_dm(value)?;
            return self
                .access
                .set_global_var(&mut self.world.borrow_mut(), name, value)
                .map_err(host_err);
        }
        let entity = self.entity_of(obj)?;
        let value = self.to_dm(value)?;
        self.runtime
            .store_field(&mut self.world.borrow_mut(), entity, name, value)
            .map_err(vm_err)
    }
    fn call(&self, obj: HostValue, name: &str, args: &[HostValue]) -> Res<HostValue> {
        let receiver = self.to_dm(obj)?;
        match self.run_proc(Some(receiver), name, args)? {
            Some(value) => Ok(value),
            None => Err(host_err(format!(
                "the DM proc `{name}` needs its result now, and this world cannot run DM code from inside a native call \
                 (its `WorldAccess::call_proc` is None)"
            ))),
        }
    }
    fn call_global(&self, name: &str, args: &[HostValue]) -> Res<HostValue> {
        if let Some(value) = self.run_proc(None, name, args)? {
            return Ok(value);
        }
        // No way to run it now: it goes to the scheduler's queue and the caller gets null. The one global call a bind makes
        // is the error report (`byondapi_stack_trace`), whose reply is dropped.
        let args = args.iter().map(|a| self.to_dm(*a)).collect::<Res<Vec<_>>>()?;
        self.world
            .borrow_mut()
            .get_resource_or_insert_with(PendingProcCalls::default)
            .0
            .push(PendingProcCall { receiver: None, name: name.to_owned(), args });
        Ok(HostValue::null())
    }
    fn release(&self, _value: HostValue) {}
    fn runtime_error(&self, message: &str) {
        self.errors.borrow_mut().push(message.to_owned());
    }
}

/// One native call: arguments in, the bind under the host, result out. The tables are taken out of the world for the
/// call (the host owns the world borrow) and put back on every path.
pub(crate) fn invoke(
    runtime: &dyn GeneratedRuntime,
    access: &dyn WorldAccess,
    world: &mut World,
    symbol: &str,
    call: fn(&mut [HostValue]) -> eyre::Result<HostValue>,
    args: &[DmValue],
) -> Result<DmValue, EcsVmError> {
    let tables = world.remove_resource::<HostTables>().unwrap_or_default();
    let host = RuntimeHost {
        runtime,
        access,
        world: RefCell::new(world),
        tables: RefCell::new(tables),
        lists: RefCell::new(Vec::new()),
        errors: RefCell::new(Vec::new()),
    };
    let outcome = (|| -> Result<DmValue, String> {
        let mut values: Vec<HostValue> = args
            .iter()
            .map(|a| host.to_host(a))
            .collect::<Res<_>>()
            .map_err(|e| format!("verdigris {symbol}: {e}"))?;
        let result = vg_host::with_host(&host, || call(&mut values)).map_err(|e| format!("{e:?}"))?;
        host.to_dm(result).map_err(|e| format!("verdigris {symbol}: result: {e}"))
    })();
    let RuntimeHost { world, tables, errors, .. } = host;
    let world = world.into_inner();
    world.insert_resource(tables.into_inner());
    let errors = errors.into_inner();
    if !errors.is_empty() {
        world.get_resource_or_insert_with(HostRuntimeErrors::default).0.extend(errors);
    }
    outcome.map_err(EcsVmError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::EcsWorldAccess;

    struct NoFields;
    impl GeneratedRuntime for NoFields {
        fn initialize_entity(&self, _: &mut World, _: Entity, _: u32) -> Result<(), EcsVmError> {
            Ok(())
        }
        fn load_field(&self, _: &World, _: Entity, _: &str) -> Result<DmValue, EcsVmError> {
            Ok(DmValue::Null)
        }
        fn store_field(&self, _: &mut World, _: Entity, _: &str, _: DmValue) -> Result<(), EcsVmError> {
            Ok(())
        }
        fn transition_entity(&self, _: &mut World, _: Entity, _: u32, _: u32) -> Result<(), EcsVmError> {
            Ok(())
        }
        fn is_subtype(&self, a: u32, b: u32) -> bool {
            a == b
        }
    }

    /// Globals in a map, procs refused.
    struct Globals(std::sync::Mutex<HashMap<String, DmValue>>);
    impl WorldAccess for Globals {
        fn grid(&self, _: &World) -> Option<[u32; 3]> {
            None
        }
        fn turf_entity(&self, _: &World, _: u32, _: u32, _: u32) -> Option<Entity> {
            None
        }
        fn turf_position(&self, _: &World, _: Entity) -> Option<(u32, u32, u32)> {
            None
        }
        fn global_var(&self, _: &World, name: &str) -> Result<DmValue, String> {
            self.0.lock().unwrap().get(name).cloned().ok_or_else(|| format!("no global `{name}`"))
        }
        fn set_global_var(&self, _: &mut World, name: &str, value: DmValue) -> Result<(), String> {
            self.0.lock().unwrap().insert(name.to_owned(), value);
            Ok(())
        }
    }

    fn host<'a>(access: &'a dyn WorldAccess, world: &'a mut World) -> RuntimeHost<'a> {
        RuntimeHost {
            runtime: &NoFields,
            access,
            world: RefCell::new(world),
            tables: RefCell::new(HostTables::default()),
            lists: RefCell::new(Vec::new()),
            errors: RefCell::new(Vec::new()),
        }
    }

    #[test]
    fn global_calls_without_a_runner_are_queued_for_the_scheduler_in_order() {
        let mut world = World::new();
        let access = EcsWorldAccess::default();
        let h = host(&access, &mut world);
        let text = HostValue::from_raw(HostType::String as u8, h.str_new(b"boom").unwrap());
        assert_eq!(h.call_global("byondapi_stack_trace", &[text]).unwrap(), HostValue::null());
        h.call_global("second", &[]).unwrap();
        drop(h);
        let queued = crate::world::take_pending_calls(&mut world);
        assert_eq!(queued.len(), 2);
        assert_eq!(queued[0].name, "byondapi_stack_trace");
        assert_eq!(queued[0].args, vec![DmValue::String("boom".into())]);
        assert_eq!(queued[0].receiver, None);
        assert_eq!(queued[1].name, "second");
        assert!(crate::world::take_pending_calls(&mut world).is_empty(), "draining empties the queue");
    }

    #[test]
    fn a_receiver_call_without_a_runner_fails_naming_the_proc() {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let access = EcsWorldAccess::default();
        let h = host(&access, &mut world);
        let receiver = h.to_host(&DmValue::Entity(entity)).unwrap();
        let err = h.call(receiver, "air_template", &[]).unwrap_err();
        assert!(format!("{err}").contains("air_template"), "{err}");
    }

    #[test]
    fn the_global_reference_reads_and_writes_global_variables_through_the_world() {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let access = Globals(Default::default());
        let h = host(&access, &mut world);
        let global = HostValue::new_global_ref();
        let value = h.to_host(&DmValue::Entity(entity)).unwrap();
        h.var_write(global, "SSair", value).unwrap();
        let back = h.var_read(global, "SSair").unwrap();
        assert_eq!(h.to_dm(back).unwrap(), DmValue::Entity(entity), "the same object, by stable id");
        assert!(h.var_read(global, "nothing").is_err());
    }
}
