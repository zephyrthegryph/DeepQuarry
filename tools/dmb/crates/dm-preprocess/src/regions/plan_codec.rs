//! A directive plan on disk: the previous plan of a new process (doc retained_frontend.md, "The directive plan from disk").
//!
//! A daemon session keeps the plan of its last request and the next request's ordered pass adopts every include subtree of it
//! whose files, incoming state and include context are unchanged (`plan_regions_incremental`). A new process (a one-shot
//! compile, a daemon session's first request) has no such plan and interprets every directive again. This stores the plan
//! after a build and restores it as that previous plan. The ordered pass itself proves every adopted subtree against the
//! current inputs (the same text for every file it read, the same incoming state), so a restored plan only needs to be the
//! exact plan of the inputs it names; the key (project and defines) is a lookup hint.
//!
//! What is stored is everything the plan holds except the source texts: for each file its text digest. A restored plan takes
//! each file's text, line starts and prepared lines from the current provider when the digest is the same; a file whose text
//! changed is left out of `source_texts` (no subtree that read it is adopted) and its regions keep their spans and effects but
//! no segments; the pass never matches a region of a file the previous plan holds no text of (`match_fresh_regions`). Macro environments are one table of deltas in pass order,
//! decoded into persistent maps that share their unchanged nodes exactly as the pass's own snapshots do.
use super::environment::MacroEnvironment;
use super::plan_trace::{PassState, PlanTrace, SubtreeRecord, TraceEntry, VisitEntry};
use super::segment_lines::SegmentLines;
use super::*;
use crate::{Conditional, Diagnostic, Macro, SourceProvider};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The wire schema; bump with any change to `PlanWire` or to what a plan means.
pub const STORED_PLAN_VERSION: u32 = 1;
const MAGIC: &[u8; 8] = b"DMPLAN01";
/// Header: magic, sequence (u64), digest (u128).
const HEADER: usize = 8 + 8 + 16;

/// The lookup key of a project's stored plan: the project manifest, the caller's defines and the directive record version.
pub fn stored_plan_key(project: &Path, defines: &BTreeMap<String, String>) -> u128 {
    use xxhash_rust::xxh3::Xxh3;
    let mut hash = Xxh3::new();
    hash.update(b"stored directive plan");
    hash.update(&STORED_PLAN_VERSION.to_le_bytes());
    hash.update(&DIRECTIVE_VERSION.to_le_bytes());
    let project = canonical_path(project);
    let bytes = project.as_os_str().as_encoded_bytes();
    hash.update(&(bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
    for (name, value) in defines {
        hash.update(&(name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        hash.update(&(value.len() as u64).to_le_bytes());
        hash.update(value.as_bytes());
    }
    hash.digest128()
}

fn text_digest(text: &str) -> u128 {
    xxhash_rust::xxh3::xxh3_128(text.as_bytes())
}

/// Identity of the inputs a plan was made from: its project, defines and every file it read with its text. Two plans with the
/// same digest are plans of the same inputs (the pass is a pure function of them), so a build need not store the plan it
/// restored again.
pub fn plan_digest(plan: &DirectivePlan) -> u128 {
    use xxhash_rust::xxh3::Xxh3;
    let mut hash = Xxh3::new();
    let project = plan.project_dir.as_os_str().as_encoded_bytes();
    hash.update(&(project.len() as u64).to_le_bytes());
    hash.update(project);
    for (name, value) in &plan.defines {
        hash.update(&(name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        hash.update(&(value.len() as u64).to_le_bytes());
        hash.update(value.as_bytes());
    }
    for (path, text) in &plan.source_texts {
        let path = path.as_os_str().as_encoded_bytes();
        hash.update(&(path.len() as u64).to_le_bytes());
        hash.update(path);
        hash.update(&text_digest(text.as_str()).to_le_bytes());
    }
    hash.digest128()
}

/// The sequence number and input digest of a stored plan, read from its header without decoding it.
pub fn stored_plan_header(bytes: &[u8]) -> Option<(u64, u128)> {
    if bytes.len() < HEADER || &bytes[..8] != MAGIC {
        return None;
    }
    let sequence = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    let digest = u128::from_le_bytes(bytes[16..32].try_into().ok()?);
    Some((sequence, digest))
}

#[derive(Serialize, Deserialize)]
struct OriginWire {
    path: u32,
    span: (u64, u64),
    line: u64,
}
#[derive(Serialize, Deserialize)]
struct EnvWire {
    /// The environment this one is a delta from (an earlier entry), or the empty one.
    base: Option<u32>,
    /// (name, (definition, site)); `None`: removed.
    changes: Vec<(u32, Option<(u32, Option<OriginWire>)>)>,
    len: u64,
    fingerprint: [u8; 16],
}
#[derive(Serialize, Deserialize)]
struct CursorWire {
    parent_occurrence: u64,
    decoded_offset: u64,
    directive_anchor_line: Option<u64>,
    encounter_ordinal: Option<u64>,
}
#[derive(Serialize, Deserialize)]
struct OccurrenceWire {
    path: u32,
    semantic_path: u32,
    parent: Option<u64>,
    directive_span: (u64, u64),
    directive_line: u64,
    suppressed: bool,
    return_cursor: Option<CursorWire>,
    eof_cursor_line: Option<u64>,
    eof_cursor_encounter: Option<u64>,
}
#[derive(Serialize, Deserialize)]
struct SegmentWire {
    /// The file whose prepared lines the segment takes.
    file: u32,
    runs: Vec<(u32, u32)>,
    environment: u32,
}
#[derive(Serialize, Deserialize)]
enum EffectWire {
    Define { name: String, definition: u32 },
    Undef { name: String },
    PushFileDir { path: u32, definition: u32 },
    PopFileDir,
}
#[derive(Serialize, Deserialize)]
struct RegionWire {
    occurrence: u64,
    source_span: (u64, u64),
    encounter_ordinal: u64,
    manifest_source: bool,
    segments: Vec<SegmentWire>,
    effects: Vec<EffectWire>,
}
#[derive(Serialize, Deserialize)]
enum ItemWire {
    Text(u64),
    Map(u64),
    Skin(u64),
}
#[derive(Serialize, Deserialize)]
struct StateWire {
    environment: u32,
    conditionals: Vec<Conditional>,
    file_dirs: Vec<u32>,
    file_dir_definitions: Vec<u32>,
    file_dir_origins: Vec<Option<OriginWire>>,
    repeatable: Vec<u32>,
}
#[derive(Serialize, Deserialize)]
struct TraceWire {
    key: [u8; 16],
    occurrence: u64,
    region: u64,
    item: u64,
    occurrences: u64,
    regions: u64,
    items: u64,
    state_in: StateWire,
    state_out: StateWire,
    root_semantic_path: u32,
    visits: Vec<(u32, bool, bool)>,
    reads: Vec<u32>,
    dependencies: Vec<u32>,
    tested: Vec<u32>,
}
#[derive(Serialize, Deserialize)]
struct FileWire {
    path: u32,
    digest: [u8; 16],
    len: u64,
}
#[derive(Serialize, Deserialize)]
struct PlanWire {
    project_dir: u32,
    defines: Vec<(String, String)>,
    paths: Vec<String>,
    semantic_paths: Vec<String>,
    names: Vec<String>,
    macros: Vec<Macro>,
    files: Vec<FileWire>,
    environments: Vec<EnvWire>,
    occurrences: Vec<OccurrenceWire>,
    regions: Vec<RegionWire>,
    items: Vec<ItemWire>,
    dependencies: Vec<u32>,
    diagnostics: Vec<Diagnostic>,
    warnings: Vec<Diagnostic>,
    diagnostic_ordinals: Vec<u64>,
    final_macros: Vec<(String, u32)>,
    file_dirs: Vec<u32>,
    trace: Vec<TraceWire>,
}

fn span_wire(span: Span) -> (u64, u64) {
    (span.start as u64, span.end as u64)
}
fn span_of((start, end): (u64, u64)) -> Span {
    Span { start: start as usize, end: end as usize }
}

/// Interning tables of the encoder.
#[derive(Default)]
struct Tables {
    paths: Vec<String>,
    path_ids: HashMap<PathBuf, u32>,
    semantic_paths: Vec<String>,
    semantic_ids: HashMap<Arc<str>, u32>,
    names: Vec<String>,
    name_ids: HashMap<Arc<str>, u32>,
    macros: Vec<Macro>,
    macro_ids: HashMap<Macro, u32>,
}
impl Tables {
    fn path(&mut self, path: &Path) -> Result<u32, String> {
        if let Some(id) = self.path_ids.get(path) {
            return Ok(*id);
        }
        let text = path.to_str().ok_or_else(|| format!("path is not UTF-8: {path:?}"))?;
        let id = self.paths.len() as u32;
        self.paths.push(text.to_owned());
        self.path_ids.insert(path.to_path_buf(), id);
        Ok(id)
    }
    fn semantic(&mut self, path: &Arc<str>) -> u32 {
        if let Some(id) = self.semantic_ids.get(path) {
            return *id;
        }
        let id = self.semantic_paths.len() as u32;
        self.semantic_paths.push(path.to_string());
        self.semantic_ids.insert(Arc::clone(path), id);
        id
    }
    fn name(&mut self, name: &Arc<str>) -> u32 {
        if let Some(id) = self.name_ids.get(name) {
            return *id;
        }
        let id = self.names.len() as u32;
        self.names.push(name.to_string());
        self.name_ids.insert(Arc::clone(name), id);
        id
    }
    fn definition(&mut self, definition: &Macro) -> u32 {
        if let Some(id) = self.macro_ids.get(definition) {
            return *id;
        }
        let id = self.macros.len() as u32;
        self.macros.push(definition.clone());
        self.macro_ids.insert(definition.clone(), id);
        id
    }
    fn origin(&mut self, origin: &DefinitionOrigin) -> Result<OriginWire, String> {
        Ok(OriginWire {
            path: self.path(&origin.path)?,
            span: span_wire(origin.source_span),
            line: origin.source_line as u64,
        })
    }
}

/// The environments of a plan, deduplicated by content and ordered by where the pass first holds them, each a delta from the
/// one before.
struct Environments<'a> {
    /// (pass position, environment)
    seen: Vec<(usize, &'a MacroEnvironment)>,
}
impl<'a> Environments<'a> {
    fn identity(environment: &MacroEnvironment) -> (usize, u128) {
        (environment.len(), environment.fingerprint())
    }
    fn encode(self, tables: &mut Tables) -> Result<(Vec<EnvWire>, HashMap<(usize, u128), u32>), String> {
        let mut seen = self.seen;
        seen.sort_by_key(|(position, _)| *position);
        let mut ids = HashMap::new();
        let mut out = Vec::new();
        let mut previous: Option<&MacroEnvironment> = None;
        let empty = MacroEnvironment::default();
        for (_, environment) in seen {
            let identity = Self::identity(environment);
            if ids.contains_key(&identity) {
                continue;
            }
            let base = previous.unwrap_or(&empty);
            let mut changes = Vec::new();
            for (name, binding) in environment.changed_bindings(base) {
                let name = tables.name(name);
                let binding = match binding {
                    None => None,
                    Some((definition, origin)) => {
                        Some((tables.definition(definition), origin.map(|origin| tables.origin(origin)).transpose()?))
                    }
                };
                changes.push((name, binding));
            }
            let id = out.len() as u32;
            out.push(EnvWire {
                base: previous.map(|_| id - 1),
                changes,
                len: environment.len() as u64,
                fingerprint: environment.fingerprint().to_le_bytes(),
            });
            ids.insert(identity, id);
            previous = Some(environment);
        }
        Ok((out, ids))
    }
}

fn state_wire(
    state: &PassState,
    tables: &mut Tables,
    environments: &HashMap<(usize, u128), u32>,
) -> Result<StateWire, String> {
    Ok(StateWire {
        environment: environments[&Environments::identity(&state.environment)],
        conditionals: state.conditionals.clone(),
        file_dirs: state.file_dirs.iter().map(|path| tables.path(path)).collect::<Result<_, _>>()?,
        file_dir_definitions: state.file_dir_definitions.iter().map(|definition| tables.definition(definition)).collect(),
        file_dir_origins: state
            .file_dir_origins
            .iter()
            .map(|origin| origin.as_ref().map(|origin| tables.origin(origin)).transpose())
            .collect::<Result<_, _>>()?,
        repeatable: state.repeatable.iter().map(|path| tables.path(path)).collect::<Result<_, _>>()?,
    })
}

/// Encode `plan` for `restore_plan`. Fails (nothing is stored) for a plan without a trace or with a segment that is not lines
/// of its region's file.
pub fn encode_plan(plan: &DirectivePlan, sequence: u64) -> Result<Vec<u8>, String> {
    let trace = plan.trace.as_ref().ok_or("the plan has no trace")?;
    let mut tables = Tables::default();
    let mut files = Vec::with_capacity(plan.source_texts.len());
    for (path, text) in &plan.source_texts {
        files.push(FileWire {
            path: tables.path(path)?,
            digest: text_digest(text.as_str()).to_le_bytes(),
            len: text.len() as u64,
        });
    }
    let mut environments = Environments { seen: Vec::new() };
    for region in &plan.regions {
        for segment in region.segments.iter() {
            environments.seen.push((region.encounter_ordinal, &segment.macros));
        }
    }
    for entry in &trace.entries {
        environments.seen.push((entry.item, &entry.record.state_in.environment));
        environments.seen.push((entry.item + entry.record.items, &entry.record.state_out.environment));
    }
    let (environment_table, environment_ids) = environments.encode(&mut tables)?;
    let mut occurrences = Vec::with_capacity(plan.occurrences.len());
    for occurrence in &plan.occurrences {
        occurrences.push(OccurrenceWire {
            path: tables.path(&occurrence.path)?,
            semantic_path: tables.semantic(&occurrence.semantic_path),
            parent: occurrence.parent.map(|parent| parent as u64),
            directive_span: span_wire(occurrence.directive_span),
            directive_line: occurrence.directive_line as u64,
            suppressed: occurrence.suppressed,
            return_cursor: occurrence.return_cursor.map(|cursor| CursorWire {
                parent_occurrence: cursor.parent_occurrence as u64,
                decoded_offset: cursor.decoded_offset as u64,
                directive_anchor_line: cursor.directive_anchor_line.map(|line| line as u64),
                encounter_ordinal: cursor.encounter_ordinal.map(|ordinal| ordinal as u64),
            }),
            eof_cursor_line: occurrence.eof_cursor_line.map(|line| line as u64),
            eof_cursor_encounter: occurrence.eof_cursor_encounter.map(|encounter| encounter as u64),
        });
    }
    let mut regions = Vec::with_capacity(plan.regions.len());
    for region in &plan.regions {
        let path = plan
            .occurrences
            .get(region.occurrence)
            .ok_or("a region names no occurrence")?
            .path
            .as_ref();
        let file_text = plan.source_texts.get(path).ok_or("a region's file has no text")?;
        let file = tables.path(path)?;
        let mut segments = Vec::with_capacity(region.segments.len());
        for segment in region.segments.iter() {
            let (source, runs) = segment.lines.index_runs().ok_or("a segment holds owned lines")?;
            if !(source.original().same_view(file_text) || source.original().as_str() == file_text.as_str()) {
                return Err("a segment takes lines of another text than its region's file".into());
            }
            segments.push(SegmentWire {
                file,
                runs,
                environment: environment_ids[&Environments::identity(&segment.macros)],
            });
        }
        let mut effects = Vec::with_capacity(region.effects.len());
        for effect in region.effects.iter() {
            effects.push(match effect {
                MacroEffect::Define { name, definition } => {
                    EffectWire::Define { name: name.clone(), definition: tables.definition(definition) }
                }
                MacroEffect::Undef { name } => EffectWire::Undef { name: name.clone() },
                MacroEffect::PushFileDir { path, definition } => {
                    EffectWire::PushFileDir { path: tables.path(path)?, definition: tables.definition(definition) }
                }
                MacroEffect::PopFileDir => EffectWire::PopFileDir,
            });
        }
        regions.push(RegionWire {
            occurrence: region.occurrence as u64,
            source_span: span_wire(region.source_span),
            encounter_ordinal: region.encounter_ordinal as u64,
            manifest_source: region.manifest_source,
            segments,
            effects,
        });
    }
    let items = plan
        .items
        .iter()
        .map(|item| match item {
            OrderedItem::Text(region) => ItemWire::Text(*region as u64),
            OrderedItem::NonText { occurrence, kind: NonTextKind::Map } => ItemWire::Map(*occurrence as u64),
            OrderedItem::NonText { occurrence, kind: NonTextKind::Skin } => ItemWire::Skin(*occurrence as u64),
        })
        .collect();
    let dependencies = plan.dependencies.iter().map(|path| tables.path(path)).collect::<Result<_, _>>()?;
    let final_macros = plan
        .final_macros
        .iter()
        .map(|(name, definition)| (name.clone(), tables.definition(definition)))
        .collect();
    let file_dirs = plan.file_dirs.iter().map(|path| tables.path(path)).collect::<Result<_, _>>()?;
    let mut trace_wire = Vec::with_capacity(trace.entries.len());
    for entry in &trace.entries {
        let record = &entry.record;
        trace_wire.push(TraceWire {
            key: entry.key.to_le_bytes(),
            occurrence: entry.occurrence as u64,
            region: entry.region as u64,
            item: entry.item as u64,
            occurrences: record.occurrences as u64,
            regions: record.regions as u64,
            items: record.items as u64,
            state_in: state_wire(&record.state_in, &mut tables, &environment_ids)?,
            state_out: state_wire(&record.state_out, &mut tables, &environment_ids)?,
            root_semantic_path: tables.semantic(&record.root_semantic_path),
            visits: record
                .visits
                .iter()
                .map(|visit| Ok((tables.path(&visit.path)?, visit.was_visited, visit.proceeded)))
                .collect::<Result<_, String>>()?,
            reads: record.reads.iter().map(|path| tables.path(path)).collect::<Result<_, _>>()?,
            dependencies: record.dependencies.iter().map(|path| tables.path(path)).collect::<Result<_, _>>()?,
            tested: record.tested.iter().map(|name| tables.name(name)).collect(),
        });
    }
    let wire = PlanWire {
        project_dir: tables.path(&plan.project_dir)?,
        defines: plan.defines.iter().map(|(name, value)| (name.clone(), value.clone())).collect(),
        paths: std::mem::take(&mut tables.paths),
        semantic_paths: std::mem::take(&mut tables.semantic_paths),
        names: std::mem::take(&mut tables.names),
        macros: std::mem::take(&mut tables.macros),
        files,
        environments: environment_table,
        occurrences,
        regions,
        items,
        dependencies,
        diagnostics: plan.diagnostics.clone(),
        warnings: plan.warnings.clone(),
        diagnostic_ordinals: plan.diagnostic_ordinals.iter().map(|ordinal| *ordinal as u64).collect(),
        final_macros,
        file_dirs,
        trace: trace_wire,
    };
    let body = dm_wire::encode(STORED_PLAN_VERSION, &wire)?;
    let mut out = Vec::with_capacity(HEADER + body.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&sequence.to_le_bytes());
    out.extend_from_slice(&plan_digest(plan).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// What a restore found, and where it spent its time.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlanRestoreStats {
    pub files: usize,
    /// Files whose current text differs from the stored plan's (or that the provider has no prepared source for).
    pub stale_files: usize,
    pub stale_regions: usize,
    pub environments: usize,
    pub bytes: usize,
    /// Decoding the wire form; comparing the files with the provider's (of it: looking them up, their digests); rebuilding
    /// the environments; the rest.
    pub decode: std::time::Duration,
    pub compare: std::time::Duration,
    pub lookup: std::time::Duration,
    pub digest: std::time::Duration,
    pub rebuild_environments: std::time::Duration,
    pub assemble: std::time::Duration,
}

/// A stored plan restored against the current inputs (`restore_plan`).
pub struct RestoredPlan {
    pub plan: DirectivePlan,
    /// Every file the plan read whose text differs now (or that is gone): the files a patch plans again
    /// (`plan_regions_after`). The plan holds no text of them.
    pub changed: BTreeSet<PathBuf>,
    pub stats: PlanRestoreStats,
}

struct Decoder {
    paths: Vec<Arc<PathBuf>>,
    names: Vec<Arc<str>>,
    macros: Vec<Arc<Macro>>,
}
impl Decoder {
    fn path(&self, id: u32) -> Result<&Arc<PathBuf>, String> {
        self.paths.get(id as usize).ok_or_else(|| "stored plan names no such path".into())
    }
    fn name(&self, id: u32) -> Result<&Arc<str>, String> {
        self.names.get(id as usize).ok_or_else(|| "stored plan names no such macro name".into())
    }
    fn definition(&self, id: u32) -> Result<&Arc<Macro>, String> {
        self.macros.get(id as usize).ok_or_else(|| "stored plan names no such definition".into())
    }
    fn origin(&self, origin: &OriginWire) -> Result<DefinitionOrigin, String> {
        Ok(DefinitionOrigin {
            path: Arc::clone(self.path(origin.path)?),
            source_span: span_of(origin.span),
            source_line: origin.line as usize,
        })
    }
    fn state(&self, state: &StateWire, environments: &[MacroEnvironment]) -> Result<PassState, String> {
        Ok(PassState {
            environment: environments
                .get(state.environment as usize)
                .ok_or("stored plan names no such environment")?
                .clone(),
            conditionals: state.conditionals.clone(),
            file_dirs: state.file_dirs.iter().map(|id| Ok(self.path(*id)?.as_ref().clone())).collect::<Result<_, String>>()?,
            file_dir_definitions: state
                .file_dir_definitions
                .iter()
                .map(|id| Ok(self.definition(*id)?.as_ref().clone()))
                .collect::<Result<_, String>>()?,
            file_dir_origins: state
                .file_dir_origins
                .iter()
                .map(|origin| origin.as_ref().map(|origin| self.origin(origin)).transpose())
                .collect::<Result<_, _>>()?,
            repeatable: state.repeatable.iter().map(|id| Ok(self.path(*id)?.as_ref().clone())).collect::<Result<_, String>>()?,
        })
    }
}

/// The plan stored in `bytes`, with every file whose text `provider` still serves (same digest) taken from it. `Err` for
/// bytes that do not decode to a consistent plan; the caller then plans without a previous plan.
pub fn restore_plan<P: SourceProvider>(bytes: &[u8], provider: &P) -> Result<RestoredPlan, String> {
    stored_plan_header(bytes).ok_or("not a stored plan")?;
    let started = std::time::Instant::now();
    let wire: PlanWire = dm_wire::decode(STORED_PLAN_VERSION, &bytes[HEADER..], dm_wire::MAX_BYTES + 64)?;
    let mut stats = PlanRestoreStats { bytes: bytes.len(), decode: started.elapsed(), ..Default::default() };
    let mut changed = BTreeSet::new();
    let decoder = Decoder {
        paths: wire.paths.iter().map(|path| Arc::new(PathBuf::from(path))).collect(),
        names: wire.names.iter().map(|name| Arc::from(name.as_str())).collect(),
        macros: wire.macros.into_iter().map(Arc::new).collect(),
    };
    // Files: the current prepared source of each one whose text is the stored one.
    let compare_started = std::time::Instant::now();
    // Collected in the stored (path) order and built in bulk: inserting path keys one by one compares paths component by
    // component, most of this step.
    let mut source_texts = Vec::with_capacity(wire.files.len());
    let mut source_line_starts = Vec::with_capacity(wire.files.len());
    let mut prepared: HashMap<u32, Arc<prepared_source::PreparedSource>> = HashMap::with_capacity(wire.files.len());
    // The provider's prepared source of every file (serial: a provider need not be shared across threads), then the digests
    // of those of the stored length, on scoped threads (the production tree is 66 MB of text).
    let mut current = Vec::with_capacity(wire.files.len());
    for file in &wire.files {
        let path = decoder.path(file.path)?;
        current.push(provider.prepared_source(path).filter(|source| source.original().len() as u64 == file.len));
    }
    stats.lookup = compare_started.elapsed();
    let digest_started = std::time::Instant::now();
    let same: Vec<bool> = {
        let threads = std::thread::available_parallelism().map_or(1, |count| count.get()).clamp(1, 8);
        let chunk = current.len().div_ceil(threads).max(1);
        let mut same = vec![false; current.len()];
        std::thread::scope(|scope| {
            for (sources, (files, out)) in
                current.chunks(chunk).zip(wire.files.chunks(chunk).zip(same.chunks_mut(chunk)))
            {
                scope.spawn(move || {
                    for ((source, file), out) in sources.iter().zip(files).zip(out.iter_mut()) {
                        *out = source.as_ref().is_some_and(|source| {
                            text_digest(source.original().as_str()) == u128::from_le_bytes(file.digest)
                        });
                    }
                });
            }
        });
        same
    };
    stats.digest = digest_started.elapsed();
    for ((file, source), same) in wire.files.iter().zip(current).zip(same) {
        let path = decoder.path(file.path)?;
        stats.files += 1;
        let Some(source) = source.filter(|_| same) else {
            stats.stale_files += 1;
            changed.insert(path.as_ref().clone());
            continue;
        };
        source_texts.push((path.as_ref().clone(), source.original().clone()));
        source_line_starts.push((path.as_ref().clone(), Arc::clone(source.line_starts())));
        prepared.insert(file.path, source);
    }
    let source_texts: BTreeMap<_, _> = source_texts.into_iter().collect();
    let source_line_starts: BTreeMap<_, _> = source_line_starts.into_iter().collect();
    stats.compare = compare_started.elapsed();
    // Environments, each from the one it is a delta of.
    let environments_started = std::time::Instant::now();
    let mut environments: Vec<MacroEnvironment> = Vec::with_capacity(wire.environments.len());
    for environment in &wire.environments {
        let base = match environment.base {
            None => MacroEnvironment::default(),
            Some(base) => environments.get(base as usize).ok_or("an environment is a delta of a later one")?.clone(),
        };
        let mut changes = Vec::with_capacity(environment.changes.len());
        for (name, binding) in &environment.changes {
            let binding = match binding {
                None => None,
                Some((definition, origin)) => Some((
                    Arc::clone(decoder.definition(*definition)?),
                    origin.as_ref().map(|origin| decoder.origin(origin)).transpose()?,
                )),
            };
            changes.push((Arc::clone(decoder.name(*name)?), binding));
        }
        let decoded = base.with_bindings(changes);
        if decoded.len() as u64 != environment.len || decoded.fingerprint() != u128::from_le_bytes(environment.fingerprint) {
            return Err("a stored environment decodes to other bindings".into());
        }
        environments.push(decoded);
    }
    stats.environments = environments.len();
    stats.rebuild_environments = environments_started.elapsed();
    let assemble_started = std::time::Instant::now();
    let semantic_paths: Vec<Arc<str>> = wire.semantic_paths.iter().map(|path| Arc::from(path.as_str())).collect();
    let semantic = |id: u32| -> Result<Arc<str>, String> {
        semantic_paths.get(id as usize).cloned().ok_or_else(|| "stored plan names no such semantic path".into())
    };
    let mut occurrences = Vec::with_capacity(wire.occurrences.len());
    for occurrence in &wire.occurrences {
        occurrences.push(IncludeOccurrence {
            path: Arc::clone(decoder.path(occurrence.path)?),
            semantic_path: semantic(occurrence.semantic_path)?,
            parent: occurrence.parent.map(|parent| parent as usize),
            directive_span: span_of(occurrence.directive_span),
            directive_line: occurrence.directive_line as usize,
            suppressed: occurrence.suppressed,
            return_cursor: occurrence.return_cursor.as_ref().map(|cursor| IncludeReturnCursor {
                parent_occurrence: cursor.parent_occurrence as usize,
                decoded_offset: cursor.decoded_offset as usize,
                directive_anchor_line: cursor.directive_anchor_line.map(|line| line as usize),
                encounter_ordinal: cursor.encounter_ordinal.map(|ordinal| ordinal as usize),
            }),
            eof_cursor_line: occurrence.eof_cursor_line.map(|line| line as usize),
            eof_cursor_encounter: occurrence.eof_cursor_encounter.map(|encounter| encounter as usize),
        });
    }
    let mut regions = Vec::with_capacity(wire.regions.len());
    let mut stale_regions = BTreeSet::new();
    for region in &wire.regions {
        if region.occurrence as usize >= occurrences.len() {
            return Err("a stored region names no occurrence".into());
        }
        let mut segments = Vec::with_capacity(region.segments.len());
        let mut stale = false;
        for segment in &region.segments {
            let environment = environments
                .get(segment.environment as usize)
                .ok_or("a stored segment names no environment")?
                .clone();
            let Some(source) = prepared.get(&segment.file) else {
                stale = true;
                break;
            };
            let lines = SegmentLines::from_index_runs(Arc::clone(source), &segment.runs)
                .ok_or("a stored segment takes lines its file does not have")?;
            segments.push(ExpansionSegment { lines, macros: environment });
        }
        if stale {
            segments.clear();
            stale_regions.insert(regions.len());
        }
        let mut effects = Vec::with_capacity(region.effects.len());
        for effect in &region.effects {
            effects.push(match effect {
                EffectWire::Define { name, definition } => {
                    MacroEffect::Define { name: name.clone(), definition: decoder.definition(*definition)?.as_ref().clone() }
                }
                EffectWire::Undef { name } => MacroEffect::Undef { name: name.clone() },
                EffectWire::PushFileDir { path, definition } => MacroEffect::PushFileDir {
                    path: decoder.path(*path)?.as_ref().clone(),
                    definition: decoder.definition(*definition)?.as_ref().clone(),
                },
                EffectWire::PopFileDir => MacroEffect::PopFileDir,
            });
        }
        regions.push(IncludeRegion {
            occurrence: region.occurrence as usize,
            source_span: span_of(region.source_span),
            encounter_ordinal: region.encounter_ordinal as usize,
            manifest_source: region.manifest_source,
            segments: Arc::new(segments),
            effects: Arc::new(effects),
        });
    }
    stats.stale_regions = stale_regions.len();
    let mut items = Vec::with_capacity(wire.items.len());
    for item in &wire.items {
        let (index, limit) = match item {
            ItemWire::Text(region) => (*region as usize, regions.len()),
            ItemWire::Map(occurrence) | ItemWire::Skin(occurrence) => (*occurrence as usize, occurrences.len()),
        };
        if index >= limit {
            return Err("a stored item names no region or occurrence".into());
        }
        items.push(match item {
            ItemWire::Text(_) => OrderedItem::Text(index),
            ItemWire::Map(_) => OrderedItem::NonText { occurrence: index, kind: NonTextKind::Map },
            ItemWire::Skin(_) => OrderedItem::NonText { occurrence: index, kind: NonTextKind::Skin },
        });
    }
    let mut entries = Vec::with_capacity(wire.trace.len());
    for entry in &wire.trace {
        let (occurrence, region, item) = (entry.occurrence as usize, entry.region as usize, entry.item as usize);
        let (count, region_count, item_count) = (entry.occurrences as usize, entry.regions as usize, entry.items as usize);
        if occurrence + count > occurrences.len() || region + region_count > regions.len() || item + item_count > items.len()
        {
            return Err("a stored subtree record reaches past the plan".into());
        }
        entries.push(TraceEntry {
            key: u128::from_le_bytes(entry.key),
            occurrence,
            region,
            item,
            record: Arc::new(SubtreeRecord {
                occurrences: count,
                regions: region_count,
                items: item_count,
                state_in: decoder.state(&entry.state_in, &environments)?,
                state_out: decoder.state(&entry.state_out, &environments)?,
                root_semantic_path: semantic(entry.root_semantic_path)?,
                visits: entry
                    .visits
                    .iter()
                    .map(|(path, was_visited, proceeded)| {
                        Ok(VisitEntry {
                            path: Arc::clone(decoder.path(*path)?),
                            was_visited: *was_visited,
                            proceeded: *proceeded,
                        })
                    })
                    .collect::<Result<_, String>>()?,
                reads: entry.reads.iter().map(|path| Ok(Arc::clone(decoder.path(*path)?))).collect::<Result<_, String>>()?,
                dependencies: entry
                    .dependencies
                    .iter()
                    .map(|path| Ok(decoder.path(*path)?.as_ref().clone()))
                    .collect::<Result<_, String>>()?,
                tested: entry.tested.iter().map(|name| Ok(Arc::clone(decoder.name(*name)?))).collect::<Result<_, String>>()?,
            }),
        });
    }
    let plan = DirectivePlan {
        source_texts,
        occurrences,
        regions,
        items,
        dependencies: Arc::new(
            wire.dependencies.iter().map(|path| Ok(decoder.path(*path)?.as_ref().clone())).collect::<Result<_, String>>()?,
        ),
        source_line_starts,
        diagnostics: wire.diagnostics,
        warnings: wire.warnings,
        diagnostic_ordinals: wire.diagnostic_ordinals.iter().map(|ordinal| *ordinal as usize).collect(),
        final_macros: Arc::new(
            wire.final_macros
                .iter()
                .map(|(name, definition)| Ok((name.clone(), decoder.definition(*definition)?.as_ref().clone())))
                .collect::<Result<_, String>>()?,
        ),
        file_dirs: wire.file_dirs.iter().map(|path| Ok(decoder.path(*path)?.as_ref().clone())).collect::<Result<_, String>>()?,
        project_dir: decoder.path(wire.project_dir)?.as_ref().clone(),
        trace: Some(Arc::new(PlanTrace::new(entries))),
        // A restored plan was made by another process: no provider revision describes its inputs.
        input_revision: None,
        defines: wire.defines.into_iter().collect(),
    };
    stats.assemble = assemble_started.elapsed();
    Ok(RestoredPlan { plan, changed, stats })
}
