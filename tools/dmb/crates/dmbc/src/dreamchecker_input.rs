//! The native DreamChecker's input from the compiler front end (doc/rewrite/proposals/lean_unified.md, "2b DREAMCHECKER"): the
//! semantic tree's types and declarations in a [`dreamchecker::native::model::Model`] (with BYOND's builtins), each proc body as its
//! typed statements, and locations placed where SpacemanDMM places them. No SpacemanDMM tree or syntax tree is built.
//!
//! The declaration spellings (a var's declared type, a parameter's name and type, where a declaration sits) are read from the
//! declaration items of the expanded text, matched to the semantic tree's declarations (`analysis_tree::matched`).
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use dm_tree::frontend::{BodyArena, ColdFrontend};
use dm_tree::DefinitionMode;
use dreamchecker::native::facts::{Diag, SettingsFacts};
use dreamchecker::native::input::{Bodies, CheckerInput, InputType, Site, Sites, Where};
use dreamchecker::native::model::{Precedes, ProcId};
use dreamchecker::native::Kept;
use dreamchecker::native::walk::ProcFacts;
use dreamchecker::native::model::{ModelBuilder, Param, ProcDecl, ProcKind, ProcValue, ReturnType, TypeId, VarFlags};
use dreammaker::Location;
use std::collections::HashMap;

use crate::analysis_tree::{line_end_column, locate_in, source_line, matched, signature_parts, var_header, FeedStats, Front, Item, Slot};

struct FrontSites<'f> {
    frontend: &'f ColdFrontend,
    ids: &'f HashMap<Arc<str>, dreammaker::FileId>,
}

struct FrontSite<'f> {
    frontend: &'f ColdFrontend,
    ids: &'f HashMap<Arc<str>, dreammaker::FileId>,
    mapper: dm_tree::frontend::SiteMapper<'f>,
    cache: std::cell::RefCell<HashMap<usize, Location>>,
    line_files: std::cell::RefCell<HashMap<Arc<str>, usize>>,
    unregistered: std::sync::atomic::AtomicUsize,
}

impl Sites for FrontSites<'_> {
    fn site(&self) -> Box<dyn Site + '_> {
        Box::new(FrontSite {
            frontend: self.frontend,
            ids: self.ids,
            mapper: self.frontend.site_mapper(),
            cache: Default::default(),
            line_files: Default::default(),
            unregistered: Default::default(),
        })
    }
}

impl Site for FrontSite<'_> {
    fn locate(&self, offset: usize) -> Location {
        if let Some(l) = self.cache.borrow().get(&offset) {
            return *l;
        }
        let l = locate_in(self.ids, &self.mapper, offset, &self.unregistered);
        self.cache.borrow_mut().insert(offset, l);
        l
    }
    fn line_end(&self, offset: usize) -> Location {
        let at = self.locate(offset);
        match line_end_column(self.frontend, offset, &mut self.line_files.borrow_mut()) {
            Some(column) if at.line != 0 => Location { column, ..at },
            _ => at,
        }
    }
    fn decl_end(&self, offset: usize) -> Location {
        // A header its source line does not spell (`GLOBAL_RAW(/list/x)` writes `var/global/list/x`) comes from a macro.
        let text = self.text();
        let header = text.get(offset..).map(|r| r.split('\n').next().unwrap_or("").trim()).unwrap_or("");
        let spelled = source_line(self.frontend, offset, &mut self.line_files.borrow_mut()).is_some_and(|l| l.contains(header));
        if spelled {
            self.line_end(offset)
        } else {
            self.locate(offset)
        }
    }
    fn text(&self) -> &str {
        self.frontend.expanded.text.as_str()
    }
    fn invocation(&self, offset: usize) -> Option<(Range<usize>, String, Vec<String>)> {
        let found = self.mapper.invocation_output(offset)?;
        Some((found.output, found.name.to_owned(), found.nested.into_iter().map(str::to_owned).collect()))
    }
}

/// The front end's bodies, parsed on demand.
struct FrontBodies<'f> {
    frontend: &'f ColdFrontend,
    arena: &'f BodyArena<'f>,
    /// A body is taken from the arena once; the settings and the body pass both read it.
    parsed: Vec<std::sync::OnceLock<Option<Arc<Vec<dm_syntax::Statement>>>>>,
}

impl Bodies for FrontBodies<'_> {
    fn start(&self, body: u32) -> usize {
        self.frontend.bodies.get(body as usize).map_or(0, |b| b.expanded_span.start)
    }

    fn statements(&self, body: u32) -> Option<Arc<Vec<dm_syntax::Statement>>> {
        self.parsed
            .get(body as usize)?
            .get_or_init(|| {
                let parsed = self.arena.take_parsed(self.frontend.bodies.get(body as usize)?).ok()?;
                Some(Arc::new(parsed.statement_body()?.parsed().statements.clone()))
            })
            .clone()
    }
}

/// The per-proc results as entries of the analysis query database (`dq_analyze::incr::keyed_reading_by`: held in memory by the
/// daemon, persisted standalone), so a run computes only the procs whose inputs changed.
///
/// What decides a result, and so its key, context and recorded reads, in terms an edit elsewhere does not move:
///
/// * the proc, by name (its type's path, its name, which definition) and its body: the body's expanded text, its file's semantic
///   path and the source text of the lines the body spans (its *region*: a token's line and column come from them; a line added
///   above the proc moves none of them);
/// * the context: the type tree's shape (every type's path and parents, `Model::shape_bytes`: a type id in a result is an
///   index into it) and the file-id table (a location's file);
/// * the reads the computation made (`dreamchecker::native::model::recording`), each an entry of one index ([`ReadKey`]): a
///   type read whole, a member looked up by name on a type (its var and proc of that name, present or absent:
///   `Model::member_bytes`), a proc's settings in their stored form (for a body), and the content of a file a location outside
///   the region names. A var or proc added, removed or changed recomputes only the results that looked that name up on that type.
///
/// A result's places are stored so that moving its region keeps it valid: its `Where` offsets relative to the body's start in
/// the expanded text, and each location inside its region (its own file, a line of the region) relative to the region's first
/// line; both are rebased to the current revision when it is read back. A body's calls name their callees by proc name, not
/// slot (a proc added before another on its type moves the other's slot), and are turned back into this model's procs on read.
pub struct QueryStore {
    shape_key: u128,
    /// By body occurrence.
    regions: Vec<Region>,
    /// What a computation can read (files, members, types), by [`ReadKey`]; for the bodies pass also every proc's settings.
    reads: dq_analyze::incr::Index<u128, u128>,
    /// By file id: its semantic path.
    paths: HashMap<dreammaker::FileId, Arc<str>>,
    /// By type id: the type's path; by type id and slot, the proc's name.
    type_paths: Vec<Arc<str>>,
    proc_names: Vec<Vec<Arc<str>>>,
    /// By type id: each proc name's slot.
    proc_slots: Vec<HashMap<Arc<str>, u32>>,
    /// The bodies pass's index (`reads` and every proc's stored settings), set by `settings`.
    body_reads: std::sync::OnceLock<dq_analyze::incr::Index<u128, u128>>,
}

/// The key of a read in [`QueryStore::reads`].
struct ReadKey;

impl ReadKey {
    fn file(path: &str) -> u128 {
        h(&[b"f\x00", path.as_bytes()].concat())
    }
    fn whole(ty: &str) -> u128 {
        h(&[b"t\x00", ty.as_bytes()].concat())
    }
    fn member(ty: &str, name: u64) -> u128 {
        h(&[b"m\x00", ty.as_bytes(), b"\x00", &name.to_le_bytes()].concat())
    }
    fn settings(ty: &str, name: &str, idx: u32) -> u128 {
        h(&[b"s\x00", ty.as_bytes(), b"\x00", name.as_bytes(), b"\x00", &idx.to_le_bytes()].concat())
    }
}

/// One body's key and the region its places are stored relative to.
struct Region {
    key: u128,
    /// The body's start in the expanded text.
    start: usize,
    /// Its file's id, and the first and last line it spans (1-based).
    file: Option<dreammaker::FileId>,
    first: u32,
    last: u32,
}

/// A result with its places stored relative to its region (see [`QueryStore`]): `own` holds the indices (in `map_locations`
/// order) of the locations whose line is relative to the region's first line; `names`, for a body, its calls' callee names (a
/// stored call's slot indexes them).
#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Rel<T> {
    value: T,
    own: Vec<u32>,
    names: Vec<String>,
}

fn h(bytes: &[u8]) -> u128 {
    xxhash_rust::xxh3::xxh3_128(bytes)
}

impl QueryStore {
    fn new(front: &Front, model: &dreamchecker::native::model::Model) -> Self {
        use rayon::prelude::*;
        let frontend: &ColdFrontend = &front.frontend;
        let by_path: HashMap<&Path, &dm_tree::frontend::SourceFile> = frontend.files.iter().map(|f| (f.path.as_path(), f)).collect();
        let expanded = frontend.expanded.text.as_str();
        let ids = &front.ids;
        let regions: Vec<Region> = frontend
            .bodies
            .par_iter()
            .map(|o| {
                let text = expanded.get(o.expanded_span.start..o.expanded_span.end).unwrap_or("");
                let (region_text, first, last) = match by_path.get(o.source.path.as_path()) {
                    Some(f) => {
                        let starts = &f.line_starts;
                        let src = f.text.as_str();
                        let row = |at: usize| starts.partition_point(|&s| s <= at).saturating_sub(1);
                        let (start, end) = (o.source.span.start as usize, o.source.span.end as usize);
                        let (a, b) = (row(start), row(end.saturating_sub(1).max(start)));
                        let from = starts.get(a).copied().unwrap_or(0).min(src.len());
                        let to = starts.get(b + 1).copied().unwrap_or(src.len()).min(src.len()).max(from);
                        (src.get(from..to).unwrap_or(""), a as u32 + 1, b as u32 + 1)
                    }
                    None => ("", 0, 0),
                };
                let key = dq_analyze::incr::mix(&[h(text.as_bytes()), h(o.source.semantic_path.as_bytes()), h(region_text.as_bytes())]);
                Region { key, start: o.expanded_span.start, file: ids.get(&o.source.semantic_path).copied(), first, last }
            })
            .collect();
        let mut shape: Vec<u8> = b"dreamchecker-native-shape-v1".to_vec();
        model.shape_bytes(&mut shape);
        let mut ids: Vec<(&Arc<str>, &dreammaker::FileId)> = front.ids.iter().collect();
        ids.sort();
        shape.extend_from_slice(format!("{ids:?}").as_bytes());
        let shape_key = h(&shape);
        let paths: HashMap<dreammaker::FileId, Arc<str>> = front.ids.iter().map(|(p, id)| (*id, Arc::clone(p))).collect();
        let type_paths: Vec<Arc<str>> = model.type_ids().map(|t| Arc::from(model.shape(t).path.as_str())).collect();
        let proc_names: Vec<Vec<Arc<str>>> =
            model.type_ids().map(|t| model.shape(t).procs.iter().map(|(name, _)| Arc::from(name.as_str())).collect()).collect();
        let proc_slots: Vec<HashMap<Arc<str>, u32>> =
            proc_names.iter().map(|names| names.iter().enumerate().map(|(slot, name)| (Arc::clone(name), slot as u32)).collect()).collect();
        let mut reads: HashMap<u128, u128> = {
            let by_file: HashMap<&Path, u128> =
                frontend.files.par_iter().map(|f| (f.path.as_path(), h(f.text.as_str().as_bytes()))).collect::<Vec<_>>().into_iter().collect();
            frontend
                .plan
                .occurrences
                .iter()
                .map(|o| (ReadKey::file(&o.semantic_path), by_file.get(o.path.as_path()).copied().unwrap_or(0)))
                .collect()
        };
        let members: Vec<(u128, u128)> = model
            .type_ids()
            .collect::<Vec<_>>()
            .par_iter()
            .flat_map_iter(|&t| {
                let path = &type_paths[t.index()];
                let mut out = Vec::new();
                model.member_bytes(t, &mut |name, bytes| {
                    let key = match name {
                        None => ReadKey::whole(path),
                        Some(name) => ReadKey::member(path, name),
                    };
                    out.push((key, h(bytes)));
                });
                out
            })
            .collect();
        reads.extend(members);
        // DQ_DREAMCHECKER_KEY_TRACE=1: the context key (a change of it recomputes every proc).
        if dq_hostio::var_os("DQ_DREAMCHECKER_KEY_TRACE").is_some() {
            dq_hostio::out(false, format_args!("dreamchecker key: shape {shape_key:032x}, {} read entries", reads.len()), true);
        }
        QueryStore {
            shape_key,
            regions,
            reads: dq_analyze::incr::Index::new(reads),
            paths,
            type_paths,
            proc_names,
            proc_slots,
            body_reads: std::sync::OnceLock::new(),
        }
    }

    fn proc_key(&self, p: ProcId) -> (&str, &str) {
        let ty = self.type_paths.get(p.ty.index()).map_or("", |s| s);
        let name = self.proc_names.get(p.ty.index()).and_then(|n| n.get(p.slot as usize)).map_or("", |s| s);
        (ty, name)
    }

    fn keys(&self, bodies: &[u32], procs: &[ProcId]) -> Vec<u128> {
        procs
            .iter()
            .zip(bodies)
            .map(|(p, b)| {
                let body = self.regions.get(*b as usize).map_or(0, |r| r.key);
                let (ty, name) = self.proc_key(*p);
                dq_analyze::incr::mix(&[body, h(ty.as_bytes()), h(name.as_bytes()), p.idx as u128])
            })
            .collect()
    }

    /// `compute()` with what it read recorded as reads of the index (`reads`).
    fn recorded<T>(&self, reads: &dq_analyze::incr::Reads<'_, u128, u128>, compute: impl FnOnce() -> T) -> T {
        let (value, got) = dreamchecker::native::model::recording(compute);
        let mut keys: Vec<u128> = Vec::with_capacity(got.types.len() + got.members.len() + got.settings.len());
        for t in &got.types {
            keys.push(ReadKey::whole(self.type_paths.get(t.index()).map_or("", |s| s)));
        }
        for (t, name) in &got.members {
            keys.push(ReadKey::member(self.type_paths.get(t.index()).map_or("", |s| s), *name));
        }
        for p in &got.settings {
            let (ty, name) = self.proc_key(*p);
            keys.push(ReadKey::settings(ty, name, p.idx));
        }
        keys.sort_unstable();
        for key in &keys {
            reads.get(key);
        }
        value
    }

    /// `value` with its locations inside `region` made relative to it; every other location's file recorded as read.
    fn relative<T>(&self, mut value: T, region: Option<&Region>, reads: &dq_analyze::incr::Reads<'_, u128, u128>, map: impl Fn(&mut T, &mut dyn FnMut(&mut Location))) -> Rel<T> {
        let mut own = Vec::new();
        let mut i = 0u32;
        map(&mut value, &mut |l: &mut Location| {
            match region {
                Some(r) if r.file == Some(l.file) && (r.first..=r.last).contains(&l.line) => {
                    l.line -= r.first;
                    own.push(i);
                }
                _ => {
                    if let Some(path) = self.paths.get(&l.file) {
                        reads.get(&ReadKey::file(path));
                    }
                }
            }
            i += 1;
        });
        Rel { value, own, names: Vec::new() }
    }

    /// The inverse of [`Self::relative`] at `region`'s current place.
    fn absolute<T>(rel: &Rel<T>, region: Option<&Region>, map: impl Fn(&mut T, &mut dyn FnMut(&mut Location))) -> T
    where
        T: Clone,
    {
        let mut value = rel.value.clone();
        let first = region.map_or(0, |r| r.first);
        let mut i = 0u32;
        let mut next = rel.own.iter().copied().peekable();
        map(&mut value, &mut |l: &mut Location| {
            if next.peek() == Some(&i) {
                next.next();
                l.line += first;
            }
            i += 1;
        });
        value
    }
}

fn settings_locations(s: &mut SettingsFacts, f: &mut dyn FnMut(&mut Location)) {
    s.map_locations(f)
}

fn facts_locations(s: &mut ProcFacts, f: &mut dyn FnMut(&mut Location)) {
    s.map_locations(f)
}

impl dreamchecker::native::Store for QueryStore {
    fn settings(&self, procs: &[ProcId], bodies: &[u32], compute: &(dyn Fn(usize) -> SettingsFacts + Sync)) -> Vec<SettingsFacts> {
        let keys = self.keys(bodies, procs);
        let ctx = dq_analyze::incr::ctx_key(&("dreamchecker-settings-v3", self.shape_key));
        let region = |i: usize| self.regions.get(bodies[i] as usize);
        let stored: Vec<Rel<SettingsFacts>> = dq_analyze::incr::keyed_reading_by("dreamchecker-settings", ctx, &keys, &self.reads, |i, reads| {
            let facts = self.recorded(reads, || compute(i));
            self.relative(facts, region(i), reads, settings_locations)
        });
        // The bodies pass reads a proc's settings in their stored form (relative to the proc's region: moving it changes nothing).
        let mut entries = self.reads.entries().clone();
        for (p, rel) in procs.iter().zip(&stored) {
            let (ty, name) = self.proc_key(*p);
            entries.insert(ReadKey::settings(ty, name, p.idx), dq_analyze::incr::ctx_key(rel));
        }
        let _ = self.body_reads.set(dq_analyze::incr::Index::new(entries));
        stored.iter().enumerate().map(|(i, r)| Self::absolute(r, region(i), settings_locations)).collect()
    }
    fn bodies(&self, procs: &[ProcId], bodies: &[u32], _settings: &[SettingsFacts], compute: &(dyn Fn(usize) -> ProcFacts + Sync)) -> Vec<ProcFacts> {
        let keys = self.keys(bodies, procs);
        let ctx = dq_analyze::incr::ctx_key(&("dreamchecker-bodies-v3", self.shape_key));
        let region = |i: usize| self.regions.get(bodies[i] as usize);
        let index = self.body_reads.get().unwrap_or(&self.reads);
        let stored: Vec<Rel<ProcFacts>> = dq_analyze::incr::keyed_reading_by("dreamchecker-bodies", ctx, &keys, index, |i, reads| {
            let mut f = self.recorded(reads, || compute(i));
            let at = region(i).map_or(0, |r| r.start);
            f.map_places(|o| o - at);
            // Callees by name: a stored call's slot indexes `names`.
            let mut names: Vec<String> = Vec::new();
            for (callee, _, _) in &mut f.calls {
                let (_, name) = self.proc_key(*callee);
                let slot = match names.iter().position(|n| n == name) {
                    Some(slot) => slot,
                    None => {
                        names.push(name.to_owned());
                        names.len() - 1
                    }
                };
                callee.slot = slot as u32;
            }
            let mut rel = self.relative(f, region(i), reads, facts_locations);
            rel.names = names;
            rel
        });
        stored
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mut f = Self::absolute(r, region(i), facts_locations);
                let at = region(i).map_or(0, |r| r.start);
                f.map_places(|o| o + at);
                for (callee, _, _) in &mut f.calls {
                    // Every callee was looked up by name on its type, so its slot is read back from that name.
                    let name = r.names.get(callee.slot as usize).map_or("", String::as_str);
                    callee.slot = self.proc_slots.get(callee.ty.index()).and_then(|slots| slots.get(name)).copied().unwrap_or(u32::MAX);
                }
                f
            })
            .collect()
    }
}

/// A parameter declaration's name and type (`var/mob/user = null`, `atom/A as obj in view()`).
fn parameter(text: &str) -> (String, Vec<String>) {
    let declaration = match dm_syntax::top_level_assignment_index(text) {
        Some(index) => text[..index].trim(),
        None => text.trim(),
    };
    let declaration = declaration.split(" in ").next().unwrap_or(declaration);
    let declaration = declaration.split(" as ").next().unwrap_or(declaration).trim();
    let suffixed = declaration.contains('[');
    let declaration = declaration.split('[').next().unwrap_or(declaration).trim();
    let declaration = declaration.strip_prefix("var/").unwrap_or(declaration);
    let pieces: Vec<&str> = declaration.split('/').filter(|p| !p.is_empty()).collect();
    let name = pieces.last().copied().unwrap_or("").to_owned();
    let mut type_path: Vec<String> =
        pieces[..pieces.len().saturating_sub(1)].iter().filter(|p| VarFlags::from_name(p).is_none()).map(|p| p.to_string()).collect();
    if suffixed {
        type_path.insert(0, "list".to_owned());
    }
    (name, type_path)
}

/// A proc's `as T` return annotation (the header text after the parameter list).
fn return_annotation(after: &str) -> ReturnType {
    let Some(rest) = after.trim().strip_prefix("as") else { return ReturnType::None };
    let rest = rest.trim();
    if rest.starts_with('/') {
        ReturnType::TypePath(rest.split('/').map(str::trim).filter(|p| !p.is_empty()).map(str::to_owned).collect())
    } else if rest.is_empty() {
        ReturnType::None
    } else {
        let text = rest.split(" in ").next().unwrap_or(rest).trim().trim_start_matches('(').trim_end_matches(')');
        ReturnType::Input(InputType::from_names(&text.split('|').map(str::trim).collect::<Vec<_>>()))
    }
}

fn spaceman_bits(flags: dreammaker::ast::VarTypeFlags) -> u8 {
    let mut bits = 0;
    if flags.is_final() {
        bits |= VarFlags::FINAL;
    }
    if flags.is_private() {
        bits |= VarFlags::PRIVATE;
    }
    if flags.is_protected() {
        bits |= VarFlags::PROTECTED;
    }
    bits
}

fn semantic_bits(bits: u32) -> u8 {
    let mut out = 0;
    if bits & (1 | 8) != 0 {
        out |= VarFlags::STATIC;
    }
    if bits & 2 != 0 {
        out |= VarFlags::CONST;
    }
    if bits & 4 != 0 {
        out |= VarFlags::TMP;
    }
    out
}

/// What the native checker reads, built from `front`; `run` then checks it.
/// `run` also gets what registering the declarations reported (SpacemanDMM's "override precedes definition" hints), in order.
pub(crate) fn with_input<R>(front: &Front, run: impl FnOnce(CheckerInput<'_>, Vec<Precedes>, &BuildStats, &QueryStore) -> R) -> R {
    let frontend: &ColdFrontend = &front.frontend;
    let trace = dq_hostio::var_os("DQ_ANALYZE_PARSE_TRACE").is_some();
    let t = std::time::Instant::now();
    let mut feed = FeedStats::default();
    let mut lap = {
        let mut mark = std::time::Instant::now();
        move |what: &str| {
            if trace {
                dq_hostio::out(false, format_args!("dreamchecker: native input {what} {:.1?}", mark.elapsed()), true);
            }
            mark = std::time::Instant::now();
        }
    };
    let m = matched(frontend, &mut feed);
    lap("matching");
    let sites = FrontSites { frontend, ids: &front.ids };

    // A member's body is its occurrence, parsed when a result for it is computed.
    let arena = BodyArena::new_typed(frontend, |_| true);
    let mut body_of: HashMap<u32, u32> = HashMap::new();
    for (i, occurrence) in frontend.bodies.iter().enumerate() {
        body_of.insert(occurrence.member.0, i as u32);
    }
    let bodies = FrontBodies { frontend, arena: &arena, parsed: (0..frontend.bodies.len()).map(|_| std::sync::OnceLock::new()).collect() };
    lap("bodies");
    let mut builder = ModelBuilder::with_builtins();
    let tree = &frontend.snapshot.tree;
    let symbols = tree.symbols();
    let text = |id| symbols.text(id).unwrap_or("").to_owned();
    let site = sites.site();
    let mut parents: HashMap<TypeId, String> = HashMap::new();
    for node in tree.types() {
        let path = text(node.path);
        let location = m.type_sites.get(&path).map_or(Where::Fixed(Location::builtins()), |&at| Where::At(at));
        let ty = builder.add_type_path(location, &path);
        if node.explicit_parent {
            if let Some(parent) = node.parent.and_then(|p| tree.type_node(p)) {
                parents.insert(ty, text(parent.path));
            }
        }
    }
    let mut registered = Vec::new();
    let mut stats = BuildStats { bodies: frontend.bodies.len(), ..Default::default() };
    // Each declaration's record on every core, registered in declaration order.
    enum Prep {
        Var(Where, VarFlags, Vec<String>),
        Override(Where),
        Proc(Option<ProcDecl>, ProcValue),
    }
    let prepared: Vec<Prep> = {
        use rayon::prelude::*;
        m.items
            .par_iter()
            .map(|item| {
                let Item { owner, slot, member, spelling, id, .. } = item;
                let location = spelling.as_ref().map_or(Where::Fixed(Location::builtins()), |s| Where::At(s.at));
                match slot {
                    Slot::VarDeclare => {
                        let (type_path, spaceman) = match spelling.as_ref().and_then(|s| var_header(owner, &s.header)) {
                            Some(v) => (v.type_parts, spaceman_bits(v.spaceman)),
                            None => (Vec::new(), 0),
                        };
                        // SpacemanDMM places a var declaration at the token after its name: the `=`, or the end of its line.
                        let location = match spelling.as_ref() {
                            Some(s) => match dm_syntax::top_level_assignment_index(&s.header) {
                                Some(index) => Where::At(s.at + index),
                                None => Where::DeclEnd(s.at),
                            },
                            None => location,
                        };
                        Prep::Var(location, VarFlags(semantic_bits(member.metadata.flags) | spaceman), type_path)
                    }
                    Slot::VarOverride => Prep::Override(
                        match spelling.as_ref().and_then(|s| Some(s.at + dm_syntax::top_level_assignment_index(&s.header)?)) {
                            Some(at) => Where::At(at),
                            None => location,
                        },
                    ),
                    Slot::Proc | Slot::Verb => {
                        let mut parameters = Vec::new();
                        let mut return_type = ReturnType::None;
                        let mut location = location;
                        if let (Some(s), Some(procedure)) = (spelling.as_ref(), member.metadata.procedure.as_ref()) {
                            if let Some((before, arguments, after)) = signature_parts(&s.header) {
                                // SpacemanDMM places a proc at its parameter list's `(`, a parameter at the token after it.
                                let base = s.at + before.len() + 1;
                                location = Where::At(base - 1);
                                for p in procedure.signature.parameters.iter() {
                                    let (start, end) = (p.relative_span.start, p.relative_span.end);
                                    if let Some(t) = arguments.get(start..end) {
                                        let (name, type_path) = parameter(t);
                                        parameters.push(Param { name, type_path, location: Where::At(base + end) });
                                    }
                                }
                                if procedure.signature.variadic {
                                    let at = arguments.rfind("...").map_or(base, |i| base + i);
                                    parameters.push(Param { name: "...".into(), type_path: Vec::new(), location: Where::At(at) });
                                }
                                return_type = return_annotation(after);
                            }
                        }
                        let declaration = (member.definition == DefinitionMode::Declare).then(|| ProcDecl {
                            kind: if *slot == Slot::Verb { ProcKind::Verb } else { ProcKind::Proc },
                            is_final: false,
                            location,
                            return_type,
                        });
                        Prep::Proc(declaration, ProcValue { location, parameters, body: body_of.get(&id.0).copied() })
                    }
                }
            })
            .collect()
    };
    for (item, prep) in m.items.iter().zip(prepared) {
        let ty = builder.add_type_path(Where::Fixed(Location::builtins()), &item.owner);
        match prep {
            Prep::Var(location, flags, type_path) => {
                builder.declare_var(ty, &item.name, location, flags, type_path);
                stats.vars += 1;
            }
            Prep::Override(location) => {
                builder.override_var(ty, &item.name, location);
                stats.vars += 1;
            }
            Prep::Proc(declaration, value) => {
                let r = builder.add_proc(ty, &item.name, declaration, value);
                registered.extend(r.hint);
                stats.procs += 1;
            }
        }
    }
    drop(site);
    let model = builder.finish(&parents);
    lap("model");
    if trace {
        dq_hostio::out(false, format_args!("dreamchecker: native input in {:.1?} ({} types, {} bodies)", t.elapsed(), model.types.len(), frontend.bodies.len()), true);
    }
    let store = QueryStore::new(front, &model);
    let input = CheckerInput { model, bodies: &bodies, sites: &sites };
    lap("keys");
    run(input, registered, &stats, &store)
}

#[derive(Default)]
pub struct BuildStats {
    pub bodies: usize,
    pub vars: usize,
    pub procs: usize,
}

/// What one run found, kept in the daemon for the front end revision it read (see [`check`]).
struct Resident {
    dme: std::path::PathBuf,
    frontend: dm_tree::frontend::FrontendRevision,
    checks: bool,
    ids: HashMap<Arc<str>, dreammaker::FileId>,
    /// Every file the run registered, in order (the ids its diagnostics carry).
    files: Vec<std::path::PathBuf>,
    /// The preprocessor's warnings.
    macro_diags: Vec<Diag>,
    /// The model and its "override precedes definition" hints, at this revision's places.
    model: dreamchecker::native::model::Model,
    hints: Vec<Precedes>,
    /// The checks' results (`None` for `--parse-only`).
    kept: Option<Kept>,
    bodies: usize,
    /// Every diagnostic, in registration order, before the config's severities and filters.
    diagnostics: Vec<Diag>,
}

static RESIDENT: std::sync::Mutex<Option<Resident>> = std::sync::Mutex::new(None);

/// `analyze dreamchecker` on the native checker: the files under the front end's ids, the preprocessor's warnings, then the checks.
///
/// Every diagnostic is registered on a context of its own (no config, nothing printed) and then onto `context` in the same order,
/// so what a run found is data apart from the config. In the daemon the last run is kept ([`Resident`]) with the front end revision
/// it read:
///
/// * a request whose front end is that revision (the hosted front end returns the remembered one when no source changed)
///   registers its diagnostics again;
/// * a request whose front end is a later revision with the same declarations (an edit inside bodies, lines added or removed)
///   moves the kept run to it (`dreamchecker_delta`, `Kept::update`): only the changed bodies are walked again, and the override
///   and call-tree passes only when a walk changed what they read;
/// * anything else (a declaration added, removed or changed, no delta: more than 256 files) computes a new run, its per-proc
///   results from the query store.
///
/// `DQ_DREAMCHECKER_VERIFY=1` computes every moved run again from scratch (no store) and reports any difference (debug tooling).
pub fn check(dme: &Path, context: &dreammaker::Context, checks: bool, cli: bool, threads: usize) -> Result<(), String> {
    let trace = dq_hostio::var_os("DQ_ANALYZE_PARSE_TRACE").is_some();
    let started = std::time::Instant::now();
    let cpu0 = dq_analyze::util::cpu_ms();
    let front = crate::analysis_tree::front(dme)?;
    let front_time = started.elapsed();
    let front_cpu = dq_analyze::util::cpu_ms().saturating_sub(cpu0);
    if trace {
        dq_hostio::out(false, format_args!("dreamchecker: front end {front_time:.1?} (built {:.1?})", front.built), true);
    }
    let hosted = crate::daemon::hosting();
    let mut slot = RESIDENT.lock().unwrap_or_else(|e| e.into_inner());
    let kept = slot.take().filter(|r| hosted && r.dme == dme && r.checks == checks);
    let resident = match kept {
        Some(r) if r.frontend.issuance().matches(&front.frontend) => {
            if trace {
                dq_hostio::out(false, format_args!("dreamchecker: front end revision unchanged, {} diagnostics kept", r.diagnostics.len()), true);
            }
            r
        }
        Some(r) => match moved(dme, &front, r, threads, trace) {
            Ok(r) => r,
            Err(why) => {
                dq_hostio::out(false, format_args!("dreamchecker: computing a new run ({why})"), true);
                computed(&front, dme, checks, threads, trace, started, false)
            }
        },
        None => computed(&front, dme, checks, threads, trace, started, false),
    };
    if trace {
        if let Some(k) = &resident.kept {
            dq_hostio::out(false, format_args!("dreamchecker: kept {}", k.stats()), true);
        }
    }
    let replay_started = std::time::Instant::now();
    replay(context, &resident.files, &resident.diagnostics, resident.bodies, checks, cli);
    let replayed = replay_started.elapsed();
    if trace {
        let total = started.elapsed();
        let cpu = dq_analyze::util::cpu_ms().saturating_sub(cpu0);
        dq_hostio::out(
            false,
            format_args!(
                "dreamchecker: done at {total:.1?}: front end {front_time:.1?} (process cpu {front_cpu} ms), checker {:.1?} (process cpu {} ms; registering {} diagnostics {replayed:.1?}); {}",
                total.saturating_sub(front_time),
                cpu.saturating_sub(front_cpu),
                resident.diagnostics.len(),
                dq_analyze::incr::stats()
            ),
            true,
        );
    }
    if hosted {
        *slot = Some(resident);
    }
    Ok(())
}

/// Registers a run's files and diagnostics on `context`, printing what the checker prints on the way under `cli`.
fn replay(context: &dreammaker::Context, files: &[std::path::PathBuf], diagnostics: &[Diag], bodies: usize, checks: bool, cli: bool) {
    for f in files {
        context.register_file(f);
    }
    if cli {
        dq_hostio::out(false, format_args!("parsed {bodies}/{bodies} proc bodies (100%)"), true);
        if checks {
            dreamchecker::native::print_sections();
        }
    }
    context.register_errors(diagnostics.iter().map(Diag::error));
}

/// The hints' diagnostics at `sites`' places.
fn hint_diags(hints: &[Precedes], sites: &FrontSites<'_>) -> Vec<Diag> {
    let site = sites.site();
    hints.iter().map(|h| Diag::of(&h.error(&*site))).collect()
}

/// A new run over `front`: every result computed, the per-proc ones from the query store (`fresh`: computed, no store).
fn computed(front: &Front, dme: &Path, checks: bool, threads: usize, trace: bool, started: std::time::Instant, fresh: bool) -> Resident {
    let own = dreammaker::Context::default();
    front.files_ctx.clone_file_list().for_each(|p| {
        own.register_file(p);
    });
    let mut ids = front.ids.clone();
    let mut place = |path: &str, line: usize, column: usize| {
        let file = *ids.entry(Arc::from(path)).or_insert_with(|| own.register_file(&front.registered(path)));
        Location { file, line: line as u32, column: column.min(u16::MAX as usize) as u16 }
    };
    let macro_diags: Vec<Diag> = crate::analysis_tree::macro_warnings(&front.frontend, front.initial.clone(), &mut place).iter().map(Diag::of).collect();
    if trace {
        dq_hostio::out(false, format_args!("dreamchecker: preprocessor warnings at {:.1?}", started.elapsed()), true);
    }
    let (model, hints, kept, bodies) = with_input(front, |input, hints, stats, store| {
        let kept = checks.then(|| match fresh {
            true => Kept::compute(&input, &dreamchecker::native::Compute { threads }, threads),
            false => Kept::compute(&input, store, threads),
        });
        (input.model, hints, kept, stats.bodies)
    });
    let sites = FrontSites { frontend: &front.frontend, ids: &front.ids };
    let mut diagnostics = macro_diags.clone();
    diagnostics.extend(hint_diags(&hints, &sites));
    if let Some(k) = &kept {
        diagnostics.extend(k.diagnostics());
    }
    let mut files = Vec::new();
    own.clone_file_list().for_each(|p| files.push(p.to_path_buf()));
    Resident {
        dme: dme.to_path_buf(),
        frontend: front.frontend.clone(),
        checks,
        ids: front.ids.clone(),
        files,
        macro_diags,
        model,
        hints,
        kept,
        bodies,
        diagnostics,
    }
}

/// `r` moved to `front`'s revision (see [`check`]), or why it cannot be.
fn moved(dme: &Path, front: &Front, mut r: Resident, threads: usize, trace: bool) -> Result<Resident, String> {
    let t = std::time::Instant::now();
    let (old, new): (&ColdFrontend, &ColdFrontend) = (&r.frontend, &front.frontend);
    let delta = match new.delta.as_ref() {
        Some(d) if d.base == old.revision => d.clone(),
        _ => crate::daemon::hosted_changes_since(dme, &crate::analysis_tree::front_defines(), old.revision)
            .ok_or_else(|| format!("no delta from revision {} to {}", old.revision, new.revision))?,
    };
    if delta.revision != new.revision {
        return Err(format!("the delta reaches revision {}, not {}", delta.revision, new.revision));
    }
    if r.ids != front.ids {
        return Err("the files differ".into());
    }
    let edit = crate::dreamchecker_delta::Edit::new(old, new, &delta, &r.ids)?;
    let mut macro_diags = std::mem::take(&mut r.macro_diags);
    for d in &mut macro_diags {
        let mut ok = true;
        d.map_locations(&mut |l| ok &= edit.relocate(l));
        if !ok {
            return Err("a preprocessor warning sits on an edited line".into());
        }
    }
    let set_up = t.elapsed();
    let mut model = std::mem::take(&mut r.model);
    let all_moved = {
        use rayon::prelude::*;
        model.types.par_iter_mut().with_min_len(256).map(|ty| ty.map_places(&|w| edit.remap(w))).reduce(|| true, |a, b| a & b)
    };
    if !all_moved {
        return Err("a declaration's place cannot be moved".into());
    }
    let mut hints = std::mem::take(&mut r.hints);
    if !hints.iter_mut().all(|h| h.map_places(&|w| edit.remap(w))) {
        return Err("a hint's place cannot be moved".into());
    }
    let remapped = t.elapsed();
    let sites = FrontSites { frontend: new, ids: &front.ids };
    let arena = BodyArena::new_typed(new, |_| true);
    let bodies = FrontBodies { frontend: new, arena: &arena, parsed: (0..new.bodies.len()).map(|_| std::sync::OnceLock::new()).collect() };
    let input = CheckerInput { model, bodies: &bodies, sites: &sites };
    let mut updated = None;
    let (mut named, mut walked) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
    if let Some(kept) = r.kept.as_mut() {
        let lap = std::time::Instant::now();
        let occurrences = kept.body_occurrences();
        let changed: Vec<usize> = (0..occurrences.len()).filter(|&i| edit.body_changed(occurrences[i] as usize)).collect();
        let shifts: Vec<isize> = occurrences.iter().map(|&b| edit.shift(b as usize)).collect();
        named = lap.elapsed();
        let lap = std::time::Instant::now();
        updated = Some(kept.update(&input, &changed, &|i| shifts.get(i).copied().unwrap_or(0), &|l| edit.relocate(l), threads)?);
        walked = lap.elapsed();
    }
    let model = input.model;
    let mut diagnostics = macro_diags.clone();
    diagnostics.extend(hint_diags(&hints, &sites));
    if let Some(k) = &r.kept {
        diagnostics.extend(k.diagnostics());
    }
    if trace {
        dq_hostio::out(
            false,
            format_args!(
                "dreamchecker: moved the kept run from revision {} to {} in {:.1?} (set up {:.1?}, places {:.1?}, bodies named {:.1?}, update {:.1?}; {} edited files; {:?})",
                old.revision,
                new.revision,
                t.elapsed(),
                set_up,
                remapped.saturating_sub(set_up),
                named,
                walked,
                edit.files(),
                updated.unwrap_or_default()
            ),
            true,
        );
    }
    let moved = Resident { frontend: front.frontend.clone(), macro_diags, model, hints, diagnostics, ..r };
    if dq_hostio::var_os("DQ_DREAMCHECKER_VERIFY").is_some() {
        let again = computed(front, dme, moved.checks, threads, false, std::time::Instant::now(), true);
        let same = again.files == moved.files && again.diagnostics == moved.diagnostics;
        dq_hostio::out(
            false,
            format_args!(
                "dreamchecker verify: the moved run {} the run computed again ({} and {} diagnostics)",
                if same { "equals" } else { "DIFFERS from" },
                moved.diagnostics.len(),
                again.diagnostics.len()
            ),
            true,
        );
        if !same {
            for (i, (a, b)) in moved.diagnostics.iter().zip(&again.diagnostics).enumerate().filter(|(_, (a, b))| a != b).take(5) {
                dq_hostio::out(false, format_args!("dreamchecker verify: #{i}: moved {a:?}\n  computed {b:?}"), true);
            }
            return Ok(again);
        }
    }
    Ok(moved)
}

/// Registers [`check`] as `analyze dreamchecker`'s checker.
pub fn register_native_checker() {
    dq_analyze::dreamchecker::register_native(check);
}
