//! Whole-stage early cutoff on the general path (doc/incremental_core.md, migration plan).
//!
//! A stage's output is a query value: when every input it read equals the input of a retained
//! earlier output, that output is the answer and the stage does not run. Inputs are compared as
//! versions, never as edit kinds: the answer table's version (`QueryDb::answers_version`: tree,
//! answer world, resource searches), the expanded program outside procedure bodies with every
//! source position (`declaration_inputs`), and the stage's own configuration. A request that
//! reuses a stage keeps the claims its earlier output holds in the stage's stores (the request
//! does not publish those stores), so nothing it reused is released.
//!
//! The retained products follow the session's publication protocol: a request reads the last
//! successfully published products and its own become visible only when it publishes.
use std::sync::{Arc, Mutex};

/// Products of the initializer stage (initializer lowering, class projection, declaration
/// warnings and modified-instance default seeds).
pub(crate) struct InitializerProducts {
    /// The stage's inputs other than answers and positions (`declaration_text`, configuration).
    pub key: u128,
    /// Where the products' source positions were taken (debug origins and warning locations are the only positional
    /// parts of the products): a later revision whose positions differ only in the files its delta names moves them
    /// (`place`) instead of running the stage.
    pub positions: Positions,
    pub units: Vec<crate::initializer_lowering::LoweredInitializerUnit>,
    pub projection: crate::class_projection::ClassProjection,
    /// Initializer and callable warnings (local warnings are per body and always recomputed).
    pub warnings: Vec<crate::initializer_policy::warnings::InitializerWarning>,
    pub modified_defaults: Vec<(
        dm_ir::SymRef,
        dm_codegen_byond::lower_resolver::CapturedModifiedInstance,
        crate::debug_sources::DebugOrigins,
    )>,
}

/// The source positions of a set of initializer products (piece 15, doc/incremental_core.md).
#[derive(Clone)]
pub(crate) struct Positions {
    /// The front end revision the positions belong to.
    revision: u64,
    /// `declaration_positions` of that revision when the stage ran there; None for positions moved by a delta (only a
    /// delta from `revision` moves them again).
    digest: Option<u128>,
    /// The revision's source files (the old text of a file the next delta names).
    files: Arc<[dm_tree::frontend::SourceFile]>,
    /// For each semantic path a positional entry names, its file and the entries that name it.
    index: Arc<std::collections::HashMap<Arc<str>, PathEntries>>,
}

#[derive(Default)]
struct PathEntries {
    file: Option<dm_ir::FileId>,
    units: Vec<u32>,
    warnings: Vec<u32>,
    defaults: Vec<u32>,
}

impl Positions {
    /// The positions of products the stage just produced on `frontend`.
    pub(crate) fn capture(
        frontend: &dm_tree::frontend::ColdFrontend,
        executor: &dm_exec::BuildExecutor,
        units: &[crate::initializer_lowering::LoweredInitializerUnit],
        warnings: &[crate::initializer_policy::warnings::InitializerWarning],
        defaults: &[(
            dm_ir::SymRef,
            dm_codegen_byond::lower_resolver::CapturedModifiedInstance,
            crate::debug_sources::DebugOrigins,
        )],
    ) -> Self {
        let _timer = dm_profile::detail_timer("init.positions.capture");
        let mut index: std::collections::HashMap<Arc<str>, PathEntries> = Default::default();
        let mut note = |path: &Arc<str>, push: &mut dyn FnMut(&mut PathEntries)| {
            let entries = index.entry(Arc::clone(path)).or_default();
            push(entries);
        };
        for (at, unit) in units.iter().enumerate() {
            let mut last: Option<&Arc<str>> = None;
            for entry in &unit.debug_origins.entries {
                if last.is_some_and(|path| Arc::ptr_eq(path, &entry.semantic_path) || **path == *entry.semantic_path) {
                    continue;
                }
                last = Some(&entry.semantic_path);
                note(&entry.semantic_path, &mut |entries| {
                    if entries.units.last() != Some(&(at as u32)) {
                        entries.units.push(at as u32)
                    }
                });
            }
        }
        for (at, warning) in warnings.iter().enumerate() {
            if warning.location.line.is_some() {
                note(&warning.location.semantic_path, &mut |entries| entries.warnings.push(at as u32));
            }
        }
        for (at, (_, _, origins)) in defaults.iter().enumerate() {
            for entry in &origins.entries {
                note(&entry.semantic_path, &mut |entries| {
                    if entries.defaults.last() != Some(&(at as u32)) {
                        entries.defaults.push(at as u32)
                    }
                });
            }
        }
        // Each semantic path's file, through the include occurrences (one pass at a stage run).
        let by_path: std::collections::HashMap<&std::path::Path, dm_ir::FileId> =
            frontend.files.iter().map(|file| (file.path.as_path(), file.id)).collect();
        for occurrence in frontend.plan.occurrences.iter() {
            if let Some(entries) = index.get_mut(&occurrence.semantic_path) {
                if entries.file.is_none() {
                    entries.file = by_path.get(occurrence.path.as_path()).copied();
                }
            }
        }
        Self {
            revision: frontend.revision,
            digest: Some(declaration_positions(frontend, executor)),
            files: Arc::clone(&frontend.files),
            index: Arc::new(index),
        }
    }
}

/// Lines of one file mapped from its previous text to its current one: the lines of the equal head keep their number,
/// the lines of the equal tail move by the change in line count, a line in between has no place.
struct LineMap {
    head: usize,
    tail_from: usize,
    shift: i64,
}
impl LineMap {
    fn of(old: &dm_tree::frontend::SourceFile, new: &dm_tree::frontend::SourceFile) -> Self {
        Self::of_text((old.text.as_str(), &old.line_starts), (new.text.as_str(), &new.line_starts))
    }
    fn of_text(old: (&str, &[usize]), new: (&str, &[usize])) -> Self {
        let (a, b) = (old.0.as_bytes(), new.0.as_bytes());
        let common = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        let rest = a.len().min(b.len()) - common;
        let tail = a.iter().rev().zip(b.iter().rev()).take(rest).take_while(|(x, y)| x == y).count();
        // 1-based line `l` covers [starts[l-1], starts[l]); a head line ends (its newline included) inside the common head.
        let starts = old.1;
        let head = starts.partition_point(|&start| start <= common).saturating_sub(1);
        // A tail line starts inside the common tail.
        let tail_start = a.len() - tail;
        let first_tail = starts.partition_point(|&start| start < tail_start) + 1;
        Self { head, tail_from: first_tail, shift: new.1.len() as i64 - old.1.len() as i64 }
    }
    fn line(&self, line: usize) -> Option<usize> {
        if line <= self.head {
            Some(line)
        } else if line >= self.tail_from {
            usize::try_from(line as i64 + self.shift).ok()
        } else {
            None
        }
    }
}

/// The retained products placed at `frontend`'s positions: as they are when the positions are the products' own, moved
/// when `frontend`'s delta starts at the products' revision and every positional entry of the files it names keeps its
/// line, else None (the stage runs). Proportional to the files the delta names and the entries in them.
pub(crate) fn place(
    products: Arc<InitializerProducts>,
    frontend: &dm_tree::frontend::ColdFrontend,
    executor: &dm_exec::BuildExecutor,
) -> Option<(Arc<InitializerProducts>, Placed)> {
    let _timer = dm_profile::detail_timer("init.positions.place");
    let positions = &products.positions;
    if positions.revision == frontend.revision && Arc::ptr_eq(&positions.files, &frontend.files) {
        return Some((products, Placed::Same));
    }
    let Some(delta) = frontend.delta.as_ref().filter(|delta| delta.base == positions.revision) else {
        // No delta from the products' revision: the positions are compared whole.
        let same = positions.digest.is_some_and(|digest| digest == declaration_positions(frontend, executor));
        crate::daemon_eprintln!(
            "native init positions: no delta from revision {} (revision {}); compared whole: {}",
            positions.revision,
            frontend.revision,
            if same { "equal" } else { "differ" }
        );
        if !same {
            return None;
        }
        let mut moved = clone_products(&products);
        moved.positions.revision = frontend.revision;
        moved.positions.files = Arc::clone(&frontend.files);
        return Some((Arc::new(moved), Placed::Same));
    };
    let mut moved: Option<InitializerProducts> = None;
    let (mut units, mut warnings, mut defaults, mut lines) = (0usize, 0usize, 0usize, 0usize);
    for path in &delta.files {
        let Some(entries) = positions.index.get(path) else {
            continue;
        };
        let file = entries.file?;
        let (old, new) = (positions.files.get(file.index())?, frontend.files.get(file.index())?);
        if old.path != new.path {
            return None;
        }
        if old.text.as_str() == new.text.as_str() {
            // A file named for its macro environment alone: its lines are where they were.
            continue;
        }
        let map = LineMap::of(old, new);
        let products = moved.get_or_insert_with(|| clone_products(&products));
        let mut place_line = |line: u32| -> Option<u32> {
            let placed = u32::try_from(map.line(line as usize)?).ok()?;
            lines += usize::from(placed != line);
            Some(placed)
        };
        for &at in &entries.units {
            units += 1;
            for entry in &mut products.units.get_mut(at as usize)?.debug_origins.entries {
                if *entry.semantic_path == **path {
                    entry.line = place_line(entry.line)?;
                }
            }
        }
        for &at in &entries.warnings {
            warnings += 1;
            let location = &mut products.warnings.get_mut(at as usize)?.location;
            if let Some(line) = location.line.as_mut() {
                *line = place_line(u32::try_from(*line).ok()?)? as usize;
            }
        }
        for &at in &entries.defaults {
            defaults += 1;
            for entry in &mut products.modified_defaults.get_mut(at as usize)?.2.entries {
                if *entry.semantic_path == **path {
                    entry.line = place_line(entry.line)?;
                }
            }
        }
    }
    crate::daemon_eprintln!(
        "native init positions: delta {} -> {} names {} files; moved {} units, {} warnings, {} default seeds ({} lines placed again)",
        delta.base,
        delta.revision,
        delta.files.len(),
        units,
        warnings,
        defaults,
        lines
    );
    let mut placed = moved.unwrap_or_else(|| clone_products(&products));
    placed.positions.revision = frontend.revision;
    placed.positions.digest = None;
    placed.positions.files = Arc::clone(&frontend.files);
    Some((Arc::new(placed), Placed::Moved { units, warnings, defaults }))
}

/// How `place` placed the products.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placed {
    Same,
    Moved { units: usize, warnings: usize, defaults: usize },
}

fn clone_products(products: &InitializerProducts) -> InitializerProducts {
    InitializerProducts {
        key: products.key,
        positions: products.positions.clone(),
        units: products.units.clone(),
        projection: products.projection.clone(),
        warnings: products.warnings.clone(),
        modified_defaults: products.modified_defaults.clone(),
    }
}

/// `DMB_INIT_VERIFY`: the positional parts of products placed by `place` against the same parts of the products the stage
/// produced in full (the first difference, or None).
pub(crate) fn positions_differ(placed: &InitializerProducts, full: &InitializerProducts) -> Option<String> {
    if placed.units.len() != full.units.len() {
        return Some(format!("{} units placed, {} in full", placed.units.len(), full.units.len()));
    }
    for (at, (a, b)) in placed.units.iter().zip(&full.units).enumerate() {
        if a.write_ordinals != b.write_ordinals || a.debug_origins != b.debug_origins {
            return Some(format!("unit {at}: {:?} placed, {:?} in full", a.debug_origins.entries.first(), b.debug_origins.entries.first()));
        }
    }
    if placed.warnings.len() != full.warnings.len() {
        return Some(format!("{} warnings placed, {} in full", placed.warnings.len(), full.warnings.len()));
    }
    for (at, (a, b)) in placed.warnings.iter().zip(&full.warnings).enumerate() {
        if a.source_ordinal != b.source_ordinal
            || a.location.semantic_path != b.location.semantic_path
            || a.location.line != b.location.line
            || a.name != b.name
        {
            return Some(format!("warning {at}: {:?} placed, {:?} in full", a.location.line, b.location.line));
        }
    }
    if placed.modified_defaults.len() != full.modified_defaults.len() {
        return Some(format!(
            "{} default seeds placed, {} in full",
            placed.modified_defaults.len(),
            full.modified_defaults.len()
        ));
    }
    for (at, (a, b)) in placed.modified_defaults.iter().zip(&full.modified_defaults).enumerate() {
        if a.0 != b.0 || a.2 != b.2 {
            return Some(format!("default seed {at}: {:?} placed, {:?} in full", a.2.entries.first(), b.2.entries.first()));
        }
    }
    None
}

#[derive(Clone, Default)]
struct Products {
    /// The answer table's version when the request that left these products published: every
    /// answer its stages read is still the same exactly when the current version equals it.
    answers: Option<u128>,
    initializers: Option<Arc<InitializerProducts>>,
}
type Pending = Arc<Mutex<Products>>;

/// Session owner of the last published stage products.
pub(crate) struct StageProducts {
    publication: Arc<dm_session::ArtifactPublication<Pending>>,
}
impl Default for StageProducts {
    fn default() -> Self {
        Self {
            publication: Arc::new(Default::default()),
        }
    }
}
impl StageProducts {
    pub(crate) fn for_request(&self, publishable: bool) -> Arc<StageAttempt> {
        let previous = self
            .publication
            .with_published(|products| {
                products.lock().unwrap_or_else(|error| error.into_inner()).clone()
            })
            .unwrap_or_default();
        let current: Pending = Default::default();
        let attempt = if publishable {
            self.publication.begin(Arc::clone(&current))
        } else {
            self.publication.begin_ephemeral(Arc::clone(&current))
        };
        Arc::new(StageAttempt {
            previous,
            current,
            attempt,
        })
    }
}

/// One request's view: the products it may reuse and the products it leaves behind.
pub(crate) struct StageAttempt {
    previous: Products,
    current: Pending,
    attempt: dm_session::ArtifactAttempt<Pending>,
}
impl StageAttempt {
    /// The retained initializer products, when their inputs other than answers had version
    /// `key` and the answer table now has the version it had when they were published.
    pub(crate) fn initializers(
        &self,
        key: u128,
        answers: Option<u128>,
    ) -> Option<Arc<InitializerProducts>> {
        if answers.is_none() || self.previous.answers != answers {
            return None;
        }
        self.previous
            .initializers
            .as_ref()
            .filter(|products| products.key == key)
            .cloned()
    }
    pub(crate) fn keep_initializers(&self, products: Arc<InitializerProducts>) {
        self.current
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .initializers = Some(products);
    }
    /// Called only after the request published successfully, with the answer table's version
    /// at that point.
    pub(crate) fn publish_successful(&self, answers: Option<u128>) -> bool {
        self.current
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .answers = answers;
        self.attempt.publish_successful()
    }
}

/// Version of what a declaration-level stage reads from the frontend apart from positions: the file roster and the
/// expanded text outside procedure bodies (declarations, initializer expressions). Body text is excluded, so an edit
/// inside a body keeps the version. Positions are apart (`declaration_positions`, read only when the products' positions
/// cannot be placed by the front end's delta, `place`): text that moved from one file to another moves a positional
/// entry into a line `place` cannot map, and an entry-free declaration's file is not read by the stage.
pub(crate) fn declaration_text(frontend: &dm_tree::frontend::ColdFrontend) -> u128 {
    use xxhash_rust::xxh3::Xxh3;
    let _timer = dm_profile::detail_timer("stage_reuse.declaration_text");
    let text = frontend.expanded.text.as_str().as_bytes();
    let mut spans: Vec<(usize, usize)> = frontend
        .bodies
        .iter()
        .map(|body| {
            let span = body.expanded_span.range();
            let start = span.start.min(text.len());
            (start, span.end.min(text.len()).max(start))
        })
        .collect();
    spans.sort_unstable();
    let mut outside = Xxh3::new();
    outside.update(b"dm-declaration-text-v1\0");
    for file in frontend.files.iter() {
        outside.update(file.path.as_os_str().as_encoded_bytes());
        outside.update(&[0, u8::from(file.captured)]);
    }
    let mut through = 0usize;
    for (start, end) in spans {
        if start >= through {
            outside.update(&((start - through) as u64).to_le_bytes());
            outside.update(&text[through..start]);
        }
        outside.update(b"\0body\0");
        through = through.max(end);
    }
    outside.update(&text[through.min(text.len())..]);
    outside.digest128()
}

/// Every expanded line's source position (region, file, line), which fixes the debug line and the warning location of
/// each declaration: one row per expanded origin, without byte offsets (an edit inside a body that keeps its line count
/// moves bytes, not lines). Paths are hashed once per distinct owner.
pub(crate) fn declaration_positions(
    frontend: &dm_tree::frontend::ColdFrontend,
    executor: &dm_exec::BuildExecutor,
) -> u128 {
    use xxhash_rust::xxh3::Xxh3;
    let _timer = dm_profile::detail_timer("stage_reuse.declaration_positions");
    let origins = &frontend.expanded.origins;
    const CHUNK: usize = 16 * 1024;
    let starts: Vec<usize> = (0..origins.len()).step_by(CHUNK).collect();
    let positions: Vec<u128> = executor.install(|| {
        use rayon::prelude::*;
        starts
            .par_iter()
            .map(|&start| {
                let end = (start + CHUNK).min(origins.len());
                let mut paths: std::collections::HashMap<usize, u64> = Default::default();
                let mut rows = Vec::with_capacity((end - start) * 32);
                for index in start..end {
                    let Some(origin) = origins.get(index) else {
                        break;
                    };
                    let path = *paths
                        .entry(Arc::as_ptr(origin.origin.path) as usize)
                        .or_insert_with(|| {
                            xxhash_rust::xxh3::xxh3_64(
                                origin.origin.path.as_os_str().as_encoded_bytes(),
                            )
                        });
                    rows.extend_from_slice(&(origin.region as u64).to_le_bytes());
                    rows.extend_from_slice(&path.to_le_bytes());
                    rows.extend_from_slice(&(origin.origin.output_line as u64).to_le_bytes());
                    rows.extend_from_slice(&(origin.origin.source_line as u64).to_le_bytes());
                }
                xxhash_rust::xxh3::xxh3_128(&rows)
            })
            .collect()
    });
    let mut digest = Xxh3::new();
    digest.update(b"dm-declaration-positions-v1\0");
    digest.update(&(origins.len() as u64).to_le_bytes());
    for chunk in positions {
        digest.update(&chunk.to_le_bytes());
    }
    digest.digest128()
}

#[cfg(test)]
mod tests {
    use super::LineMap;

    fn starts(text: &str) -> Vec<usize> {
        std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1)).collect()
    }
    fn map(old: &str, new: &str) -> LineMap {
        LineMap::of_text((old, &starts(old)), (new, &starts(new)))
    }
    fn line_of(text: &str, needle: &str) -> usize {
        let at = text.find(needle).unwrap();
        starts(text).partition_point(|&start| start <= at)
    }

    #[test]
    fn lines_before_and_after_an_edit_keep_their_place_and_lines_inside_it_have_none() {
        let old = "/a\n\tvar/x = 1\n/a/proc/p()\n\treturn 1\n/a/proc/q()\n\treturn 2\n/b\n\tvar/y = 2\n";
        // One line added inside p's body: every later line moves down by one.
        let new = old.replace("\treturn 1\n", "\tvar/g = 0\n\treturn 1\n");
        let lines = map(old, &new);
        for needle in ["var/x", "/a/proc/p()"] {
            assert_eq!(lines.line(line_of(old, needle)), Some(line_of(&new, needle)), "{needle}");
        }
        for needle in ["/a/proc/q()", "var/y"] {
            assert_eq!(lines.line(line_of(old, needle)), Some(line_of(&new, needle)), "{needle}");
        }
        assert_eq!(lines.line(line_of(old, "return 1")), None, "the edited line has no place");
        // Lines removed: the later lines move up.
        let shorter = old.replace("/a/proc/q()\n\treturn 2\n", "");
        let lines = map(old, &shorter);
        assert_eq!(lines.line(line_of(old, "var/y")), Some(line_of(&shorter, "var/y")));
        assert_eq!(lines.line(line_of(old, "var/x")), Some(line_of(&shorter, "var/x")));
        // An edit that keeps the line count: every line outside it is where it was.
        let same = old.replace("return 1", "return 7");
        let lines = map(old, &same);
        assert_eq!(lines.line(line_of(old, "var/y")), Some(line_of(&same, "var/y")));
        assert_eq!(lines.line(line_of(old, "return 1")), None);
        // A file without a final newline, edited on its first line.
        let lines = map("a\nb\nc", "aa\nb\nc");
        assert_eq!((lines.line(1), lines.line(2), lines.line(3)), (None, Some(2), Some(3)));
    }
}
