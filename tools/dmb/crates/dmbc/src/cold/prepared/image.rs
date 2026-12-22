//! The runtime's `ProgramImage` from the compiler's pre-link units: the second producer.
//!
//! Design and field-by-field sources: `runtime/docs/image.md`. The `.dmb` producer is
//! `rustydream_image::from_dmb`; `rustydream image-diff` proves the two agree.
//!
//! The table producer still uses the compatibility composer's model-only mode.
//! Native bundles use native_program to compile symbolic pages on demand.
//! The standalone image oracle instead numbers symbols globally and decodes
//! every body, independently of native page reuse and publication.
//!
//! The header flags and the compatibility line the composer derives from the linked code come from each
//! unit's `BytecodeFeatures` instead.

use super::PreparedCold;
use crate::class_projection::TypeValuePolicy;
use crate::composition::NonTextOutputStage;
use crate::lowering::UnitIdentity;
use dm_ir::{SymRef, SymbolId};
use dm_link::{Key, SourceBindingAccess};
use rustydream_image::decode::{self, Resolver};
use rustydream_image::from_dmb::{from_dmb_model_open, ImageError, OpenImage};
use rustydream_image::{GlobalId, InstId, Insn, ProcId, ProgramImage, ResId, SourceLoc, StrId, TypeId};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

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

/// One body of symbolic code.
#[derive(Clone, Copy)]
enum Job<'a> {
    Unit(&'a crate::symbolic::FrozenUnit),
    Helper(&'a crate::symbolic::FrozenHelper),
    Initializer(&'a crate::symbolic::FrozenInitializer),
}

impl Job<'_> {
    fn code(&self) -> &dm_ir::SymbolicCode {
        match self {
            Job::Unit(unit) => unit.frozen.code(),
            Job::Helper(helper) => helper.frozen.code(),
            Job::Initializer(init) => init.frozen.code(),
        }
    }
    fn origins(&self) -> &(dyn SourceBindingAccess + Sync) {
        match self {
            Job::Unit(unit) => &unit.lowered.debug_origins,
            Job::Helper(helper) => &helper.debug_origins,
            Job::Initializer(init) => &init.debug_origins,
        }
    }
    fn key(&self) -> Key {
        match self {
            Job::Unit(unit) => crate::symbolic::unit_key(unit.lowered.identity),
            Job::Helper(helper) => crate::symbolic::helper_key(helper.owner, helper.argument),
            Job::Initializer(init) => Key::Initializer(init.identity),
        }
    }
}

/// What one range of bodies asks the numbering for (pass 1).
#[derive(Default)]
struct Mentions {
    /// Distinct symbols in first-mention order.
    refs: Vec<SymRef>,
    /// Distinct source file names in first-mention order.
    files: Vec<SymbolId>,
    /// The builtin `vars` global is read as a variable somewhere (not only as a value constant).
    builtin_vars_as_variable: bool,
}

/// A reference number's meaning, decided once (pass 2).
#[derive(Clone, serde::Serialize)]
enum Resolved {
    /// A number nothing refers to (skipped so no word looks like a variable modifier).
    Filler,
    Str(StrId),
    Type(TypeId),
    Res(ResId),
    Proc(ProcId),
    Inst(InstId),
    Global(GlobalId),
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Target {
    Sym(SymRef),
    File(SymbolId),
    Filler,
}

#[derive(Default)]
struct Numbering {
    targets: Vec<Target>,
    by_sym: HashMap<SymRef, u32>,
    by_file: HashMap<SymbolId, u32>,
}

impl Numbering {
    /// The next reference number. Numbers start at 1 (payload 0 means "no class" to the decoder) and
    /// skip the variable-modifier words (0xffcd..=0xfff1), which the decoder would read as modifiers
    /// where a field operand is expected; the skipped numbers are never referenced.
    fn issue(&mut self, target: Target) -> u32 {
        while (0xffc0..=0xfff8).contains(&(self.targets.len() as u32 + 1)) {
            self.targets.push(Target::Filler);
        }
        self.targets.push(target);
        self.targets.len() as u32
    }
    fn sym(&mut self, reference: SymRef) -> u32 {
        if let Some(&n) = self.by_sym.get(&reference) {
            return n;
        }
        let n = self.issue(Target::Sym(reference));
        self.by_sym.insert(reference, n);
        n
    }
    fn file(&mut self, file: SymbolId) -> u32 {
        if let Some(&n) = self.by_file.get(&file) {
            return n;
        }
        let n = self.issue(Target::File(file));
        self.by_file.insert(file, n);
        n
    }
}

struct Build<'a> {
    open: OpenImage<'a>,
    /// Image id of the procedure at each `.dmb` table index of the model (`None`: a reserved slot).
    proc_at: Vec<Option<ProcId>>,
    tables: &'a dm_link::LinkTables,
    symbols: &'a dm_ir::SymbolTable,
}

impl Build<'_> {
    fn text_of(&self, id: SymbolId) -> Result<Vec<u8>, ImageError> {
        if let Some(bytes) = self.tables.content(Key::String(id)) {
            return Ok(bytes.to_vec());
        }
        match self.symbols.text(id) {
            Some(text) => Ok(text.as_bytes().to_vec()),
            None => err(format!("symbol {id:?} has no spelling")),
        }
    }

    /// The model's table index of the row `key` names.
    fn index_of(&self, key: Key) -> Result<u32, ImageError> {
        match self.tables.index(key) {
            Some(index) => Ok(index),
            None => err(format!("{key:?} has no table assignment")),
        }
    }

    fn proc_row(&self, key: Key) -> Result<ProcId, ImageError> {
        let index = self.index_of(key)?;
        match self.proc_at.get(index as usize) {
            Some(Some(p)) => Ok(*p),
            _ => err(format!("{key:?} (row {index}) is not a procedure of the model")),
        }
    }

    /// What the number of `target` stands for, in the image's own ids.
    fn resolve(&mut self, target: Target, builtin_vars_as_variable: bool) -> Result<Resolved, ImageError> {
        Ok(match target {
            Target::Filler => Resolved::Filler,
            Target::File(symbol) | Target::Sym(SymRef::String(symbol)) => {
                let bytes = self.text_of(symbol)?;
                Resolved::Str(self.open.intern(&bytes))
            }
            Target::Sym(SymRef::Type(symbol)) => {
                let index = self.index_of(Key::Type(symbol))?;
                if (index as usize) < self.open.image.types.len() {
                    Resolved::Type(TypeId(index))
                } else {
                    return err(format!("class {index} is not in the model"));
                }
            }
            Target::Sym(SymRef::Resource(hash)) => {
                let index = self.index_of(Key::Resource(hash))?;
                if (index as usize) < self.open.image.resources.len() {
                    Resolved::Res(ResId(index))
                } else {
                    return err(format!("resource {index} is not in the model"));
                }
            }
            Target::Sym(SymRef::Instance(alias)) => {
                let index = self.index_of(Key::Instance(alias))?;
                if (index as usize) < self.open.image.instances.len() {
                    Resolved::Inst(InstId(index))
                } else {
                    return err(format!("instance {index} is not in the model"));
                }
            }
            Target::Sym(r @ (SymRef::Proc { .. } | SymRef::Verb { .. } | SymRef::ArgumentSource { .. })) => {
                let key = reference_key(r, self.tables.slots()).ok_or_else(|| ImageError(format!("no key for {r:?}")))?;
                Resolved::Proc(self.proc_row(key)?)
            }
            Target::Sym(SymRef::BuiltinGlobalVars) if !builtin_vars_as_variable => {
                // Only ever a value constant (`Const::GlobalVars`): the words carry its tag, not a variable id.
                Resolved::Failed("the builtin vars constant is not a variable here".into())
            }
            Target::Sym(
                r @ (SymRef::Var { .. } | SymRef::VariableSlot(_) | SymRef::BuiltinGlobalVars | SymRef::ProcedureStatic(_)),
            ) => {
                let key = reference_key(r, self.tables.slots()).ok_or_else(|| ImageError(format!("no key for {r:?}")))?;
                let index = self.index_of(key)?;
                Resolved::Global(self.open.global_for_var(index, "variable of a body")?)
            }
            Target::Sym(other) => Resolved::Failed(format!("{other:?} is not a table row the image names")),
        })
    }
}

/// The read-only resolver of pass 3: a reference number's meaning from the table pass 2 built.
struct Decoder<'a> {
    resolved: &'a [Resolved],
}

impl Decoder<'_> {
    fn get(&self, id: u32, what: &str) -> Result<&Resolved, ImageError> {
        match (id as usize).checked_sub(1).and_then(|i| self.resolved.get(i)) {
            Some(Resolved::Failed(message)) => err(format!("{what}: {message}")),
            Some(r) => Ok(r),
            None => err(format!("{what}: reference number {id:#x} was never issued")),
        }
    }
}

impl Resolver for Decoder<'_> {
    fn s(&mut self, id: u32, what: &str) -> Result<StrId, ImageError> {
        match self.get(id, what)? {
            Resolved::Str(s) => Ok(*s),
            _ => err(format!("{what}: reference {id:#x} is not a string")),
        }
    }
    fn ty(&mut self, id: u32, what: &str) -> Result<TypeId, ImageError> {
        match self.get(id, what)? {
            Resolved::Type(t) => Ok(*t),
            _ => err(format!("{what}: reference {id:#x} is not a type")),
        }
    }
    fn mob_ty(&mut self, id: u32, what: &str) -> Result<TypeId, ImageError> {
        self.ty(id, what)
    }
    fn res(&mut self, id: u32, what: &str) -> Result<ResId, ImageError> {
        match self.get(id, what)? {
            Resolved::Res(r) => Ok(*r),
            _ => err(format!("{what}: reference {id:#x} is not a resource")),
        }
    }
    fn proc(&mut self, id: u32, what: &str) -> Result<ProcId, ImageError> {
        match self.get(id, what)? {
            Resolved::Proc(p) => Ok(*p),
            _ => err(format!("{what}: reference {id:#x} is not a procedure")),
        }
    }
    fn inst(&mut self, id: u32, what: &str) -> Result<InstId, ImageError> {
        match self.get(id, what)? {
            Resolved::Inst(i) => Ok(*i),
            _ => err(format!("{what}: reference {id:#x} is not an instance")),
        }
    }
    fn global(&mut self, id: u32, what: &str) -> Result<GlobalId, ImageError> {
        match self.get(id, what)? {
            Resolved::Global(g) => Ok(*g),
            _ => err(format!("{what}: reference {id:#x} is not a variable")),
        }
    }
}

/// Run `work` over contiguous ranges of `0..len` (balanced by `weight`) on the build's workers, or on this
/// thread without an executor; the results come back in range order.
fn over_ranges<T: Send>(
    executor: Option<&dm_exec::BuildExecutor>,
    len: usize,
    weight: impl Fn(usize) -> usize,
    work: impl Fn(Range<usize>) -> T + Sync,
) -> Vec<T> {
    let Some(executor) = executor.filter(|executor| executor.workers() > 1 && len > 1) else {
        return if len == 0 { Vec::new() } else { vec![work(0..len)] };
    };
    let ranges = dm_exec::weighted_ranges(len, executor.workers() * 8, weight);
    let mut outputs: Vec<Option<T>> = (0..ranges.len()).map(|_| None).collect();
    let work = &work;
    executor.scope(|scope| {
        for (range, slot) in ranges.into_iter().zip(outputs.iter_mut()) {
            scope.spawn(move |_| *slot = Some(work(range)));
        }
    });
    outputs.into_iter().map(|o| o.expect("every range ran")).collect()
}

type Decoded = Result<(Vec<Insn>, Option<SourceLoc>), ImageError>;

use rustydream_image::pages::PROCEDURES_PER_PAGE;

#[path = "native_program.rs"]
mod native_program;
use native_program::NativeProgram;

impl PreparedCold {
    /// The program image of this compile, from the pre-link units. `engine` is the engine template the
    /// compile used and `stage` the compile's non-text output stage (resources, map, skin); `executor` runs
    /// the record model's metadata and the code decode on the build's workers. Returns the image and the time
    /// of each step.
    pub fn to_image(
        &self,
        engine: &[u8],
        values: &dyn TypeValuePolicy,
        stage: Option<&dyn NonTextOutputStage>,
        executor: Option<&dm_exec::BuildExecutor>,
    ) -> Result<(ProgramImage, Vec<String>), ImageError> {
        self.prepare_image(engine,values,stage,executor,false).map(|(image,notes,_)|(image,notes))
    }
    pub(crate) fn prepare_image(
        &self,
        engine: &[u8],
        values: &dyn TypeValuePolicy,
        stage: Option<&dyn NonTextOutputStage>,
        executor: Option<&dm_exec::BuildExecutor>,
        paged: bool,
    ) -> Result<(ProgramImage, Vec<String>, Option<NativeProgram>), ImageError> {
        let batch = &self.frozen;
        let symbols = self.symbols.as_ref();
        let mut notes: Vec<String> = Vec::new();
        let mut clock = std::time::Instant::now();
        let mut lap = |notes: &mut Vec<String>, what: &str| {
            notes.push(format!("timing {what}: {:.3}s", clock.elapsed().as_secs_f64()));
            clock = std::time::Instant::now();
        };
        let modified = crate::modified_initializers::Stage { descriptors: &self.modified, types: values, next: stage };
        let mut dmb = crate::composition::compose_model(
            engine,
            batch,
            symbols,
            (&self.projection, values),
            Some(&modified),
            executor,
        )
        .map_err(|e| ImageError(format!("record model: {e:?}")))?;
        lap(&mut notes, "record model (composer tables, no code)");

        // Header facts the composer reads off the linked code: from each unit's features instead.
        let mut source_features = self.projection.source_features;
        let (mut external, mut debug) = (false, false);
        let mut compat = dm_ir::header_compat::HeaderCompat::default();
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
        if source_features.world_cpu {
            dmb.header.flags |= 1;
        }
        if source_features.native_graphics {
            dmb.header.flags &= !0x40;
        }
        if external {
            dmb.header.flags |= 0x2000_0000;
        }
        if debug {
            dmb.header.flags |= 0x0002_0000;
        }
        crate::header_compat::apply(&mut dmb, compat);

        // Resource names: the first alias of each (id, kind), as the `.rsc` carries them.
        let mut names: HashMap<(u32, u8), Vec<u8>> = HashMap::new();
        for (content, alias) in modified.resource_names() {
            let Some(index) = batch.tables.index(Key::Resource(content)) else { continue };
            let Some(record) = dmb.resources.get(index as usize) else { continue };
            if let Some(text) = symbols.text(alias) {
                names.entry((record.id, record.kind)).or_insert_with(|| text.as_bytes().to_vec());
            }
        }
        lap(&mut notes, "header features and resource names");

        let mut jobs: Vec<Job> = Vec::with_capacity(batch.units.len() + batch.helpers.len() + batch.initializers.len());
        jobs.extend(batch.units.iter().map(Job::Unit));
        jobs.extend(batch.helpers.iter().map(Job::Helper));
        jobs.extend(batch.initializers.iter().map(Job::Initializer));
        let open = if paged {
            let strings = jobs.iter().flat_map(|job| job.code().symbolic_imports())
                .filter_map(|operand| match operand {
                    SymRef::String(id) => batch.tables.index(Key::String(*id)).map(|n| n as usize),
                    _ => None,
                });
            rustydream_image::from_dmb::open_native_tables(&dmb, names, strings)?
        } else {
            from_dmb_model_open(&dmb, names)?
        };
        for (what, seconds) in open.phases() {
            notes.push(format!("timing   tables: {what}: {seconds:.3}s"));
        }
        let mut proc_at = vec![None; dmb.procs.len()];
        for (id, &index) in open.layout().procs.iter().enumerate() {
            proc_at[index as usize] = Some(ProcId(id as u32));
        }
        let mut b = Build { open, proc_at, tables: &batch.tables, symbols };
        lap(&mut notes, "model to image tables");

        let strip = batch.tables.strips_debug_ops();
        if paged {
            let program = NativeProgram::plan(&mut b, jobs, strip, executor)?;
            let (image, _) = b.open.finish();
            lap(&mut notes, "plan symbolic pages (before relocation)");
            return Ok((image, notes, Some(program)));
        }
        let weight = |i: usize| jobs[i].code().word_len();

        // Pass 1: what each body mentions.
        let mentions = over_ranges(executor, jobs.len(), weight, |range| {
            let mut seen: HashSet<SymRef> = HashSet::new();
            let mut files: HashSet<SymbolId> = HashSet::new();
            let mut out = Mentions::default();
            for job in &jobs[range] {
                let origins = job.origins();
                // Adjacent source line records commonly share an origin.
                // Avoid a heap-allocated hash table for every body.
                let mut file_cache = None;
                for site in job.code().relocations() {
                    match site.reference {
                        SymRef::LineDelta(_) | SymRef::SourceLine(_) => {}
                        SymRef::SourceFile(origin) => {
                            let file = match file_cache {
                                Some((last, value)) if last == origin => value,
                                _ => {
                                    let value = origins.file(origin);
                                    file_cache = Some((origin, value));
                                    value
                                }
                            };
                            if let Some(file) = file {
                                if files.insert(file) {
                                    out.files.push(file);
                                }
                            }
                        }
                        reference => {
                            if reference == SymRef::BuiltinGlobalVars
                                && !matches!(site.encoding, dm_ir::RelocationEncoding::PackedValue24 { .. })
                            {
                                out.builtin_vars_as_variable = true;
                            }
                            if seen.insert(reference) {
                                out.refs.push(reference);
                            }
                        }
                    }
                }
            }
            out
        });
        lap(&mut notes, "pass 1: symbols each body mentions");

        // Pass 2: number and resolve each distinct symbol once.
        let mut numbering = Numbering::default();
        let builtin_vars_as_variable = mentions.iter().any(|m| m.builtin_vars_as_variable);
        for m in &mentions {
            for &file in &m.files {
                numbering.file(file);
            }
            for &reference in &m.refs {
                numbering.sym(reference);
            }
        }
        let mut resolved: Vec<Resolved> = Vec::with_capacity(numbering.targets.len());
        for (n, &target) in numbering.targets.iter().enumerate() {
            let one = b.resolve(target, builtin_vars_as_variable).map_err(|e| ImageError(format!("reference {}: {e}", n + 1)))?;
            resolved.push(one);
        }
        drop(mentions);
        lap(&mut notes, "pass 2: number and resolve symbols");

        // Pass 3: link and decode every body.
        let label = |job: &Job| match job {
            Job::Unit(unit) => unit_label(symbols, unit.lowered.identity),
            Job::Helper(helper) => format!("argument source {} #{}", unit_label(symbols, helper.owner), helper.argument),
            Job::Initializer(init) => format!("initializer {:?}", init.identity),
        };
        let numbering = &numbering;
        let resolved_ref = &resolved[..];
        let decoded: Vec<Vec<Decoded>> = over_ranges(executor, jobs.len(), weight, |range| {
            jobs[range].iter().map(|job| {
                // The label is only used in diagnostics. Avoid materializing one
                // per procedure on the success path, including generated helpers.
                decode_body(job, numbering, resolved_ref, strip, "native body")
                    .map_err(|e| ImageError(format!("{}: {e}", label(job))))
            }).collect()
        });
        lap(&mut notes, "pass 3: link and decode bodies");
        for (job, result) in jobs.iter().zip(decoded.into_iter().flatten()) {
            let (code, source) = result?;
            let id = b.proc_row(job.key()).map_err(|e| ImageError(format!("{}: {e}", label(job))))?;
            let def = &mut b.open.image.procs[id.index()];
            def.code = code.into();
            def.source = if strip { None } else { source };
        }
        let (image, _layout) = b.open.finish();
        lap(&mut notes, "finish");
        Ok((image, notes, None))
    }
}

fn unit_label(symbols: &dm_ir::SymbolTable, identity: UnitIdentity) -> String {
    format!(
        "{}/{:?}/{} #{}",
        symbols.text(identity.owner).unwrap_or("?"),
        identity.namespace,
        symbols.text(identity.name).unwrap_or("?"),
        identity.occurrence
    )
}

/// One body's words, every relocation numbered from the shared numbering, decoded against the resolution table.
fn relocate(code: &dm_ir::SymbolicCode, origins: &dyn SourceBindingAccess, numbering: &Numbering, strip: bool, what: &str) -> Result<Vec<u32>,ImageError> {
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
                numbering.by_file.get(&symbol).copied()
            }
            other => numbering.by_sym.get(&other).copied(),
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
    Ok(words)
}
fn decode_body(job: &Job, numbering: &Numbering, resolved: &[Resolved], strip: bool, what: &str) -> Decoded {
    let words = relocate(job.code(), job.origins(), numbering, strip, what)?;
    let code = job.code();
    let mut decoder = Decoder { resolved };
    let result = decode::decode_code(&mut decoder, &words, what);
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
