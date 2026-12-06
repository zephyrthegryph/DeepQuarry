//! `.dmb` -> [`ProgramImage`] producer, and the link-back used to prove it.
//!
//! [`from_dmb`] reads a linked `.dmb` with `byond-dmb`, decodes every proc
//! with `byond_dmb::bytecode` and resolves every table index to an image id.
//! Anything that cannot be decoded or resolved is a hard [`ImageError`] naming
//! the proc and opcode; nothing is skipped.
//!
//! [`DmbLayout`] records which `.dmb` row each image entry came from.
//! [`link_proc_words`] re-resolves an image proc back to `.dmb` words through
//! it; [`verify_round_trip`] checks every proc reproduces the original code
//! exactly.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use byond_dmb::bytecode::{self, Operand as DOperand};
use byond_dmb::dmb::Dmb;
use byond_dmb::ids::NONE;
use byond_dmb::operands::{Value as DValue, ValueKind, Variable as DVariable};

use crate::code::*;
use crate::ids::*;
use crate::model::*;
use crate::{ProgramImage, StringInterner, IMAGE_VERSION};

/// A fatal problem producing or checking an image.
#[derive(Debug)]
pub struct ImageError(pub String);

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ImageError {}

type Res<T> = Result<T, ImageError>;

fn err<T>(message: impl Into<String>) -> Res<T> {
    Err(ImageError(message.into()))
}

/// Which `.dmb` row each image entry came from (for the link-back check).
#[derive(Debug, Default)]
pub struct DmbLayout {
    /// `StrId` -> first `.dmb` string index with that content.
    pub strings: Vec<u32>,
    /// `TypeId` -> class index.
    pub types: Vec<u32>,
    /// `ProcId` -> proc table index.
    pub procs: Vec<u32>,
    /// `GlobalId` -> variable id.
    pub globals: Vec<u32>,
    /// `ResId` -> resource table index.
    pub resources: Vec<u32>,
    /// `InstId` -> instance table index.
    pub instances: Vec<u32>,
    /// `TypeId` -> mob table index, for types that have a mob record.
    pub mob_of_type: HashMap<TypeId, u32>,
    /// Opcode number -> name, for every opcode seen.
    pub opcode_names: BTreeMap<u32, &'static str>,
    /// Number of `.dmb` strings, for the count cross-check.
    pub dmb_string_count: usize,
}

/// The result of [`from_dmb_full`].
pub struct Loaded {
    /// The image.
    pub image: ProgramImage,
    /// Row mapping.
    pub layout: DmbLayout,
    /// The source tables, kept for cross-checks.
    pub dmb: Dmb,
}

/// Read `path` (and a sibling `.rsc` when present, for resource paths).
pub fn from_dmb(path: &Path) -> Res<ProgramImage> {
    Ok(from_dmb_full(path)?.image)
}

/// Like [`from_dmb`] but keeps the layout and source tables.
pub fn from_dmb_full(path: &Path) -> Res<Loaded> {
    let bytes = std::fs::read(path).map_err(|e| ImageError(format!("{}: {e}", path.display())))?;
    let dmb = Dmb::from_bytes(&bytes).map_err(|e| ImageError(format!("{}: {e}", path.display())))?;
    drop(bytes);
    let rsc = path.with_extension("rsc");
    let names = if rsc.exists() { read_rsc_names(&rsc)? } else { HashMap::new() };
    let (image, layout) = Builder::new(&dmb, names).build()?;
    Ok(Loaded { image, layout, dmb })
}

fn read_rsc_names(path: &Path) -> Res<HashMap<(u32, u8), Vec<u8>>> {
    use byond_dmb::rsc::{read_entry, Entry};
    let file = std::fs::File::open(path).map_err(|e| ImageError(format!("{}: {e}", path.display())))?;
    let mut reader = std::io::BufReader::with_capacity(1 << 20, file);
    let mut names = HashMap::new();
    loop {
        match read_entry(&mut reader) {
            Ok(Some(Entry::Named(resource))) => {
                names.entry((resource.id, resource.kind)).or_insert(resource.name.clone());
            }
            Ok(Some(_)) => {}
            Ok(None) => break,
            Err(e) => return err(format!("{}: {e}", path.display())),
        }
    }
    Ok(names)
}

struct Builder<'a> {
    dmb: &'a Dmb,
    rsc_names: HashMap<(u32, u8), Vec<u8>>,
    strings: StringInterner,
    str_map: Vec<StrId>,
    proc_map: Vec<Option<ProcId>>,
    mob_class: Vec<u32>,
    globals: Vec<GlobalDef>,
    global_map: HashMap<u32, GlobalId>,
    layout: DmbLayout,
}

impl<'a> Builder<'a> {
    fn new(dmb: &'a Dmb, rsc_names: HashMap<(u32, u8), Vec<u8>>) -> Self {
        Self {
            dmb,
            rsc_names,
            strings: StringInterner::new(),
            str_map: Vec::new(),
            proc_map: Vec::new(),
            mob_class: dmb.mobs.iter().map(|m| m.class).collect(),
            globals: Vec::new(),
            global_map: HashMap::new(),
            layout: DmbLayout::default(),
        }
    }

    // ---- id resolution ----

    fn s(&self, id: u32, what: &str) -> Res<StrId> {
        match self.str_map.get(id as usize) {
            Some(s) => Ok(*s),
            None => err(format!("{what}: string id {id:#x} out of range")),
        }
    }
    fn so(&self, id: u32, what: &str) -> Res<Option<StrId>> {
        if id == NONE { Ok(None) } else { self.s(id, what).map(Some) }
    }
    fn ty(&self, id: u32, what: &str) -> Res<TypeId> {
        if (id as usize) < self.dmb.classes.len() {
            Ok(TypeId(id))
        } else {
            err(format!("{what}: class id {id:#x} out of range"))
        }
    }
    fn tyo(&self, id: u32, what: &str) -> Res<Option<TypeId>> {
        if id == NONE { Ok(None) } else { self.ty(id, what).map(Some) }
    }
    fn mob_ty(&self, mob: u32, what: &str) -> Res<TypeId> {
        match self.mob_class.get(mob as usize) {
            Some(&class) => self.ty(class, what),
            None => err(format!("{what}: mob id {mob:#x} out of range")),
        }
    }
    fn res(&self, id: u32, what: &str) -> Res<ResId> {
        if (id as usize) < self.dmb.resources.len() {
            Ok(ResId(id))
        } else {
            err(format!("{what}: resource id {id:#x} out of range"))
        }
    }
    fn reso(&self, id: u32, what: &str) -> Res<Option<ResId>> {
        if id == NONE { Ok(None) } else { self.res(id, what).map(Some) }
    }
    fn proc(&self, id: u32, what: &str) -> Res<ProcId> {
        match self.proc_map.get(id as usize) {
            Some(Some(p)) => Ok(*p),
            _ => err(format!("{what}: proc id {id:#x} is not a proc")),
        }
    }
    fn proco(&self, id: u32, what: &str) -> Res<Option<ProcId>> {
        if id == NONE { Ok(None) } else { self.proc(id, what).map(Some) }
    }
    fn inst(&self, id: u32, what: &str) -> Res<InstId> {
        if (id as usize) < self.dmb.instances.len() {
            Ok(InstId(id))
        } else {
            err(format!("{what}: instance id {id:#x} out of range"))
        }
    }
    fn insto(&self, id: u32, what: &str) -> Res<Option<InstId>> {
        if id == NONE { Ok(None) } else { self.inst(id, what).map(Some) }
    }
    fn list(&self, id: u32, what: &str) -> Res<&'a [u32]> {
        match self.dmb.lists.get(id as usize) {
            Some(l) => Ok(l.as_slice()),
            None => err(format!("{what}: list id {id:#x} out of range")),
        }
    }
    fn global(&mut self, var_id: u32, what: &str) -> Res<GlobalId> {
        if let Some(&g) = self.global_map.get(&var_id) {
            return Ok(g);
        }
        let Some(var) = self.dmb.variables.get(var_id as usize) else {
            return err(format!("{what}: global variable id {var_id:#x} out of range"));
        };
        let name = self.s(var.name, what)?;
        let default = self.const_of(var.kind, var.value, None, what)?;
        let id = GlobalId(self.globals.len() as u32);
        self.globals.push(GlobalDef { name, flags: 0, default });
        self.layout.globals.push(var_id);
        self.global_map.insert(var_id, id);
        Ok(id)
    }

    /// A tagged constant.
    fn const_of(&self, tag: u8, id: u32, number_bits: Option<u32>, what: &str) -> Res<Const> {
        use ValueKind as K;
        Ok(match K::from_tag(tag) {
            K::Null => Const::Null,
            K::Number => Const::Number(number_bits.unwrap_or(id)),
            K::String => Const::Str(self.s(id, what)?),
            K::Resource => Const::Resource(self.res(id, what)?),
            K::ProcPath => Const::Proc(self.proc(id, what)?),
            K::InstanceTypePath => Const::Instance(self.inst(id, what)?),
            K::HiddenInitializer => Const::Hidden(id),
            K::GlobalVars => Const::GlobalVars(id),
            K::MobPath => Const::Type { tag, ty: self.mob_ty(id, what)? },
            K::ClientPath | K::ListPath | K::FilePath | K::SavefilePath if id == 0 => {
                Const::Primitive(tag)
            }
            K::MovablePath | K::AtomPath | K::AreaPath | K::DatumPath | K::SavefilePath
            | K::FilePath | K::ListPath | K::ImagePath | K::ClientPath | K::BuiltinPath => {
                Const::Type { tag, ty: self.ty(id, what)? }
            }
            K::Other(t) => return err(format!("{what}: unknown value tag {t:#x} (payload {id:#x})")),
        })
    }

    fn value_of(&self, v: &DValue, what: &str) -> Res<Value> {
        let constant = self.const_of(v.tag(), v.id(), v.number_bits(), what)?;
        let tag_hi = (v.tag_word >> 16) as u16;
        let data_hi = if v.tag() == 0x2a { 0 } else { (v.data_word >> 16) as u16 };
        Ok(Value { constant, tag_hi, data_hi })
    }

    /// A constant in a record that has no room for the high wire bits.
    fn plain_const(&self, v: &DValue, what: &str) -> Res<Const> {
        let value = self.value_of(v, what)?;
        if value.tag_hi != 0 || value.data_hi != 0 {
            return err(format!("{what}: value has high wire bits {:#x}/{:#x}", v.tag_word, v.data_word));
        }
        Ok(value.constant)
    }

    // ---- build ----

    fn build(mut self) -> Res<(ProgramImage, DmbLayout)> {
        let dmb = self.dmb;
        self.layout.dmb_string_count = dmb.strings.len();

        for (index, string) in dmb.strings.iter().enumerate() {
            let id = self.strings.intern(&string.data);
            self.str_map.push(id);
            if id.index() == self.layout.strings.len() {
                self.layout.strings.push(index as u32);
            }
        }

        let mut image = ProgramImage::new();
        image.header = ImageHeader {
            executor_line: dmb.header.executor_line.clone(),
            version_line: dmb.header.version_line.clone(),
            compatibility_line: dmb.header.compatibility_line.clone(),
            flags: dmb.header.flags,
            extended_flags: dmb.header.extended_flags,
        };

        // Resources.
        for (index, r) in dmb.resources.iter().enumerate() {
            let path = match self.rsc_names.get(&(r.id, r.kind)) {
                Some(name) => Some(self.strings.intern(name)),
                None => None,
            };
            image.resources.push(ResourceDef { id: r.id, kind: r.kind, path });
            self.layout.resources.push(index as u32);
        }

        // Proc ids: every non-reserved proc keeps its place.
        for index in 0..dmb.procs.len() {
            if dmb.is_reserved_proc_slot(index) {
                self.proc_map.push(None);
            } else {
                self.proc_map.push(Some(ProcId(self.layout.procs.len() as u32)));
                self.layout.procs.push(index as u32);
            }
        }
        // Mob rows must name distinct classes for the link-back to be exact.
        for (mob_index, mob) in dmb.mobs.iter().enumerate() {
            let t = self.ty(mob.class, "mob record")?;
            if self.layout.mob_of_type.insert(t, mob_index as u32).is_some() {
                return err(format!("two mob records name class {}", mob.class));
            }
        }
        for class in 0..dmb.classes.len() {
            self.layout.types.push(class as u32);
        }
        for index in 0..dmb.instances.len() {
            self.layout.instances.push(index as u32);
        }

        // Proc owners from the lists.
        let mut owners: Vec<Option<(ProcOwner, bool)>> = vec![None; dmb.procs.len()];
        for (class_index, class) in dmb.classes.iter().enumerate() {
            let owner = ProcOwner::Type(TypeId(class_index as u32));
            if class.verb_list_id() != NONE {
                for &p in self.list(class.verb_list_id(), "class verb list")? {
                    if p != NONE {
                        if let Some(slot) = owners.get_mut(p as usize) {
                            slot.get_or_insert((owner, true));
                        }
                    }
                }
            }
            if class.proc_list_id() != NONE {
                for &p in self.list(class.proc_list_id(), "class proc list")? {
                    if p != NONE {
                        if let Some(slot) = owners.get_mut(p as usize) {
                            slot.get_or_insert((owner, false));
                        }
                    }
                }
            }
        }
        if dmb.world.proc_list_id() != NONE {
            for &p in self.list(dmb.world.proc_list_id(), "world proc list")? {
                if p != NONE {
                    if let Some(slot) = owners.get_mut(p as usize) {
                        slot.get_or_insert((ProcOwner::Global, false));
                    }
                }
            }
        }

        // Types.
        for (index, class) in dmb.classes.iter().enumerate() {
            let what = format!("type #{index}");
            image.types.push(self.type_def(index, class, &what)?);
        }

        // Instances.
        for (index, inst) in dmb.instances.iter().enumerate() {
            let what = format!("instance #{index}");
            let ty = if inst.kind == 8 {
                self.mob_ty(inst.class, &what)?
            } else {
                self.ty(inst.class, &what)?
            };
            image.instances.push(Instance { kind: inst.kind, ty, init: self.proco(inst.initializer, &what)? });
        }

        // Procs.
        for index in 0..dmb.procs.len() {
            if dmb.is_reserved_proc_slot(index) {
                continue;
            }
            let (owner, is_verb) = owners[index].unwrap_or((ProcOwner::Generated, false));
            image.procs.push(self.proc_def(index, owner, is_verb)?);
        }

        // Footer flags of globals.
        let footer = dmb.global_variable_flags().ok_or_else(|| ImageError("global footer list is malformed".into()))?;
        let mut flagged = Vec::new();
        for (var_id, flags) in footer {
            let g = self.global(var_id, "global footer")?;
            flagged.push((g, flags));
        }
        for (g, flags) in flagged {
            self.globals[g.index()].flags = flags;
        }

        // World.
        image.world = self.world_settings()?;

        // Map.
        image.map = self.map()?;

        image.globals = std::mem::take(&mut self.globals);
        image.strings = std::mem::take(&mut self.strings).finish();
        debug_assert_eq!(image.version, IMAGE_VERSION);
        Ok((image, self.layout))
    }

    fn type_def(&mut self, index: usize, class: &byond_dmb::dmb::Class, what: &str) -> Res<TypeDef> {
        let dmb = self.dmb;
        let mut t = TypeDef {
            path: self.s(class.path_string_id(), what)?,
            parent: self.tyo(class.parent_class_id(), what)?,
            name: self.so(class.name_string_id(), what)?,
            desc: self.so(class.description_string_id(), what)?,
            icon: self.reso(class.icon_resource_id(), what)?,
            icon_state: self.so(class.icon_state_string_id(), what)?,
            text: self.so(class.text, what)?,
            maptext: self.so(class.maptext, what)?,
            maptext_geometry: class.maptext_geometry,
            suffix: self.so(class.suffix, what)?,
            dir: class.direction,
            interface: class.interface,
            interface_ext: class.extended_interface,
            flags: class.flags,
            layer_bits: class.layer_bits,
            transform_flag: class.transform_flag,
            transform: class.transform,
            color_matrix_flag: class.color_matrix_flag,
            color_matrix: class.color_matrix,
            ..TypeDef::default()
        };
        if class.verb_list_id() != NONE {
            for &p in self.list(class.verb_list_id(), what)? {
                if p != NONE {
                    t.verbs.push(self.proc(p, what)?);
                }
            }
        }
        if class.proc_list_id() != NONE {
            for &p in self.list(class.proc_list_id(), what)? {
                if p != NONE {
                    t.procs.push(self.proc(p, what)?);
                }
            }
        }
        t.initializer = self.proco(class.initializer_proc_id(), what)?;
        if class.defining_variable_list_id() != NONE {
            let decls = dmb
                .class_variable_declarations(index)
                .ok_or_else(|| ImageError(format!("{what}: malformed declaration list")))?;
            for (var_id, flags) in decls {
                let var = dmb
                    .variables
                    .get(var_id as usize)
                    .ok_or_else(|| ImageError(format!("{what}: declaration names variable {var_id:#x} out of range")))?;
                t.var_decls.push(VarDecl {
                    name: self.s(var.name, what)?,
                    flags,
                    default: self.const_of(var.kind, var.value, None, what)?,
                });
            }
        }
        if class.initialized_variable_list_id() != NONE {
            let values = dmb
                .class_initial_values(index)
                .ok_or_else(|| ImageError(format!("{what}: malformed initial value list")))?;
            for v in values {
                let var = dmb
                    .variables
                    .get(v.variable_id as usize)
                    .ok_or_else(|| ImageError(format!("{what}: initial value names variable {:#x} out of range", v.variable_id)))?;
                t.var_defaults.push((self.s(var.name, what)?, self.plain_const(&v.value, what)?));
            }
        }
        if class.overriding_variable_list_id() != NONE {
            let values = dmb
                .class_builtin_overrides(index)
                .ok_or_else(|| ImageError(format!("{what}: malformed builtin override list")))?;
            for v in values {
                t.builtin_overrides.push((self.s(v.name_string_id, what)?, self.plain_const(&v.value, what)?));
            }
        }
        if let Some(&mob_index) = self.layout.mob_of_type.get(&TypeId(index as u32)) {
            let mob = &dmb.mobs[mob_index as usize];
            t.mob = Some(MobInfo { key: self.so(mob.key, what)?, sight: mob.sight, extended_sight: mob.extended_sight });
        }
        Ok(t)
    }

    fn proc_def(&mut self, index: usize, owner: ProcOwner, is_verb: bool) -> Res<ProcDef> {
        let dmb = self.dmb;
        let p = &dmb.procs[index];
        let label = match self.so(p.strings[0], "proc")? {
            Some(s) => String::from_utf8_lossy(&self.strings_bytes(s)).into_owned(),
            None => "<generated>".to_string(),
        };
        let what = format!("proc #{index} {label}");
        let path = self.so(p.strings[0], &what)?;
        let name = self.so(p.strings[1], &what)?;
        let desc = self.so(p.strings[2], &what)?;
        let category = self.so(p.strings[3], &what)?;

        let mut params = Vec::new();
        let args = dmb
            .proc_arguments(index)
            .ok_or_else(|| ImageError(format!("{what}: malformed argument list")))?;
        for a in args {
            if a.reserved != 0 {
                return err(format!("{what}: argument has non-zero reserved word {:#x}", a.reserved));
            }
            let var = dmb
                .variables
                .get(a.variable_id as usize)
                .ok_or_else(|| ImageError(format!("{what}: argument variable {:#x} out of range", a.variable_id)))?;
            let source_proc = match dmb.argument_source_proc_id(&a) {
                Some(p) => self.proco(p, &what)?,
                None => None,
            };
            params.push(ParamDef {
                name: self.s(var.name, &what)?,
                default: self.const_of(var.kind, var.value, None, &what)?,
                type_flags: a.type_flags,
                value_source: a.value_source,
                source_proc,
            });
        }

        let mut locals = Vec::new();
        let locals_id = p.code_locals_args[1];
        if locals_id != NONE {
            for &v in self.list(locals_id, &what)? {
                let var = dmb
                    .variables
                    .get(v as usize)
                    .ok_or_else(|| ImageError(format!("{what}: local variable {v:#x} out of range")))?;
                locals.push(LocalDef {
                    name: self.s(var.name, &what)?,
                    default: self.const_of(var.kind, var.value, None, &what)?,
                });
            }
        }

        let words = dmb
            .proc_code_words(index)
            .ok_or_else(|| ImageError(format!("{what}: no code list")))?;
        let (code, source) = self.code(words, &what)?;

        Ok(ProcDef {
            owner,
            is_verb,
            path,
            name,
            desc,
            category,
            src_kind: p.source_kind,
            src_param: p.source_parameter,
            flags_compact: p.flags,
            flags_extended: p.extended_flags,
            params,
            locals,
            source,
            code,
        })
    }

    fn strings_bytes(&self, id: StrId) -> Vec<u8> {
        self.dmb.strings[self.layout.strings[id.index()] as usize].data.clone()
    }

    fn code(&mut self, words: &[u32], what: &str) -> Res<(Vec<Insn>, Option<SourceLoc>)> {
        let decoded = bytecode::decode(words)
            .map_err(|e| ImageError(format!("{what}: decode error at word {}: {}", e.offset, e.reason)))?;
        let mut index_of: HashMap<usize, u32> = HashMap::with_capacity(decoded.len() + 1);
        for (i, ins) in decoded.iter().enumerate() {
            index_of.insert(ins.offset, i as u32);
        }
        index_of.insert(words.len(), decoded.len() as u32);
        let target = |word: u32, ins: &bytecode::Instruction| -> Res<u32> {
            match index_of.get(&(word as usize)) {
                Some(&i) => Ok(i),
                None => err(format!(
                    "{what}: opcode {:#x} {} at word {}: branch target {word} is not an instruction boundary",
                    ins.opcode, ins.name, ins.offset
                )),
            }
        };

        let mut out = Vec::with_capacity(decoded.len());
        let mut file: Option<StrId> = None;
        let mut source: Option<SourceLoc> = None;
        for ins in &decoded {
            self.layout.opcode_names.entry(ins.opcode).or_insert(ins.name);
            let ctx = format!("{what}: opcode {:#x} {} at word {}", ins.opcode, ins.name, ins.offset);
            let typed = ins
                .typed_operands()
                .map_err(|e| ImageError(format!("{ctx}: {}", e.reason)))?;
            let mut operands = Vec::with_capacity(typed.len());
            for (i, op) in typed.iter().enumerate() {
                operands.push(match op {
                    DOperand::Word(w) => {
                        if i == 0 && bytecode::is_branch_opcode(ins.opcode) {
                            Operand::Target(target(*w, ins)?)
                        } else if i == 0 && matches!(ins.opcode, 0x02 | 0x04 | 0x84) {
                            Operand::Str(self.s(*w, &ctx)?)
                        } else if (ins.opcode == 0x30 && i == 1) || (ins.opcode == 0xcd && i == 0) {
                            Operand::Proc(self.proc(*w, &ctx)?)
                        } else {
                            Operand::Word(*w)
                        }
                    }
                    DOperand::Value(v) => Operand::Value(self.value_of(v, &ctx)?),
                    DOperand::Variable(v) => Operand::Var(self.var_ref(v, &ctx)?),
                    DOperand::Switch { cases, default } => {
                        let mut out_cases = Vec::with_capacity(cases.len());
                        for (v, t) in cases {
                            out_cases.push((self.value_of(v, &ctx)?, target(*t, ins)?));
                        }
                        Operand::Switch { cases: out_cases, default: target(*default, ins)? }
                    }
                    DOperand::PickSwitch { cases, default } => {
                        let mut out_cases = Vec::with_capacity(cases.len());
                        for (p, t) in cases {
                            out_cases.push((*p, target(*t, ins)?));
                        }
                        Operand::PickSwitch { cases: out_cases, default: target(*default, ins)? }
                    }
                    DOperand::RangeSwitch { ranges, exact, default } => {
                        let mut r = Vec::with_capacity(ranges.len());
                        for (a, b, t) in ranges {
                            r.push((self.value_of(a, &ctx)?, self.value_of(b, &ctx)?, target(*t, ins)?));
                        }
                        let mut e = Vec::with_capacity(exact.len());
                        for (v, t) in exact {
                            e.push((self.value_of(v, &ctx)?, target(*t, ins)?));
                        }
                        Operand::RangeSwitch { ranges: r, exact: e, default: target(*default, ins)? }
                    }
                    DOperand::PickProb(ts) => {
                        let mut v = Vec::with_capacity(ts.len());
                        for t in ts {
                            v.push(target(*t, ins)?);
                        }
                        Operand::PickProb(v)
                    }
                });
            }
            if source.is_none() {
                match (ins.opcode, operands.first()) {
                    (0x84, Some(Operand::Str(s))) => file = Some(*s),
                    (0x85, Some(Operand::Word(line))) => {
                        if let Some(file) = file {
                            source = Some(SourceLoc { file, line: *line });
                        }
                    }
                    _ => {}
                }
            }
            out.push(Insn { opcode: ins.opcode, operands });
        }
        Ok((out, source))
    }

    fn var_ref(&mut self, v: &DVariable, what: &str) -> Res<VarRef> {
        Ok(match v {
            DVariable::Field(id) => VarRef::Field(self.s(*id, what)?),
            DVariable::Usr => VarRef::Usr,
            DVariable::Src => VarRef::Src,
            DVariable::Args => VarRef::Args,
            DVariable::Dot => VarRef::Dot,
            DVariable::Cache => VarRef::Cache,
            DVariable::CacheKey => VarRef::CacheKey,
            DVariable::CacheIndex => VarRef::CacheIndex,
            DVariable::World => VarRef::World,
            DVariable::Caller => VarRef::Caller,
            DVariable::Callee => VarRef::Callee,
            DVariable::Null => VarRef::Null,
            DVariable::Arg(n) => VarRef::Arg(*n),
            DVariable::Local(n) => VarRef::Local(*n),
            DVariable::Global(id) => VarRef::Global(self.global(*id, what)?),
            DVariable::SetCache(a, b) => {
                VarRef::SetCache(Box::new(self.var_ref(a, what)?), Box::new(self.var_ref(b, what)?))
            }
            DVariable::Initial(x) => VarRef::Initial(Box::new(self.var_ref(x, what)?)),
            DVariable::IsSaved(x) => VarRef::IsSaved(Box::new(self.var_ref(x, what)?)),
            DVariable::DynamicProc(id) => VarRef::DynamicProc(self.s(*id, what)?),
            DVariable::DynamicVerb(id) => VarRef::DynamicVerb(self.s(*id, what)?),
            DVariable::StaticProc(id) => VarRef::StaticProc(self.proc(*id, what)?),
            DVariable::StaticVerb(id) => VarRef::StaticVerb(self.proc(*id, what)?),
        })
    }

    fn world_settings(&mut self) -> Res<WorldSettings> {
        let dmb = self.dmb;
        let w = &dmb.world;
        let what = "world";
        let mut global_procs = Vec::new();
        if w.proc_list_id() != NONE {
            for &p in self.list(w.proc_list_id(), what)? {
                if p != NONE {
                    global_procs.push(self.proc(p, what)?);
                }
            }
        }
        let mut script_files = Vec::new();
        for &r in &w.client_script_files {
            script_files.push(self.res(r, what)?);
        }
        Ok(WorldSettings {
            default_mob: if w.mob_type_id() == NONE { None } else { Some(self.mob_ty(w.mob_type_id(), what)?) },
            default_turf: self.tyo(w.turf_class_id(), what)?,
            default_area: self.tyo(w.area_class_id(), what)?,
            global_procs,
            global_init: self.proco(w.global_initializer_proc_id(), what)?,
            domain: self.so(w.domain_string_id(), what)?,
            name: self.so(w.name_string_id(), what)?,
            tick_lag_ms: w.tick_lag,
            client_type: self.tyo(w.client, what)?,
            image_type: self.tyo(w.image, what)?,
            savefile_byond_version: w.savefile_byond_version,
            eye: w.eye,
            direction: w.direction,
            control: w.control,
            import_handler: w.unknown_byte,
            client_script: self.so(w.client_script, what)?,
            client_script_files: script_files,
            view_dimensions: w.view_dimensions,
            hub_password: self.so(w.hub_password, what)?,
            server_name: self.so(w.server_name, what)?,
            hub_number: w.hub_number,
            version: w.version,
            cache_lifespan: w.cache_lifespan,
            command_text: self.so(w.client_command_text_id(), what)?,
            command_prompt: self.so(w.client_command_prompt_id(), what)?,
            hub: self.so(w.hub_string_id(), what)?,
            channel: self.so(w.channel_string_id(), what)?,
            skin: self.reso(w.skin_resource_id(), what)?,
            icon_dimensions_format: w.icon_dimensions_format,
        })
    }

    fn map(&mut self) -> Res<MapGrid> {
        let dmb = self.dmb;
        let mut map = MapGrid { dimensions: dmb.dimensions, ..MapGrid::default() };
        let mut contents_ids: HashMap<u32, ContentsId> = HashMap::new();
        for (n, run) in dmb.grid.iter().enumerate() {
            let what = format!("grid run #{n}");
            let contents = if run.contents == NONE {
                None
            } else if let Some(&c) = contents_ids.get(&run.contents) {
                Some(c)
            } else {
                let mut list = Vec::new();
                for &i in self.list(run.contents, &what)? {
                    list.push(self.inst(i, &what)?);
                }
                let id = ContentsId(map.contents.len() as u32);
                map.contents.push(list);
                contents_ids.insert(run.contents, id);
                Some(id)
            };
            map.runs.push(GridRun {
                turf: self.insto(run.turf, &what)?,
                area: self.insto(run.area, &what)?,
                contents,
                copies: run.copies,
            });
        }
        for (n, o) in dmb.map_objects.iter().enumerate() {
            map.objects.push(MapObject { cell_delta: o.offset, instance: self.inst(o.instance, &format!("map object #{n}"))? });
        }
        Ok(map)
    }
}

// ---- link-back ----

fn dvalue(image: &ProgramImage, layout: &DmbLayout, v: &Value, out: &mut Vec<u32>) -> Res<()> {
    let (tag, id, number): (u8, u32, Option<u32>) = match v.constant {
        Const::Null => (0, 0, None),
        Const::Number(bits) => (0x2a, 0, Some(bits)),
        Const::Str(s) => (6, layout.strings[s.index()], None),
        Const::Resource(r) => (12, layout.resources[r.index()], None),
        Const::Type { tag, ty } => {
            let id = if tag == 8 {
                match layout.mob_of_type.get(&ty) {
                    Some(&m) => m,
                    None => return err("mob path names a type with no mob record"),
                }
            } else {
                layout.types[ty.index()]
            };
            (tag, id, None)
        }
        Const::Primitive(tag) => (tag, 0, None),
        Const::Proc(p) => (38, layout.procs[p.index()], None),
        Const::Instance(i) => (41, layout.instances[i.index()], None),
        Const::Hidden(t) => (62, t, None),
        Const::GlobalVars(t) => (82, t, None),
    };
    let _ = image;
    let words = match number {
        Some(bits) => DValue {
            tag_word: 0x2a | (u32::from(v.tag_hi) << 16),
            data_word: bits >> 16,
            extra_word: Some(bits & 0xffff),
        },
        None => DValue {
            tag_word: u32::from(tag) | (((id >> 16) & 0xff) << 8) | (u32::from(v.tag_hi) << 16),
            data_word: (id & 0xffff) | (u32::from(v.data_hi) << 16),
            extra_word: None,
        },
    };
    out.extend(words.encode());
    Ok(())
}

fn dvariable(layout: &DmbLayout, v: &VarRef) -> DVariable {
    match v {
        VarRef::Field(s) => DVariable::Field(layout.strings[s.index()]),
        VarRef::Usr => DVariable::Usr,
        VarRef::Src => DVariable::Src,
        VarRef::Args => DVariable::Args,
        VarRef::Dot => DVariable::Dot,
        VarRef::Cache => DVariable::Cache,
        VarRef::CacheKey => DVariable::CacheKey,
        VarRef::CacheIndex => DVariable::CacheIndex,
        VarRef::World => DVariable::World,
        VarRef::Caller => DVariable::Caller,
        VarRef::Callee => DVariable::Callee,
        VarRef::Null => DVariable::Null,
        VarRef::Arg(n) => DVariable::Arg(*n),
        VarRef::Local(n) => DVariable::Local(*n),
        VarRef::Global(g) => DVariable::Global(layout.globals[g.index()]),
        VarRef::SetCache(a, b) => DVariable::SetCache(Box::new(dvariable(layout, a)), Box::new(dvariable(layout, b))),
        VarRef::Initial(x) => DVariable::Initial(Box::new(dvariable(layout, x))),
        VarRef::IsSaved(x) => DVariable::IsSaved(Box::new(dvariable(layout, x))),
        VarRef::DynamicProc(s) => DVariable::DynamicProc(layout.strings[s.index()]),
        VarRef::DynamicVerb(s) => DVariable::DynamicVerb(layout.strings[s.index()]),
        VarRef::StaticProc(p) => DVariable::StaticProc(layout.procs[p.index()]),
        VarRef::StaticVerb(p) => DVariable::StaticVerb(layout.procs[p.index()]),
    }
}

/// Re-resolve one image proc's instructions to `.dmb` code words.
pub fn link_proc_words(image: &ProgramImage, layout: &DmbLayout, proc: &ProcDef) -> Res<Vec<u32>> {
    let mut words: Vec<u32> = Vec::new();
    let mut starts: Vec<u32> = Vec::with_capacity(proc.code.len() + 1);
    let mut patches: Vec<usize> = Vec::new();
    for ins in &proc.code {
        starts.push(words.len() as u32);
        words.push(ins.opcode);
        for op in &ins.operands {
            match op {
                Operand::Word(w) => words.push(*w),
                Operand::Str(s) => words.push(layout.strings[s.index()]),
                Operand::Proc(p) => words.push(layout.procs[p.index()]),
                Operand::Target(t) => {
                    patches.push(words.len());
                    words.push(*t);
                }
                Operand::Value(v) => dvalue(image, layout, v, &mut words)?,
                Operand::Var(v) => words.extend(dvariable(layout, v).encode()),
                Operand::Switch { cases, default } => {
                    words.push(cases.len() as u32);
                    for (v, t) in cases {
                        dvalue(image, layout, v, &mut words)?;
                        patches.push(words.len());
                        words.push(*t);
                    }
                    patches.push(words.len());
                    words.push(*default);
                }
                Operand::PickSwitch { cases, default } => {
                    words.push(cases.len() as u32);
                    for (p, t) in cases {
                        words.push(*p);
                        patches.push(words.len());
                        words.push(*t);
                    }
                    patches.push(words.len());
                    words.push(*default);
                }
                Operand::RangeSwitch { ranges, exact, default } => {
                    words.push(ranges.len() as u32);
                    for (a, b, t) in ranges {
                        dvalue(image, layout, a, &mut words)?;
                        dvalue(image, layout, b, &mut words)?;
                        patches.push(words.len());
                        words.push(*t);
                    }
                    words.push(exact.len() as u32);
                    for (v, t) in exact {
                        dvalue(image, layout, v, &mut words)?;
                        patches.push(words.len());
                        words.push(*t);
                    }
                    patches.push(words.len());
                    words.push(*default);
                }
                Operand::PickProb(ts) => {
                    words.push(ts.len() as u32);
                    for t in ts {
                        patches.push(words.len());
                        words.push(*t);
                    }
                }
            }
        }
    }
    starts.push(words.len() as u32);
    for at in patches {
        let index = words[at] as usize;
        words[at] = *starts.get(index).ok_or_else(|| ImageError(format!("branch target {index} out of range")))?;
    }
    Ok(words)
}

/// Report of [`verify_round_trip`].
#[derive(Debug, Default)]
pub struct RoundTrip {
    /// Procs compared.
    pub procs: usize,
    /// Procs whose re-linked words differ (proc table index, first differing word).
    pub mismatches: Vec<(u32, usize)>,
}

/// For every proc, re-link the image's instructions to `.dmb` words and compare with the original code.
pub fn verify_round_trip(loaded: &Loaded) -> Res<RoundTrip> {
    let mut report = RoundTrip::default();
    for (i, proc) in loaded.image.procs.iter().enumerate() {
        let dmb_index = loaded.layout.procs[i];
        let original = loaded
            .dmb
            .proc_code_words(dmb_index as usize)
            .ok_or_else(|| ImageError(format!("proc {dmb_index} has no code")))?;
        let linked = link_proc_words(&loaded.image, &loaded.layout, proc)?;
        report.procs += 1;
        if linked != original {
            let at = linked.iter().zip(original).position(|(a, b)| a != b).unwrap_or(linked.len().min(original.len()));
            report.mismatches.push((dmb_index, at));
        }
    }
    Ok(report)
}

/// Counts for `--stats`.
#[derive(Debug, Default)]
pub struct Stats {
    pub types: usize,
    pub procs: usize,
    pub instructions: usize,
    pub strings: usize,
    pub globals: usize,
    pub map_cells: u64,
    pub map_runs: usize,
    pub map_objects: usize,
    pub instances: usize,
    pub resources: usize,
}

/// Count an image's tables.
pub fn stats(image: &ProgramImage) -> Stats {
    let [x, y, z] = image.map.dimensions;
    Stats {
        types: image.types.len(),
        procs: image.procs.len(),
        instructions: image.instruction_count(),
        strings: image.strings.len(),
        globals: image.globals.len(),
        map_cells: u64::from(x) * u64::from(y) * u64::from(z),
        map_runs: image.map.runs.len(),
        map_objects: image.map.objects.len(),
        instances: image.instances.len(),
        resources: image.resources.len(),
    }
}

/// Count per opcode, sorted by count descending; names from the layout.
pub fn opcode_histogram(image: &ProgramImage, layout: &DmbLayout) -> Vec<(u32, &'static str, u64)> {
    let mut counts: BTreeMap<u32, u64> = BTreeMap::new();
    for p in &image.procs {
        for i in &p.code {
            *counts.entry(i.opcode).or_default() += 1;
        }
    }
    let mut rows: Vec<_> = counts
        .into_iter()
        .map(|(op, n)| (op, layout.opcode_names.get(&op).copied().unwrap_or("?"), n))
        .collect();
    rows.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    rows
}
