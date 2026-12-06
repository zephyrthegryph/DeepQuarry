//! Integration boundary connecting portable VM execution to world state.

pub mod boot;
pub mod live_server;
pub mod world_thread;

use rustydream_ir::{Constant, Program};
use rustydream_vm::{FiberId, Host, Value, Vm, VmError};
use rustydream_world::{AtomId, Position, SessionId, World, WorldError};
use std::collections::BTreeMap;

pub struct Engine {
    vm: Vm,
    world: World,
    type_defaults: BTreeMap<String, BTreeMap<String, Constant>>,
}

impl Engine {
    pub fn new(program: Program) -> Self {
        let type_defaults = collect_type_defaults(&program);
        Self {
            vm: Vm::new(program),
            world: World::default(),
            type_defaults,
        }
    }
    pub fn vm(&self) -> &Vm {
        &self.vm
    }
    pub fn world(&self) -> &World {
        &self.world
    }
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
    pub fn spawn(&mut self, procedure: u32, args: Vec<Value>) -> Result<FiberId, VmError> {
        self.vm.spawn(procedure, args)
    }
    pub fn start(&mut self) -> Result<(), WorldError> {
        self.world.start()
    }
    pub fn shutdown(&mut self) -> Result<(), WorldError> {
        self.world.shutdown()
    }
    pub fn step_tick(&mut self) -> Result<u64, WorldError> {
        let tick = self.world.advance_tick()?;
        let mut host = WorldHost {
            world: &mut self.world,
            type_defaults: &self.type_defaults,
        };
        self.vm.step_tick_with_host(&mut host);
        Ok(tick)
    }
}

struct WorldHost<'a> {
    world: &'a mut World,
    type_defaults: &'a BTreeMap<String, BTreeMap<String, Constant>>,
}
impl Host for WorldHost<'_> {
    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, String> {
        match name {
            "atom_spawn" => {
                require_arity(name, args, 1)?;
                let path = string_arg(args, 0)?;
                let atom = self.world.spawn_atom(path, None);
                if let Some(defaults) = self.type_defaults.get(path) {
                    for (var, value) in defaults {
                        self.world
                            .set_var(atom, var, value.clone())
                            .map_err(world_error)?;
                    }
                }
                Ok(Value::Reference(rustydream_vm::Reference(atom.0)))
            }
            "atom_set_var" => {
                require_arity(name, args, 3)?;
                let atom = atom_arg(args, 0)?;
                let name = string_arg(args, 1)?;
                let value = constant_arg(args, 2)?;
                self.world.set_var(atom, name, value).map_err(world_error)?;
                Ok(args[2].clone())
            }
            "atom_move" => {
                require_arity(name, args, 4)?;
                let atom = atom_arg(args, 0)?;
                let x = number_arg(args, 1)? as i32;
                let y = number_arg(args, 2)? as i32;
                let z = number_arg(args, 3)? as i32;
                self.world
                    .move_atom(atom, Some(Position::new(x, y, z)))
                    .map_err(world_error)?;
                Ok(Value::Null)
            }
            "output" => {
                require_arity(name, args, 2)?;
                let session = session_arg(args.first().ok_or("output requires target")?)?;
                let text = args.get(1).ok_or("output requires text")?.to_string_value();
                self.world
                    .output(session, "main", text)
                    .map_err(world_error)?;
                Ok(Value::Null)
            }
            "locate_coord" => {
                require_arity(name, args, 3)?;
                let target = Position::new(
                    number_arg(args, 0)? as i32,
                    number_arg(args, 1)? as i32,
                    number_arg(args, 2)? as i32,
                );
                Ok(self
                    .world
                    .atoms()
                    .find(|atom| atom.position == Some(target))
                    .map(|atom| Value::Reference(rustydream_vm::Reference(atom.id.0)))
                    .unwrap_or(Value::Null))
            }
            "get_dir" => {
                require_arity(name, args, 2)?;
                let from = self
                    .world
                    .atom(atom_arg(args, 0)?)
                    .and_then(|atom| atom.position)
                    .ok_or("get_dir origin has no position")?;
                let to = self
                    .world
                    .atom(atom_arg(args, 1)?)
                    .and_then(|atom| atom.position)
                    .ok_or("get_dir destination has no position")?;
                let mut direction = 0;
                if to.y > from.y {
                    direction |= 1
                } else if to.y < from.y {
                    direction |= 2
                }
                if to.x > from.x {
                    direction |= 4
                } else if to.x < from.x {
                    direction |= 8
                }
                Ok(Value::Number(direction as f64))
            }
            "get_step" => {
                require_arity(name, args, 2)?;
                let origin = self
                    .world
                    .atom(atom_arg(args, 0)?)
                    .and_then(|atom| atom.position)
                    .ok_or("get_step atom has no position")?;
                let direction = number_arg(args, 1)? as i32;
                let target = Position::new(
                    origin.x
                        + if direction & 4 != 0 {
                            1
                        } else if direction & 8 != 0 {
                            -1
                        } else {
                            0
                        },
                    origin.y
                        + if direction & 1 != 0 {
                            1
                        } else if direction & 2 != 0 {
                            -1
                        } else {
                            0
                        },
                    origin.z,
                );
                Ok(self
                    .world
                    .atoms()
                    .find(|atom| atom.position == Some(target))
                    .map(|atom| Value::Reference(rustydream_vm::Reference(atom.id.0)))
                    .unwrap_or(Value::Null))
            }
            _ => Err(format!("unsupported world host operation {name}")),
        }
    }
}

trait DisplayValue {
    fn to_string_value(&self) -> String;
}
impl DisplayValue for Value {
    fn to_string_value(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Number(v) => v.to_string(),
            Value::String(v) => v.clone(),
            other => format!("{other:?}"),
        }
    }
}
fn string_arg(args: &[Value], index: usize) -> Result<&str, String> {
    match args.get(index) {
        Some(Value::String(value)) => Ok(value),
        _ => Err(format!("argument {index} must be string")),
    }
}
fn number_arg(args: &[Value], index: usize) -> Result<f64, String> {
    args.get(index)
        .ok_or_else(|| format!("missing argument {index}"))?
        .as_number()
        .map_err(|e| format!("{e:?}"))
}
fn atom_arg(args: &[Value], index: usize) -> Result<AtomId, String> {
    match args.get(index) {
        Some(Value::Reference(reference)) => Ok(AtomId(reference.0)),
        Some(Value::Number(value)) if *value >= 0.0 => Ok(AtomId(*value as u64)),
        _ => Err(format!("argument {index} must be atom reference")),
    }
}
fn session_arg(value: &Value) -> Result<Option<SessionId>, String> {
    match value {
        Value::Null => Ok(None),
        Value::Number(value) if *value >= 0.0 => Ok(Some(SessionId(*value as u64))),
        _ => Err("output target must be session id or null".into()),
    }
}
fn constant_arg(args: &[Value], index: usize) -> Result<Constant, String> {
    match args.get(index) {
        Some(Value::Null) => Ok(Constant::Null),
        Some(Value::Number(v)) => Ok(Constant::Number(*v)),
        Some(Value::String(v)) => Ok(Constant::String(v.clone())),
        _ => Err(format!("argument {index} is not a world constant")),
    }
}
fn world_error(error: WorldError) -> String {
    format!("world error: {error:?}")
}
fn require_arity(name: &str, args: &[Value], expected: usize) -> Result<(), String> {
    if args.len() == expected {
        Ok(())
    } else {
        Err(format!(
            "host operation {name} expects {expected} arguments, got {}",
            args.len()
        ))
    }
}

fn collect_type_defaults(program: &Program) -> BTreeMap<String, BTreeMap<String, Constant>> {
    let by_id: BTreeMap<u32, _> = program
        .types
        .iter()
        .filter_map(|ty| ty.id.map(|id| (id, ty)))
        .collect();
    let mut result = BTreeMap::new();
    for ty in &program.types {
        let mut chain = vec![ty];
        let mut parent = ty.parent_id;
        while let Some(id) = parent {
            let Some(next) = by_id.get(&id) else { break };
            chain.push(*next);
            parent = next.parent_id;
        }
        let mut values = BTreeMap::new();
        for item in chain.into_iter().rev() {
            values.extend(item.variables.clone());
        }
        result.insert(ty.path.clone(), values);
    }
    result
}
