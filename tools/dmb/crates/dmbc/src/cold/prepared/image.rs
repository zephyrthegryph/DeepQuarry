//! The runtime's `ProgramImage` from the compiler's pre-link units: the second producer.
//!
//! Design and field-by-field sources: `runtime/docs/image.md`. The `.dmb` producer is
//! `rustydream_image::from_dmb`; `rustydream image-diff` proves the two agree.
//!
//! What this reads: the frozen units (`FrozenBatch.units/helpers/initializers`, whose code is
//! `SymbolicCode`: words plus relocation sites), the class projection and the symbol table. Nothing
//! here assigns table positions or writes a `.dmb`:
//!
//! * a relocation site is given a producer-local reference number (`SymbolicCode::link` with a
//!   closure of our own), the words are decoded by the same decoder `from_dmb` uses
//!   (`rustydream_image::decode`), and each number is resolved back to the symbol it stood for;
//! * the engine template (the compiler's own input, a `.dmb`-format blob) is converted with the
//!   `.dmb` reader once and the source program is added on top of it. Source references to engine
//!   procs and variables are found by the engine's fixed positions (`tables.index` of a key below the
//!   template's table length), which are template constants, not link assignments.
//!
//! What is not produced yet is listed in `PARTS_MISSING` and printed when the image is written.

use super::PreparedCold;
use crate::class_projection::{FieldRole, TypeValuePolicy};
use crate::initializer_policy::DefaultValue;
use crate::lowering::{Namespace, UnitIdentity};
use byond_dmb::dmb::Dmb;
use dm_codegen_byond::procedure_abi::{ArgumentSource, Category};
use dm_ir::{SemanticValue, SymRef, SymbolId};
use dm_link::{InitializerIdentity, Key, SourceBindingAccess};
use rustydream_image::decode::{self, Resolver};
use rustydream_image::from_dmb::{from_dmb_model, ImageError};
use rustydream_image::{
    Const, GlobalDef, GlobalId, Instance, InstId, LocalDef, ParamDef, ProcDef, ProcId, ProcOwner, ProgramImage,
    ResId, ResourceDef, StrId, StringInterner, TypeDef, TypeId,
};
use std::collections::{BTreeMap, HashMap};

/// What `from_units` does not produce yet (each is a diff category the gate reports).
pub const PARTS_MISSING: &[&str] = &[
    "type header fields (name, desc, icon, flags, dir, layer, transform, maptext, interface) of source overrides",
    "type var declarations, defaults and builtin overrides, mob rows",
    "world: the client script and the savefile version of the source",
    "resources (ids, kinds, paths), map grid and objects, map and modified-type instances",
    "header: flags the output stage sets (map, resources) and compat requirements those add",
];

enum Target {
    Sym(SymRef),
    Text(Vec<u8>),
}

struct Build<'a> {
    image: ProgramImage,
    strings: StringInterner,
    targets: Vec<Target>,
    sym_ids: HashMap<SymRef, u32>,
    text_ids: HashMap<Vec<u8>, u32>,
    type_by_path: HashMap<Vec<u8>, TypeId>,
    proc_by_key: BTreeMap<Key, ProcId>,
    tmpl_proc: Vec<Option<ProcId>>,
    tmpl_global: HashMap<u32, GlobalId>,
    engine_procs: u32,
    engine_vars: u32,
    global_by_key: BTreeMap<Key, GlobalId>,
    resource_by_hash: HashMap<u128, ResId>,
    instance_by_alias: HashMap<SymbolId, InstId>,
    shared_fields: HashMap<(SymbolId, SymbolId), (u32, DefaultValue)>,
    statics: HashMap<dm_ir::ProcedureStaticIdentity, (u32, DefaultValue)>,
    tables: &'a dm_link::LinkTables,
    symbols: &'a dm_ir::SymbolTable,
    values: &'a dyn TypeValuePolicy,
    counters: BTreeMap<&'static str, usize>,
}

fn err<T>(message: impl Into<String>) -> Result<T, ImageError> {
    Err(ImageError(message.into()))
}

fn reference_key(
    reference: SymRef,
    slots: &BTreeMap<SymbolId, (SymbolId, SymbolId)>,
) -> Option<Key> {
    Some(match reference {
        SymRef::ProcedureStatic(identity) => Key::ProcedureStatic(identity),
        SymRef::String(id) => Key::String(id),
        SymRef::Type(id) => Key::Type(id),
        SymRef::Proc { owner, name, occurrence } => Key::Proc { owner, name, occurrence },
        SymRef::Verb { owner, name, occurrence } => Key::Verb { owner, name, occurrence },
        SymRef::ArgumentSource { owner, name, verb, occurrence, argument } => {
            Key::ArgumentSource { owner, name, verb, occurrence, argument }
        }
        SymRef::Var { owner, name } => Key::Variable { owner, name },
        SymRef::VariableSlot(symbol) => {
            let &(owner, name) = slots.get(&symbol)?;
            Key::Variable { owner, name }
        }
        SymRef::BuiltinGlobalVars => Key::BuiltinGlobalVars,
        SymRef::Instance(id) => Key::Instance(id),
        SymRef::ConstantList(hash) => Key::List(hash),
        SymRef::Resource(hash) => Key::Resource(hash),
        SymRef::SourceFile(_) | SymRef::SourceLine(_) | SymRef::LineDelta(_) => return None,
    })
}

impl<'a> Build<'a> {
    fn text_of(&self, id: SymbolId) -> Result<Vec<u8>, ImageError> {
        if let Some(bytes) = self.tables.content(Key::String(id)) {
            return Ok(bytes.to_vec());
        }
        match self.symbols.text(id) {
            Some(text) => Ok(text.as_bytes().to_vec()),
            None => err(format!("symbol {id:?} has no spelling")),
        }
    }

    fn intern_symbol(&mut self, id: SymbolId) -> Result<StrId, ImageError> {
        let bytes = self.text_of(id)?;
        Ok(self.strings.intern(&bytes))
    }

    /// The next reference number. Numbers start at 1 (payload 0 means "no class" to the decoder) and
    /// skip the variable-modifier words (0xffcd..=0xfff1), which the decoder would read as modifiers
    /// where a field operand is expected; the skipped numbers are never referenced.
    fn issue(&mut self, target: Target) -> u32 {
        while (0xffc0..=0xfff8).contains(&(self.targets.len() as u32 + 1)) {
            self.targets.push(Target::Text(Vec::new()));
        }
        self.targets.push(target);
        self.targets.len() as u32
    }

    fn reference_number(&mut self, reference: SymRef) -> u32 {
        if let Some(&n) = self.sym_ids.get(&reference) {
            return n;
        }
        let n = self.issue(Target::Sym(reference));
        self.sym_ids.insert(reference, n);
        n
    }

    fn text_number(&mut self, bytes: Vec<u8>) -> u32 {
        if let Some(&n) = self.text_ids.get(&bytes) {
            return n;
        }
        let n = self.issue(Target::Text(bytes.clone()));
        self.text_ids.insert(bytes, n);
        n
    }

    fn target(&self, id: u32, what: &str) -> Result<&Target, ImageError> {
        match (id as usize).checked_sub(1).and_then(|i| self.targets.get(i)) {
            Some(t) => Ok(t),
            None => err(format!("{what}: reference number {id:#x} was never issued")),
        }
    }

    fn note(&mut self, what: &'static str) {
        *self.counters.entry(what).or_default() += 1;
    }

    fn type_by_symbol(&self, symbol: SymbolId, what: &str) -> Result<TypeId, ImageError> {
        let path = self.text_of(symbol)?;
        match self.type_by_path.get(&path) {
            Some(&t) => Ok(t),
            None => err(format!("{what}: type {} is neither in the engine template nor in the source", String::from_utf8_lossy(&path))),
        }
    }

    fn proc_by_key(&self, key: Key, what: &str) -> Result<ProcId, ImageError> {
        if let Some(&p) = self.proc_by_key.get(&key) {
            return Ok(p);
        }
        if let Some(index) = self.tables.index(key) {
            if index < self.engine_procs {
                if let Some(Some(p)) = self.tmpl_proc.get(index as usize) {
                    return Ok(*p);
                }
            }
        }
        err(format!("{what}: no procedure for {key:?}"))
    }

    fn resource_by_hash(&mut self, hash: u128, path: Option<SymbolId>) -> ResId {
        if let Some(&r) = self.resource_by_hash.get(&hash) {
            return r;
        }
        // Resource ids and kinds come from the resource inventory; that part is not produced yet.
        self.note("resource ids not produced (placeholder id = low 32 bits of the content hash)");
        let id = ResId(self.image.resources.len() as u32);
        let path = path.and_then(|p| self.intern_symbol(p).ok());
        self.image.resources.push(ResourceDef { id: hash as u32, kind: 0, path });
        self.resource_by_hash.insert(hash, id);
        id
    }

    fn global_for(&mut self, key: Key, what: &str) -> Result<GlobalId, ImageError> {
        if let Some(&g) = self.global_by_key.get(&key) {
            return Ok(g);
        }
        if let Some(index) = self.tables.index(key) {
            if index < self.engine_vars {
                if let Some(&g) = self.tmpl_global.get(&index) {
                    self.global_by_key.insert(key, g);
                    return Ok(g);
                }
            }
        }
        let (name, flags, default) = match key {
            Key::BuiltinGlobalVars => (self.strings.intern(b"vars"), 0, Const::GlobalVars(0)),
            Key::Variable { owner, name } => {
                let n = self.intern_symbol(name)?;
                match self.shared_fields.get(&(owner, name)).cloned() {
                    Some((flags, value)) => {
                        let default = self.default_const(&value)?;
                        (n, flags, default)
                    }
                    None => {
                        self.note("global without a declaration in the class projection");
                        (n, 0, Const::Null)
                    }
                }
            }
            Key::ProcedureStatic(identity) => {
                let n = self.intern_symbol(identity.name)?;
                let found = self
                    .values_for_static(identity)
                    .map(|(flags, value)| (flags, value));
                match found {
                    Some((flags, value)) => {
                        let default = self.default_const(&value)?;
                        (n, flags, default)
                    }
                    None => {
                        self.note("procedure static without a declaration in the class projection");
                        (n, 1, Const::Null)
                    }
                }
            }
            other => return err(format!("{what}: {other:?} is not a variable")),
        };
        let id = GlobalId(self.image.globals.len() as u32);
        self.image.globals.push(GlobalDef { name, flags, default });
        self.global_by_key.insert(key, id);
        Ok(id)
    }

    fn values_for_static(&self, identity: dm_ir::ProcedureStaticIdentity) -> Option<(u32, DefaultValue)> {
        self.statics.get(&identity).cloned()
    }

    fn default_const(&mut self, value: &DefaultValue) -> Result<Const, ImageError> {
        let value = match value {
            DefaultValue::Transform(_) => return err("transform default outside an intrinsic transform"),
            DefaultValue::InitializerExpression { token, .. } => return Ok(Const::Hidden(*token)),
            DefaultValue::Scalar(value) => value,
        };
        Ok(match value {
            SemanticValue::Null => Const::Null,
            SemanticValue::NumberBits(bits) => Const::Number(*bits),
            SemanticValue::Text(bytes) => Const::Str(self.strings.intern(bytes)),
            SemanticValue::Type(path) => {
                let tag = self.values.tag(*path).map_err(|e| ImageError(format!("type tag: {e:?}")))?;
                if let Some(primitive) = dm_codegen_byond::NativePrimitiveType::from_symbol(*path) {
                    Const::Primitive(primitive.tag())
                } else {
                    Const::Type { tag, ty: self.type_by_symbol(*path, "default value")? }
                }
            }
            SemanticValue::Resource(path) => {
                let key = self.values.resource_key(*path).map_err(|e| ImageError(format!("resource key: {e:?}")))?;
                let Key::Resource(hash) = key else { return err("resource key is not a resource") };
                Const::Resource(self.resource_by_hash(hash, Some(*path)))
            }
            SemanticValue::Procedure(identity) => {
                let key = if identity.verb {
                    Key::Verb { owner: identity.owner, name: identity.name, occurrence: identity.occurrence }
                } else {
                    Key::Proc { owner: identity.owner, name: identity.name, occurrence: identity.occurrence }
                };
                Const::Proc(self.proc_by_key(key, "default procedure value")?)
            }
            SemanticValue::ModifiedInstance(instance) => {
                Const::Instance(self.instance_for(SymbolId::of(&instance.alias())))
            }
            SemanticValue::List(_) => Const::Hidden(0),
        })
    }

    fn instance_for(&mut self, alias: SymbolId) -> InstId {
        if let Some(&i) = self.instance_by_alias.get(&alias) {
            return i;
        }
        self.note("modified-type instances not produced (placeholder rows)");
        let id = InstId(self.image.instances.len() as u32);
        self.image.instances.push(Instance { kind: 0, ty: TypeId(0), init: None });
        self.instance_by_alias.insert(alias, id);
        id
    }
}

impl Resolver for Build<'_> {
    fn s(&mut self, id: u32, what: &str) -> Result<StrId, ImageError> {
        match self.target(id, what)? {
            Target::Text(bytes) => {
                let bytes = bytes.clone();
                Ok(self.strings.intern(&bytes))
            }
            Target::Sym(SymRef::String(symbol)) => {
                let symbol = *symbol;
                self.intern_symbol(symbol)
            }
            Target::Sym(other) => err(format!("{what}: {other:?} used as a string")),
        }
    }
    fn ty(&mut self, id: u32, what: &str) -> Result<TypeId, ImageError> {
        match self.target(id, what)? {
            Target::Sym(SymRef::Type(symbol)) => {
                let symbol = *symbol;
                self.type_by_symbol(symbol, what)
            }
            _ => err(format!("{what}: reference {id:#x} is not a type")),
        }
    }
    fn mob_ty(&mut self, id: u32, what: &str) -> Result<TypeId, ImageError> {
        self.ty(id, what)
    }
    fn res(&mut self, id: u32, what: &str) -> Result<ResId, ImageError> {
        match self.target(id, what)? {
            Target::Sym(SymRef::Resource(hash)) => {
                let hash = *hash;
                Ok(self.resource_by_hash(hash, None))
            }
            _ => err(format!("{what}: reference {id:#x} is not a resource")),
        }
    }
    fn proc(&mut self, id: u32, what: &str) -> Result<ProcId, ImageError> {
        match self.target(id, what)? {
            Target::Sym(r @ (SymRef::Proc { .. } | SymRef::Verb { .. } | SymRef::ArgumentSource { .. })) => {
                let key = reference_key(*r, self.tables.slots());
                match key {
                    Some(key) => self.proc_by_key(key, what),
                    None => err(format!("{what}: no key for {r:?}")),
                }
            }
            _ => err(format!("{what}: reference {id:#x} is not a procedure")),
        }
    }
    fn inst(&mut self, id: u32, what: &str) -> Result<InstId, ImageError> {
        match self.target(id, what)? {
            Target::Sym(SymRef::Instance(alias)) => {
                let alias = *alias;
                Ok(self.instance_for(alias))
            }
            _ => err(format!("{what}: reference {id:#x} is not an instance")),
        }
    }
    fn global(&mut self, id: u32, what: &str) -> Result<GlobalId, ImageError> {
        match self.target(id, what)? {
            Target::Sym(r @ (SymRef::Var { .. } | SymRef::VariableSlot(_) | SymRef::BuiltinGlobalVars | SymRef::ProcedureStatic(_))) => {
                let key = reference_key(*r, self.tables.slots());
                match key {
                    Some(key) => self.global_for(key, what),
                    None => err(format!("{what}: no key for {r:?}")),
                }
            }
            _ => err(format!("{what}: reference {id:#x} is not a variable")),
        }
    }
}

impl PreparedCold {
    /// The program image of this compile, from the pre-link units. `engine` is the engine template
    /// the compile used. Returns the image and the list of parts not produced yet.
    pub fn to_image(
        &self,
        engine: &[u8],
        values: &dyn TypeValuePolicy,
    ) -> Result<(ProgramImage, Vec<String>), ImageError> {
        let dmb = Dmb::from_bytes(engine).map_err(|e| ImageError(format!("engine template: {e}")))?;
        let (mut base, layout) = from_dmb_model(&dmb)?;
        let engine_procs = dmb.procs.len() as u32;
        let engine_vars = dmb.variables.len() as u32;

        let mut tmpl_proc = vec![None; dmb.procs.len()];
        for (id, &index) in layout.procs.iter().enumerate() {
            tmpl_proc[index as usize] = Some(ProcId(id as u32));
        }
        let tmpl_global: HashMap<u32, GlobalId> =
            layout.globals.iter().enumerate().map(|(g, &var)| (var, GlobalId(g as u32))).collect();
        let mut type_by_path = HashMap::new();
        for (i, t) in base.types.iter().enumerate() {
            type_by_path.entry(base.string(t.path).to_vec()).or_insert(TypeId(i as u32));
        }
        let strings = StringInterner::from_strings(std::mem::take(&mut base.strings));

        let projection = &self.projection;
        let mut shared_fields = HashMap::new();
        for field in projection.fields.iter() {
            if field.shared && field.role == FieldRole::Declaration {
                shared_fields
                    .entry((field.declaring_owner, field.name))
                    .or_insert((field.wire_flags.unwrap_or(0) & 3, field.value.clone()));
            }
        }
        let mut statics = HashMap::new();
        for s in projection.procedure_statics.iter() {
            statics.insert(s.identity, (s.wire_flags & 3, s.value.clone()));
        }

        let mut b = Build {
            image: base,
            strings,
            targets: Vec::new(),
            sym_ids: HashMap::new(),
            text_ids: HashMap::new(),
            type_by_path,
            proc_by_key: BTreeMap::new(),
            tmpl_proc,
            tmpl_global,
            engine_procs,
            engine_vars,
            global_by_key: BTreeMap::new(),
            resource_by_hash: HashMap::new(),
            instance_by_alias: HashMap::new(),
            shared_fields,
            statics,
            tables: &self.frozen.tables,
            symbols: self.symbols.as_ref(),
            values,
            counters: BTreeMap::new(),
        };

        // Source types: those the engine template lacks are new rows.
        for t in projection.types.iter() {
            if t.path == SymbolId::of("/") {
                continue; // the global scope has no class row
            }
            let path = b.text_of(t.path)?;
            if b.type_by_path.contains_key(&path) {
                continue;
            }
            let path_id = b.strings.intern(&path);
            let id = TypeId(b.image.types.len() as u32);
            b.image.types.push(TypeDef { path: path_id, parent: None, ..TypeDef::default() });
            b.type_by_path.insert(path, id);
        }
        // Parents resolve after every row exists: a source type may precede its parent.
        for t in projection.types.iter() {
            if t.path == SymbolId::of("/") {
                continue;
            }
            let Some(p) = t.parent else { continue };
            if p == SymbolId::of("/") {
                continue; // the global scope is not a class, so a root type has no parent row
            }
            let path = b.text_of(t.path)?;
            let id = b.type_by_symbol(t.path, "type")?;
            if b.image.types[id.0 as usize].parent.is_some() || b.image.types[id.0 as usize].path != b.strings.intern(&path) {
                continue;
            }
            let parent = b.type_by_symbol(p, "type parent")?;
            b.image.types[id.0 as usize].parent = Some(parent);
        }

        // Procs: allocate every row first so code can name any of them.
        let batch = &self.frozen;
        let mut unit_ids = Vec::with_capacity(batch.units.len());
        for unit in &batch.units {
            let id = ProcId(b.image.procs.len() as u32);
            b.image.procs.push(empty_proc());
            b.proc_by_key.insert(crate::symbolic::unit_key(unit.lowered.identity), id);
            unit_ids.push(id);
        }
        let mut helper_ids = Vec::with_capacity(batch.helpers.len());
        for helper in &batch.helpers {
            let id = ProcId(b.image.procs.len() as u32);
            b.image.procs.push(empty_proc());
            b.proc_by_key.insert(crate::symbolic::helper_key(helper.owner, helper.argument), id);
            helper_ids.push(id);
        }
        let mut init_ids = Vec::with_capacity(batch.initializers.len());
        for init in &batch.initializers {
            let id = ProcId(b.image.procs.len() as u32);
            b.image.procs.push(empty_proc());
            b.proc_by_key.insert(Key::Initializer(init.identity), id);
            init_ids.push(id);
        }

        let strip = self.frozen.tables.strips_debug_ops();
        for (unit, &id) in batch.units.iter().zip(&unit_ids) {
            let def = b.unit_proc(unit, projection, strip)?;
            b.image.procs[id.index()] = def;
        }
        for (helper, &id) in batch.helpers.iter().zip(&helper_ids) {
            let def = b.helper_proc(helper, batch, strip)?;
            b.image.procs[id.index()] = def;
        }
        for (init, &id) in batch.initializers.iter().zip(&init_ids) {
            let def = b.initializer_proc(init, strip)?;
            b.image.procs[id.index()] = def;
        }

        // Source parameters that name a helper.
        for (unit, &id) in batch.units.iter().zip(&unit_ids) {
            if let Some(abi) = unit.lowered.abi.as_ref() {
                for (n, source) in abi.argument_sources.iter().enumerate() {
                    if let ArgumentSource::Helper { argument } = source {
                        let key = crate::symbolic::helper_key(unit.lowered.identity, *argument as u32);
                        let helper = b.proc_by_key(key, "argument source")?;
                        b.image.procs[id.index()].params[n].source_proc = Some(helper);
                    }
                }
            }
        }

        // Class and world proc/verb lists: the source's, then the engine's own.
        let mut lists: BTreeMap<(SymbolId, bool), Vec<ProcId>> = BTreeMap::new();
        for &key in projection.procedure_membership.iter() {
            let (owner, verb) = match key {
                Key::Proc { owner, .. } => (owner, false),
                Key::Verb { owner, .. } => (owner, true),
                _ => return err("a non-method key in the procedure membership order"),
            };
            if owner != SymbolId::of("/") {
                let p = b.proc_by_key(key, "procedure membership")?;
                lists.entry((owner, verb)).or_default().push(p);
            }
        }
        for ((owner, verb), mut entries) in lists {
            if owner == SymbolId::of("/world") {
                let old = std::mem::take(&mut b.image.world.global_procs);
                entries.extend(old);
                for &p in &entries {
                    if b.image.procs[p.index()].owner == ProcOwner::Generated {
                        b.image.procs[p.index()].owner = ProcOwner::Global;
                    }
                }
                b.image.world.global_procs = entries;
            } else {
                let t = b.type_by_symbol(owner, "procedure membership")?;
                for &p in &entries {
                    if b.image.procs[p.index()].owner == ProcOwner::Generated {
                        b.image.procs[p.index()].owner = ProcOwner::Type(t);
                        b.image.procs[p.index()].is_verb = verb;
                    }
                }
                let slot = if verb { &mut b.image.types[t.index()].verbs } else { &mut b.image.types[t.index()].procs };
                let old = std::mem::take(slot);
                entries.extend(old);
                *slot = entries;
            }
        }

        // Initializers that hang off a type or the world.
        for (init, &id) in batch.initializers.iter().zip(&init_ids) {
            match init.identity {
                InitializerIdentity::Global => b.image.world.global_init = Some(id),
                InitializerIdentity::Class(owner) => {
                    let t = b.type_by_symbol(owner, "class initializer")?;
                    b.image.types[t.index()].initializer = Some(id);
                }
                InitializerIdentity::Map { .. } | InitializerIdentity::Modified(_) => {}
            }
        }

        b.world_and_header(self, batch, strip)?;

        let mut image = b.image;
        image.strings = b.strings.finish();
        let mut missing: Vec<String> = PARTS_MISSING.iter().map(|s| s.to_string()).collect();
        for (what, n) in b.counters {
            missing.push(format!("{what}: {n}"));
        }
        Ok((image, missing))
    }
}

fn empty_proc() -> ProcDef {
    ProcDef {
        owner: ProcOwner::Generated,
        is_verb: false,
        path: None,
        name: None,
        desc: None,
        category: None,
        src_kind: 0,
        src_param: 255,
        flags_compact: 4,
        flags_extended: None,
        params: Vec::new(),
        locals: Vec::new(),
        source: None,
        code: Vec::new(),
    }
}

impl Build<'_> {
    /// Words of one frozen procedure with every relocation numbered by this producer, decoded.
    fn decode(
        &mut self,
        code: &dm_ir::SymbolicCode,
        origins: &dyn SourceBindingAccess,
        strip: bool,
        what: &str,
    ) -> Result<(Vec<rustydream_image::Insn>, Option<rustydream_image::SourceLoc>), ImageError> {
        let mut failure = None;
        let mut words = code
            .link(|reference| match reference {
                SymRef::LineDelta(delta) => origins.first_line().checked_add(delta),
                SymRef::SourceLine(origin) => origins.line(origin),
                SymRef::SourceFile(origin) => {
                    let Some(symbol) = origins.file(origin) else {
                        failure = Some(format!("{what}: no file for origin {origin}"));
                        return None;
                    };
                    match self.text_of(symbol) {
                        Ok(bytes) => Some(self.text_number(bytes)),
                        Err(e) => {
                            failure = Some(e.0);
                            None
                        }
                    }
                }
                other => Some(self.reference_number(other)),
            })
            .map_err(|e| ImageError(format!("{what}: {e:?}")))?;
        if let Some(message) = failure {
            return err(message);
        }
        // The `.dmb` writer binds a client path to payload 0 (the client is not a class row).
        for site in code.relocations() {
            if let dm_ir::RelocationEncoding::PackedValue24 { tag: 59 } = site.encoding {
                words[site.offset as usize] = 59;
                words[site.offset as usize + 1] = 0;
            }
            if matches!(site.reference, SymRef::BuiltinGlobalVars) {
                if let dm_ir::RelocationEncoding::PackedValue24 { tag } = site.encoding {
                    words[site.offset as usize] = u32::from(tag);
                    words[site.offset as usize + 1] = 0;
                }
            }
        }
        if strip {
            crate::symbolic::debug_strip::strip_debug_ops(&mut words).map_err(|e| ImageError(format!("{what}: {e}")))?;
        }
        let result = decode::decode_code(self, &words, what);
        if result.is_err() {
            // Tracing for a decode failure: the head of the words and the relocation sites the link filled.
            let head: Vec<String> = words.iter().take(48).map(|w| format!("{w:#x}")).collect();
            let sites: Vec<String> = code
                .relocations()
                .take(16)
                .map(|site| format!("{}:{:?}:{:?}", site.offset, site.encoding, site.reference))
                .collect();
            eprintln!("image decode failure in {what}: words {} = [{}]; relocations [{}]", words.len(), head.join(" "), sites.join(", "));
        }
        result
    }

    fn label(&self, identity: UnitIdentity) -> String {
        format!(
            "{}/{:?}/{} #{}",
            self.symbols.text(identity.owner).unwrap_or("?"),
            identity.namespace,
            self.symbols.text(identity.name).unwrap_or("?"),
            identity.occurrence
        )
    }

    fn unit_proc(
        &mut self,
        unit: &crate::symbolic::FrozenUnit,
        projection: &crate::class_projection::ClassProjection,
        strip: bool,
    ) -> Result<ProcDef, ImageError> {
        let identity = unit.lowered.identity;
        let what = self.label(identity);
        let abi = unit.lowered.abi.as_ref().ok_or_else(|| ImageError(format!("{what}: ABI not authoritative")))?;
        let frame = &unit.lowered.frame;
        let declared = projection
            .procedure_declarations
            .get(&crate::symbolic::unit_key(identity))
            .copied()
            .ok_or_else(|| ImageError(format!("{what}: no declaration provenance")))?;
        let path = unit.metadata_recipe.path(self.symbols, declared).map_err(|e| ImageError(format!("{what}: {e:?}")))?;
        let default_display =
            unit.metadata_recipe.display(self.symbols).map_err(|e| ImageError(format!("{what}: {e:?}")))?;
        let display = abi.layout.display_name.as_deref().unwrap_or(default_display.as_bytes());
        let (flags, extended) = abi.layout.encoded_flags();

        let mut params = Vec::new();
        for (n, name) in frame.argument_names.iter().enumerate() {
            let source = abi.argument_sources.get(n).ok_or_else(|| ImageError(format!("{what}: argument source missing")))?;
            let value_source = match source {
                ArgumentSource::Builtin { kind, parameter } => u32::from(*kind) | (u32::from(*parameter) << 8),
                ArgumentSource::Helper { .. } => 0x40,
            };
            params.push(ParamDef {
                name: self.strings.intern(name.as_bytes()),
                default: Const::Null,
                type_flags: frame.argument_type_flags[n],
                value_source,
                source_proc: None,
            });
        }
        let locals = frame
            .local_names
            .iter()
            .map(|name| LocalDef { name: self.strings.intern(name.as_bytes()), default: Const::Null })
            .collect();
        let (code, source) = self.decode(unit.frozen.code(), &unit.lowered.debug_origins, strip, &what)?;
        Ok(ProcDef {
            owner: ProcOwner::Generated,
            is_verb: identity.namespace == Namespace::Verb,
            path: Some(self.strings.intern(path.as_bytes())),
            name: Some(self.strings.intern(display)),
            desc: abi.layout.description.as_deref().map(|d| self.strings.intern(d)),
            category: match &abi.layout.category {
                Category::Text(value) => Some(self.strings.intern(value)),
                Category::Default | Category::Null => None,
            },
            src_kind: abi.layout.source_kind,
            src_param: abi.layout.source_parameter,
            flags_compact: flags,
            flags_extended: extended,
            params,
            locals,
            source: if strip { None } else { source },
            code,
        })
    }

    fn helper_proc(
        &mut self,
        helper: &crate::symbolic::FrozenHelper,
        batch: &crate::symbolic::FrozenBatch,
        strip: bool,
    ) -> Result<ProcDef, ImageError> {
        let what = format!("argument source {} #{}", self.label(helper.owner), helper.argument);
        let owner = batch
            .units
            .iter()
            .find(|u| u.lowered.identity == helper.owner)
            .ok_or_else(|| ImageError(format!("{what}: owning procedure is absent")))?;
        let argument = helper.argument as usize;
        let count = argument.max(helper.frozen.referenced_argument_prefix() as usize);
        let names = &owner.lowered.frame.argument_names;
        if count > names.len() {
            return err(format!("{what}: parameter prefix {count} exceeds the owner's {} parameters", names.len()));
        }
        let params = names[..count]
            .iter()
            .map(|name| ParamDef {
                name: self.strings.intern(name.as_bytes()),
                default: Const::Null,
                type_flags: 0,
                value_source: 0,
                source_proc: None,
            })
            .collect();
        let locals = helper
            .local_names
            .iter()
            .map(|name| LocalDef { name: self.strings.intern(name.as_bytes()), default: Const::Null })
            .collect();
        let (code, source) = self.decode(helper.frozen.code(), &helper.debug_origins, strip, &what)?;
        let mut def = empty_proc();
        def.params = params;
        def.locals = locals;
        def.code = code;
        def.source = if strip { None } else { source };
        Ok(def)
    }

    fn initializer_proc(&mut self, init: &crate::symbolic::FrozenInitializer, strip: bool) -> Result<ProcDef, ImageError> {
        let what = format!("initializer {:?}", init.identity);
        let locals = init
            .local_names
            .iter()
            .map(|name| LocalDef { name: self.strings.intern(name.as_bytes()), default: Const::Null })
            .collect();
        let (code, source) = self.decode(init.frozen.code(), &init.debug_origins, strip, &what)?;
        let mut def = empty_proc();
        def.locals = locals;
        def.code = code;
        def.source = if strip { None } else { source };
        Ok(def)
    }
}

impl Build<'_> {
    /// The world directives of the source (`world_projection`, applied by `world_writer` in the
    /// `.dmb` path), and the header flags and compatibility line the composer derives.
    fn world_and_header(
        &mut self,
        prepared: &PreparedCold,
        batch: &crate::symbolic::FrozenBatch,
        strip: bool,
    ) -> Result<(), ImageError> {
        use crate::world_projection::{DefaultKind, Directive, TextField};
        let projection = &prepared.projection;
        let world = SymbolId::of("/world");
        let mut named = Vec::new();
        for field in projection.fields.iter().filter(|f| f.owner == world && f.intrinsic) {
            let DefaultValue::Scalar(value) = &field.value else {
                return err("world intrinsic constructor default unsupported");
            };
            let name = self.symbols.text(field.name).ok_or_else(|| ImageError("world field spelling missing".into()))?;
            named.push((name, value));
        }
        let mut directives = crate::world_projection::project(named).map_err(|e| ImageError(format!("world policy {e:?}")))?;
        let has_name = directives.iter().any(|d| matches!(d, Directive::Text { field: TextField::Name, .. }));
        if !has_name {
            if let Some(name) = self.values.world_name_default() {
                directives.insert(0, Directive::Text { field: TextField::Name, bytes: Some(name) });
            }
        }
        let mut flags_set = 0u32;
        let mut flags_clear = 0u32;
        let mut compat = dm_ir::header_compat::HeaderCompat::default();
        for directive in directives {
            match directive {
                Directive::Text { field, bytes } => {
                    let id = bytes.map(|b| self.strings.intern(&b));
                    match field {
                        TextField::Name => self.image.world.name = id,
                        TextField::Status => self.image.world.server_name = id,
                        TextField::Hub => self.image.world.hub = id,
                        TextField::HubPassword => self.image.world.hub_password = id,
                    }
                }
                Directive::DefaultType { kind, path } => {
                    let ty = match path {
                        Some(p) => Some(self.type_by_symbol(p, "world default")?),
                        None => None,
                    };
                    match kind {
                        DefaultKind::Mob => self.image.world.default_mob = ty,
                        DefaultKind::Turf => self.image.world.default_turf = ty,
                        DefaultKind::Area => self.image.world.default_area = ty,
                    }
                }
                Directive::Dimension { axis, value } => {
                    *self.image.map.dimensions.get_mut(axis).ok_or_else(|| ImageError("invalid world axis".into()))? = value;
                }
                Directive::View(value) => {
                    self.image.world.view_dimensions = value;
                    flags_clear |= 0x200;
                    flags_set &= !0x200;
                }
                Directive::TickMilliseconds(v) => self.image.world.tick_lag_ms = v,
                Directive::Version(v) => self.image.world.version = v,
                Directive::CacheLifespan(v) => self.image.world.cache_lifespan = v,
                Directive::IconSize(v) => {
                    self.image.world.icon_dimensions_format[0] = v;
                    self.image.world.icon_dimensions_format[1] = v;
                    if self.image.world.savefile_byond_version == 0 {
                        compat.note(514, 507);
                    }
                }
                Directive::MapFormat(v) => {
                    self.image.world.icon_dimensions_format[2] = v;
                    if self.image.world.savefile_byond_version == 0 {
                        compat.note(514, 507);
                    }
                }
                Directive::Flag { mask, enabled } => {
                    if enabled {
                        flags_set |= mask;
                        flags_clear &= !mask;
                    } else {
                        flags_clear |= mask;
                        flags_set &= !mask;
                    }
                }
            }
        }
        // Header flags the composer derives from the procedure images.
        let mut source_features = projection.source_features;
        let (mut external, mut debug) = (false, false);
        let mut note = |features: crate::symbolic::BytecodeFeatures| {
            let features = features.composed_under(&batch.tables);
            external |= features.external;
            debug |= features.debug;
            compat.union(features.compat);
            source_features.union(features.source_features);
        };
        for unit in &batch.units {
            note(unit.bytecode_features());
        }
        for helper in &batch.helpers {
            note(helper.bytecode_features());
        }
        for init in &batch.initializers {
            note(init.bytecode_features());
        }
        let _ = strip;
        let mut flags = self.image.header.flags;
        flags |= flags_set;
        flags &= !flags_clear;
        if source_features.world_cpu {
            flags |= 1;
        }
        if source_features.native_graphics {
            flags &= !0x40;
        }
        if external {
            flags |= 0x2000_0000;
        }
        if debug {
            flags |= 0x0002_0000;
        }
        self.image.header.flags = flags;
        if let Some(mut current) = dm_ir::header_compat::HeaderCompat::parse(&self.image.header.compatibility_line) {
            current.union(compat);
            self.image.header.compatibility_line = current.line();
        }
        Ok(())
    }
}
