//! The world store: objects, lists, globals; built from a `ProgramImage`.

use std::collections::BTreeMap;
use std::sync::Arc;

use rustydream_image::{Const, GlobalId, InstId, Operand, ProcId, ProgramImage, StrId, TypeId, VarRef};

use crate::names::Names;
use crate::types::{TypeTable, proc_label};
use crate::value::{ListId, ObjId, Value};

/// A named, counted failure. Nothing pretends to succeed: whatever the world
/// cannot do yet is recorded here with what it was asked.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Gap {
    /// An instance initializer used an instruction the constant decoder does not read.
    InitInstruction { opcode: u32 },
    /// An instance initializer wrote a variable its type does not have.
    InitUnknownVar { ty: TypeId, name: StrId },
    /// An instance initializer wrote a receiver other than `src`.
    InitReceiver,
    /// An initializer popped from an empty stack.
    InitStack,
    /// A default needs the type's initializer proc (a list or `new`), which
    /// needs the interpreter.
    HiddenDefault,
    /// A map-style instance constant used where the world needs a value.
    UnresolvedInstance,
}

#[derive(Clone, Debug)]
pub struct Obj {
    pub ty: TypeId,
    /// Parallel to `types.info(ty).vars`.
    pub vars: Vec<Value>,
    pub loc: Option<ObjId>,
    pub contents: Vec<ObjId>,
    /// `(x, y, z)`, 1-based; zero when not on the map.
    pub pos: [u16; 3],
    pub deleted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct List {
    pub items: Vec<Value>,
    /// Associative entries `(key, value)`, in insertion order.
    pub assoc: Vec<(Value, Value)>,
}

pub struct World {
    pub image: Arc<ProgramImage>,
    pub names: Names,
    pub types: TypeTable,
    pub objects: Vec<Obj>,
    pub lists: Vec<List>,
    pub globals: Vec<Value>,
    /// Globals whose value is built by the global initializer proc.
    pub globals_pending: Vec<GlobalId>,
    /// Gaps hit, with counts.
    pub gaps: BTreeMap<Gap, u64>,
    /// `[x][y][z]` turf of each cell, linear index x fastest then y then z.
    pub cells: Vec<Option<ObjId>>,
}

impl World {
    /// Stage 1 and 2: the type tree and the globals' declared values.
    pub fn from_image(image: Arc<ProgramImage>) -> Self {
        let names = Names::new(image.clone());
        let types = TypeTable::build(&image, &names);
        let mut globals = Vec::with_capacity(image.globals.len());
        let mut globals_pending = Vec::new();
        for (i, g) in image.globals.iter().enumerate() {
            match Value::from_const(&g.default) {
                Some(v) => globals.push(v),
                None => {
                    globals.push(Value::Null);
                    globals_pending.push(GlobalId(i as u32));
                }
            }
        }
        Self {
            image,
            names,
            types,
            objects: Vec::new(),
            lists: Vec::new(),
            globals,
            globals_pending,
            gaps: BTreeMap::new(),
            cells: Vec::new(),
        }
    }

    pub fn gap(&mut self, g: Gap) {
        *self.gaps.entry(g).or_insert(0) += 1;
    }

    pub fn new_list(&mut self, items: Vec<Value>) -> ListId {
        self.lists.push(List { items, assoc: Vec::new() });
        ListId((self.lists.len() - 1) as u32)
    }

    /// A new object of `ty` with the type's default values. Defaults built by
    /// code (`Hidden`) are left null and counted as a gap; the interpreter's
    /// run of the type initializer fills them in.
    pub fn create_object(&mut self, ty: TypeId) -> ObjId {
        let n = self.types.info(ty).vars.len();
        let mut vars = Vec::with_capacity(n);
        let mut hidden = 0u64;
        for i in 0..n {
            let c = self.types.info(ty).vars[i].1;
            match Value::from_const(&c) {
                Some(v) => vars.push(v),
                None => {
                    if matches!(c, Const::Hidden(_)) {
                        hidden += 1;
                    }
                    vars.push(Value::Null);
                }
            }
        }
        if hidden > 0 {
            *self.gaps.entry(Gap::HiddenDefault).or_insert(0) += hidden;
        }
        self.objects.push(Obj { ty, vars, loc: None, contents: Vec::new(), pos: [0; 3], deleted: false });
        ObjId((self.objects.len() - 1) as u32)
    }

    pub fn var_slot(&self, ty: TypeId, name: StrId) -> Option<usize> {
        self.types.info(ty).vars.binary_search_by_key(&name, |e| e.0).ok()
    }

    pub fn get_var(&self, o: ObjId, name: StrId) -> Option<Value> {
        let obj = &self.objects[o.0 as usize];
        self.var_slot(obj.ty, name).map(|s| obj.vars[s])
    }

    /// Apply a map placement's variable overrides.
    ///
    /// An instance initializer is a proc of bytecode; the ones the compiler
    /// writes for placements are straight-line constant assignments:
    /// `value pushes ... ; SetVar src.<field>` repeated, then `End`. This
    /// reads exactly that and records a named gap for anything else.
    pub fn apply_instance_init(&mut self, obj: ObjId, init: ProcId) -> bool {
        let image = self.image.clone();
        let proc = &image.procs[init.index()];
        let mut stack: Vec<Value> = Vec::new();
        let mut ok = true;
        for insn in &proc.code {
            match insn.opcode {
                0x84 | 0x85 => {}
                0x50 => match insn.operands.first() {
                    Some(Operand::Word(w)) => stack.push(Value::Num(*w as f32)),
                    _ => ok = false,
                },
                0x60 => match insn.operands.first() {
                    Some(Operand::Value(v)) => match Value::from_const(&v.constant) {
                        Some(val) => stack.push(val),
                        None => match v.constant {
                            Const::Instance(i) => {
                                let o = self.create_from_instance(i);
                                stack.push(Value::Obj(o));
                            }
                            _ => {
                                self.gap(Gap::UnresolvedInstance);
                                ok = false;
                                stack.push(Value::Null);
                            }
                        },
                    },
                    _ => ok = false,
                },
                0x1a => {
                    let n = match insn.operands.first() {
                        Some(Operand::Word(w)) => *w as usize,
                        _ => 0,
                    };
                    if stack.len() < n {
                        self.gap(Gap::InitStack);
                        ok = false;
                        continue;
                    }
                    let items = stack.split_off(stack.len() - n);
                    let id = self.new_list(items);
                    stack.push(Value::List(id));
                }
                0x34 => {
                    let Some(Operand::Var(VarRef::SetCache(recv, field))) = insn.operands.first() else {
                        self.gap(Gap::InitReceiver);
                        ok = false;
                        stack.pop();
                        continue;
                    };
                    let (VarRef::Src, VarRef::Field(name)) = (&**recv, &**field) else {
                        self.gap(Gap::InitReceiver);
                        ok = false;
                        stack.pop();
                        continue;
                    };
                    let Some(v) = stack.pop() else {
                        self.gap(Gap::InitStack);
                        ok = false;
                        continue;
                    };
                    let ty = self.objects[obj.0 as usize].ty;
                    match self.var_slot(ty, *name) {
                        Some(slot) => self.objects[obj.0 as usize].vars[slot] = v,
                        None => {
                            self.gap(Gap::InitUnknownVar { ty, name: *name });
                            ok = false;
                        }
                    }
                }
                0x0 => break,
                op => {
                    self.gap(Gap::InitInstruction { opcode: op });
                    ok = false;
                }
            }
        }
        ok
    }

    /// A new object for a placement record, overrides applied.
    pub fn create_from_instance(&mut self, inst: InstId) -> ObjId {
        let rec = self.image.instances[inst.index()];
        let obj = self.create_object(rec.ty);
        if let Some(init) = rec.init {
            self.apply_instance_init(obj, init);
        }
        obj
    }

    /// The globals the global initializer assigns, in the order it assigns them
    /// the first time, with the source line of the assignment when the program
    /// has debug markers. This is the run order the interpreter must reproduce.
    pub fn global_init_order(&self) -> Vec<(GlobalId, Option<(StrId, u32)>)> {
        let Some(init) = self.image.world.global_init else { return Vec::new() };
        let proc = &self.image.procs[init.index()];
        let mut seen = vec![false; self.image.globals.len()];
        let mut out = Vec::new();
        let mut at: Option<(StrId, u32)> = None;
        let mut file: Option<StrId> = None;
        for insn in &proc.code {
            match (insn.opcode, insn.operands.first()) {
                (0x84, Some(Operand::Str(s))) => file = Some(*s),
                (0x85, Some(Operand::Word(l))) => at = file.map(|f| (f, *l)),
                (0x34 | 0x35, Some(Operand::Var(VarRef::Global(g)))) => {
                    if !std::mem::replace(&mut seen[g.index()], true) {
                        out.push((*g, at));
                    }
                }
                _ => {}
            }
        }
        out
    }

    pub fn proc_label(&self, p: ProcId) -> String {
        proc_label(&self.image, p)
    }

    pub fn gap_text(&self, g: &Gap) -> String {
        match g {
            Gap::InitInstruction { opcode } => format!("instance initializer instruction {opcode:#x}"),
            Gap::InitUnknownVar { ty, name } => format!(
                "instance initializer sets unknown var {} on {}",
                self.names.text(*name),
                self.image.text(self.image.types[ty.index()].path)
            ),
            Gap::InitReceiver => "instance initializer writes a receiver other than src".into(),
            Gap::InitStack => "instance initializer popped an empty stack".into(),
            Gap::HiddenDefault => "variable default built by a type initializer proc (needs the interpreter)".into(),
            Gap::UnresolvedInstance => "instance constant that is not a placement".into(),
        }
    }
}
