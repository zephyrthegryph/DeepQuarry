//! `vg_host::Host` over the runtime's values.

use std::cell::RefCell;
use std::collections::HashMap;

use bevy_ecs::prelude::{Entity, Resource, World};
use rustydream_ecs::{DmList, DmValue, EcsVmError, GeneratedRuntime};
use vg_host::{Host, HostError, HostType, HostValue};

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

    fn entity_of(&self, value: HostValue) -> Res<Entity> {
        if value.get_type() == HostType::Turf as u8 {
            return Err(host_err(
                "BYOND-only: a turf reference needs the runtime's turf table (turf id -> entity), which is not exposed to natives yet",
            ));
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
            DmValue::Entity(e) => HostValue::new_ref(HostType::Obj, self.entity_id(*e)),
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
        } else if kind == HostType::Turf as u8 {
            return Err(host_err(
                "BYOND-only: a bind returned a turf reference; the runtime has no turf id -> entity table for natives yet",
            ));
        } else {
            DmValue::Entity(self.entity_of(value)?)
        })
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
        let entity = self.entity_of(obj)?;
        let value = self
            .runtime
            .load_field(&self.world.borrow(), entity, name)
            .map_err(vm_err)?;
        self.to_host(&value)
    }
    fn var_write(&self, obj: HostValue, name: &str, value: HostValue) -> Res<()> {
        let entity = self.entity_of(obj)?;
        let value = self.to_dm(value)?;
        self.runtime
            .store_field(&mut self.world.borrow_mut(), entity, name, value)
            .map_err(vm_err)
    }
    fn call(&self, _obj: HostValue, name: &str, _args: &[HostValue]) -> Res<HostValue> {
        Err(host_err(format!(
            "BYOND-only: calling the DM proc `{name}` from a native is not available to runtime natives yet"
        )))
    }
    fn call_global(&self, name: &str, _args: &[HostValue]) -> Res<HostValue> {
        Err(host_err(format!(
            "BYOND-only: calling the global DM proc `{name}` from a native is not available to runtime natives yet"
        )))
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
    world: &mut World,
    symbol: &str,
    call: fn(&mut [HostValue]) -> eyre::Result<HostValue>,
    args: &[DmValue],
) -> Result<DmValue, EcsVmError> {
    let tables = world.remove_resource::<HostTables>().unwrap_or_default();
    let host = RuntimeHost {
        runtime,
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
