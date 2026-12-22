//! Immutable lexical preparation separated from ordered directive interpretation.
//!
//! Preparation never interprets conditional state or discovers includes. Callers
//! supply already captured sources; a later directive walk decides which are used.
use super::canonical_path;
#[cfg(test)]
use crate::logical_lines;
use crate::{strip_source_comments, SourceText};
use dm_syntax::Span;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Recognize a literal include candidate from an already prepared logical line.
/// Candidate discovery does not evaluate whether the directive is active.
pub fn literal_include_path(line: &str) -> Option<PathBuf> {
    let directive = line.trim_start().strip_prefix('#')?;
    let (word, operand) = crate::split_word(directive.trim_start());
    if word != "include" {
        return None;
    }
    super::literal_include_path(operand)
}

#[derive(Clone, Debug)]
pub struct PreparedLine {
    pub source_span: Span,
    pub source_line: usize,
    pub source_lines: usize,
    pub text: SourceText,
}

/// Prepared bytes and locations are constructed together and cannot be replaced
/// independently. Text is decoded by the capture boundary before preparation.
#[derive(Clone, Debug)]
pub struct PreparedSource {
    content_hash: std::sync::OnceLock<u128>,
    original: SourceText,
    line_starts: Arc<[usize]>,
    lines: prepared_lines::LineStorage,
    directives: directive_index::DirectiveIndex,
}
/// Borrowed allocation exposure; no serialization or lexical interpretation.
pub enum PreparedSourceStorage<'a> {
    Buffer { address: usize, bytes: usize },
    String(&'a String),
    Macro(&'a crate::Macro),
}
impl PreparedSource {
    pub fn visit_storage(&self, mut visit: impl FnMut(PreparedSourceStorage<'_>)) {
        self.lines.visit_storage(&mut visit);
        self.directives.visit_storage(&mut visit);
    }

    pub fn new(original: Arc<str>) -> Self {
        Self::from_text(original.into())
    }
    /// Consume the decoded source allocation without copying its payload.
    pub fn from_text(original: SourceText) -> Self {
        let mut starts = vec![0];
        starts.extend(
            original
                .bytes()
                .enumerate()
                .filter_map(|(offset, byte)| (byte == b'\n').then_some(offset + 1)),
        );
        // The comment-blanked copy is planning scratch: a line that comments do not touch is viewed from `original`, and
        // only lines that changed are copied into `changed`, so no per-file copy outlives the plan.
        let stripped = strip_source_comments(&original);
        let uncommented: &str = &stripped;
        let logical = crate::logical_arena::plan(uncommented);
        // Pass one copies the lines comments touched; pass two builds views over the finished arenas.
        let mut changed = String::new();
        let mut changed_ranges: Vec<Option<std::ops::Range<usize>>> =
            Vec::with_capacity(logical.lines.len());
        for line in &logical.lines {
            let touched = !line.transformed && uncommented[line.range.clone()] != original[line.range.clone()];
            changed_ranges.push(touched.then(|| {
                let start = changed.len();
                changed.push_str(&uncommented[line.range.clone()]);
                start..changed.len()
            }));
        }
        let changed = (!changed.is_empty()).then(|| SourceText::from(changed));
        let mut changed_ranges = changed_ranges.into_iter();
        let transformed =
            (!logical.transformed.is_empty()).then(|| SourceText::from(logical.transformed));
        let mut source_line = 0;
        let lines =
            prepared_lines::LineStorage::from_lines(logical.lines.into_iter().map(|logical| {
                let first = source_line;
                source_line += logical.source_lines;
                let changed_range = changed_ranges.next().expect("one entry per logical line");
                PreparedLine {
                    source_span: Span::new(
                        starts[first],
                        starts.get(source_line).copied().unwrap_or(original.len()),
                    ),
                    source_line: first + 1,
                    source_lines: logical.source_lines,
                    text: if logical.transformed {
                        transformed
                            .as_ref()
                            .expect("transformed logical line has arena bytes")
                            .view(logical.range)
                    } else {
                        match changed_range {
                            Some(range) => changed
                                .as_ref()
                                .expect("changed lines have arena bytes")
                                .view(range),
                            None => original.view(logical.range),
                        }
                    },
                }
            }));
        let directives = directive_index::DirectiveIndex::new(lines.view());
        Self {
            content_hash: Default::default(),
            directives,
            original,
            line_starts: starts.into(),
            lines,
        }
    }
    /// Identity of the decoded text, independent of path and checkout.
    pub fn content_hash(&self) -> u128 {
        *self.content_hash.get_or_init(|| xxhash_rust::xxh3::xxh3_128(self.original.as_str().as_bytes()))
    }
    pub fn original(&self) -> &SourceText {
        &self.original
    }
    /// The preparation of the text apart from the text itself (the logical lines, and the comment-stripped and joined line
    /// arenas they view), for a stored prepared input (`from_layout`). `None` when a line views storage this cannot name.
    pub fn encode_layout(&self) -> Option<Vec<u8>> {
        let mut out = LAYOUT_MAGIC.to_vec();
        let lines = self.lines.view();
        // The other arenas the lines view, in first-use order.
        let mut arenas: Vec<SourceText> = Vec::new();
        let mut rows = Vec::with_capacity(lines.len());
        for line in lines.iter() {
            let (arena, range) = match line.text.range_in(&self.original) {
                Some(range) => (0, range),
                None => {
                    let at = match arenas.iter().position(|arena| line.text.range_in(arena).is_some()) {
                        Some(at) => at,
                        None => {
                            arenas.push(line.text.whole_storage());
                            arenas.len() - 1
                        }
                    };
                    (at + 1, line.text.range_in(&arenas[at])?)
                }
            };
            rows.push((line.source_span, line.source_line, line.source_lines, arena, range));
        }
        layout::var(&mut out, arenas.len() as u64);
        for arena in &arenas {
            layout::var(&mut out, arena.len() as u64);
            out.extend_from_slice(arena.as_bytes());
        }
        layout::var(&mut out, rows.len() as u64);
        for (span, line, count, arena, range) in rows {
            for value in [span.start, span.end, line, count, arena, range.start, range.end] {
                layout::var(&mut out, value as u64);
            }
        }
        Some(out)
    }
    /// The preparation `encode_layout` wrote for this exact text: equal to `from_text(original)`. `None` for bytes that do not
    /// describe this text (out-of-range views, a short record); the caller then prepares the text.
    pub fn from_layout(original: SourceText, layout: &[u8]) -> Option<Self> {
        let mut input = layout::Input { bytes: layout.strip_prefix(LAYOUT_MAGIC)?, at: 0 };
        let arena_count = input.usize()?;
        if arena_count > 8 {
            return None;
        }
        let mut arenas = vec![original.clone()];
        for _ in 0..arena_count {
            let length = input.usize()?;
            let text = std::str::from_utf8(input.take(length)?).ok()?;
            arenas.push(SourceText::from(text.to_owned()));
        }
        let count = input.usize()?;
        if count > layout.len() {
            return None;
        }
        let mut lines = Vec::with_capacity(count);
        for _ in 0..count {
            let [start, end, line, lines_spanned, arena, from, to] = [(); 7].map(|_| input.usize());
            let (start, end, line, lines_spanned, arena, from, to) =
                (start?, end?, line?, lines_spanned?, arena?, from?, to?);
            let arena = arenas.get(arena)?;
            if start > end || end > original.len() || from > to {
                return None;
            }
            arena.as_str().get(from..to)?;
            lines.push(PreparedLine {
                source_span: Span::new(start, end),
                source_line: line,
                source_lines: lines_spanned,
                text: arena.view(from..to),
            });
        }
        if input.at != input.bytes.len() {
            return None;
        }
        let mut starts = vec![0];
        starts.extend(
            original
                .bytes()
                .enumerate()
                .filter_map(|(offset, byte)| (byte == b'\n').then_some(offset + 1)),
        );
        let lines = prepared_lines::LineStorage::from_lines(lines);
        let directives = directive_index::DirectiveIndex::new(lines.view());
        Some(Self { content_hash: Default::default(), directives, original, line_starts: starts.into(), lines })
    }
    pub fn line_starts(&self) -> &Arc<[usize]> {
        &self.line_starts
    }
    pub(super) fn next_directive(&self, start: usize) -> usize {
        self.directives.next(start)
    }
    pub(crate) fn directive(&self, index: usize) -> Option<&directive_syntax::DirectiveSyntax> {
        self.directives.get(index)
    }
    pub(crate) fn is_include(&self, index: usize) -> bool {
        self.directive(index).is_some_and(|directive| {
            directive
                .parts(
                    self.lines
                        .view()
                        .get(index)
                        .expect("directive index belongs to prepared lines")
                        .text,
                )
                .0
                == "include"
        })
    }
    pub fn lines(&self) -> PreparedLines<'_> {
        self.lines.view()
    }
}

const LAYOUT_MAGIC: &[u8] = b"dm-prepared-layout-v1\0";
mod layout {
    pub(super) fn var(out: &mut Vec<u8>, mut value: u64) {
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                out.push(byte);
                return;
            }
            out.push(byte | 0x80);
        }
    }
    pub(super) struct Input<'a> {
        pub(super) bytes: &'a [u8],
        pub(super) at: usize,
    }
    impl<'a> Input<'a> {
        pub(super) fn take(&mut self, length: usize) -> Option<&'a [u8]> {
            let slice = self.bytes.get(self.at..self.at.checked_add(length)?)?;
            self.at += length;
            Some(slice)
        }
        pub(super) fn usize(&mut self) -> Option<usize> {
            let mut value = 0u64;
            let mut shift = 0;
            loop {
                let byte = *self.bytes.get(self.at)?;
                self.at += 1;
                if shift >= 64 {
                    return None;
                }
                value |= u64::from(byte & 0x7f) << shift;
                if byte & 0x80 == 0 {
                    return usize::try_from(value).ok();
                }
                shift += 7;
            }
        }
    }
}
/// As `shared_prepared`, preparing a text the pool does not hold from its stored layout (`PreparedSource::from_layout`)
/// instead of from the text; a layout that does not describe the text is ignored.
pub fn shared_prepared_from_layout(text: SourceText, layout: &[u8]) -> Arc<PreparedSource> {
    shared_prepared_with(text, |text| {
        PreparedSource::from_layout(text.clone(), layout).unwrap_or_else(|| PreparedSource::from_text(text))
    })
}
/// Prepared sources by exact text, process-wide (the daemon holds one pool for all its sessions). Preparation is a pure
/// function of the decoded text, so two sessions reading the same file (two worktrees, the game and the test variant of one
/// tree) share one `PreparedSource` instead of each holding its own copy of the text, its comment-stripped view and its
/// line tables. The pool is weak: it keeps nothing alive, and a source dies with its last session.
pub fn shared_prepared(text: SourceText) -> Arc<PreparedSource> {
    shared_prepared_with(text, PreparedSource::from_text)
}
fn shared_prepared_with(text: SourceText, prepare: impl FnOnce(SourceText) -> PreparedSource) -> Arc<PreparedSource> {
    const SHARDS: usize = 64;
    struct Shard {
        sources: std::collections::HashMap<u128, std::sync::Weak<PreparedSource>>,
        /// Length at which the shard next drops its dead entries.
        prune_at: usize,
    }
    static POOL: std::sync::OnceLock<Box<[Mutex<Shard>]>> = std::sync::OnceLock::new();
    let pool = POOL.get_or_init(|| {
        (0..SHARDS)
            .map(|_| {
                Mutex::new(Shard {
                    sources: Default::default(),
                    prune_at: 4096,
                })
            })
            .collect()
    });
    let digest = xxhash_rust::xxh3::xxh3_128(text.as_str().as_bytes());
    let shard = &pool[(digest as usize) % SHARDS];
    if let Some(held) = shard
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .sources
        .get(&digest)
        .and_then(std::sync::Weak::upgrade)
    {
        // The digest names the text; the text itself decides.
        if held.original().as_str() == text.as_str() {
            return held;
        }
        return Arc::new(prepare(text));
    }
    let prepared = Arc::new(prepare(text));
    let _ = prepared.content_hash.set(digest);
    let mut shard = shard.lock().unwrap_or_else(|error| error.into_inner());
    shard.sources.insert(digest, Arc::downgrade(&prepared));
    if shard.sources.len() >= shard.prune_at {
        shard.sources.retain(|_, source| source.strong_count() > 0);
        shard.prune_at = (shard.sources.len() * 2).max(4096);
    }
    prepared
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreparationError {
    DuplicatePath(PathBuf),
    WorkerPanicked,
    ExecutorCreation(String),
}

/// One build's immutable preparations. No memo, include policy or filesystem
/// reads are hidden here. Only the supplied captures are prepared.
#[derive(Clone, Debug, Default)]
pub struct PreparedSources {
    sources: BTreeMap<PathBuf, Arc<PreparedSource>>,
}
impl PreparedSources {
    pub fn prepare(
        captures: impl IntoIterator<Item = (PathBuf, Arc<str>)>,
        workers: usize,
    ) -> Result<Self, PreparationError> {
        let executor = dm_exec::BuildExecutor::new(workers)
            .map_err(|error| PreparationError::ExecutorCreation(error.to_string()))?;
        Self::prepare_with_executor(captures, &executor)
    }

    /// Prepare captures on an existing build executor; no nested pool is created.
    pub fn prepare_with_executor(
        captures: impl IntoIterator<Item = (PathBuf, Arc<str>)>,
        executor: &dm_exec::BuildExecutor,
    ) -> Result<Self, PreparationError> {
        let captures = captures
            .into_iter()
            .map(|(path, text)| (canonical_path(&path), text))
            .collect::<Vec<_>>();
        let mut seen = std::collections::BTreeSet::new();
        for (path, _) in &captures {
            if !seen.insert(path.clone()) {
                return Err(PreparationError::DuplicatePath(path.clone()));
            }
        }
        let count = captures.len();
        let worker_count = executor.workers().min(count.max(1));
        let next = AtomicUsize::new(0);
        let outputs = Mutex::new((0..count).map(|_| None).collect::<Vec<_>>());
        let failed = std::sync::atomic::AtomicBool::new(false);
        executor.scope(|scope| {
            for _ in 0..worker_count {
                let captures = &captures;
                let next = &next;
                let outputs = &outputs;
                let failed = &failed;
                scope.spawn(move |_| {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= captures.len() {
                            break;
                        }
                        let prepared = shared_prepared(captures[index].1.clone().into());
                        let Ok(mut outputs) = outputs.lock() else {
                            break;
                        };
                        outputs[index] = Some(prepared);
                    }));
                    if result.is_err() {
                        failed.store(true, Ordering::Relaxed);
                    }
                });
            }
        });
        if failed.load(Ordering::Relaxed) {
            return Err(PreparationError::WorkerPanicked);
        }
        let outputs = outputs
            .into_inner()
            .map_err(|_| PreparationError::WorkerPanicked)?;
        let mut sources = BTreeMap::new();
        for ((path, _), prepared) in captures.into_iter().zip(outputs) {
            sources.insert(path, prepared.ok_or(PreparationError::WorkerPanicked)?);
        }
        Ok(Self { sources })
    }
    /// Admit already-issued immutable preparations without lexing them again.
    /// Paths use the directive pass's access identity; duplicates are rejected
    /// even when both entries reference the same immutable source object.
    pub fn from_prepared(
        captures: impl IntoIterator<Item = (PathBuf, Arc<PreparedSource>)>,
    ) -> Result<Self, PreparationError> {
        let mut sources = BTreeMap::new();
        for (path, prepared) in captures {
            let path = canonical_path(&path);
            if sources.insert(path.clone(), prepared).is_some() {
                return Err(PreparationError::DuplicatePath(path));
            }
        }
        Ok(Self { sources })
    }
    pub fn get(&self, path: &Path) -> Option<Arc<PreparedSource>> {
        self.sources
            .get(path)
            .or_else(|| self.sources.get(&canonical_path(path)))
            .cloned()
    }
    pub fn len(&self) -> usize {
        self.sources.len()
    }
    /// Captured sources in canonical path order.
    pub fn iter(&self) -> impl Iterator<Item = (&PathBuf, &Arc<PreparedSource>)> {
        self.sources.iter()
    }
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }
}

impl crate::SourceProvider for PreparedSources {
    fn read(&self, path: &Path) -> Result<String, String> {
        self.get(path)
            .map(|source| source.original().to_string())
            .ok_or_else(|| format!("source not captured: {}", path.display()))
    }
    fn prepared_source(&self, path: &Path) -> Option<Arc<PreparedSource>> {
        self.get(path)
    }
}

/// Known captures are authoritative immutable input bytes. Includes discovered
/// during directive replay and absent from this set delegate to the source
/// provider and use the identical on-demand preparation algorithm.
type BatchReader<'a> = dyn Fn(&[PathBuf]) -> Vec<Option<Arc<PreparedSource>>> + 'a;
pub struct PreparedSourceProvider<'a, P> {
    batch: Option<&'a BatchReader<'a>>,
    streaming: Option<&'a dyn Fn(&Path) -> Option<Arc<PreparedSource>>>,
    pending: Mutex<BTreeMap<PathBuf,Arc<PreparedSource>>>,
    captures: &'a PreparedSources,
    fallback: &'a P,
    changes: Option<&'a dyn crate::SourceChanges>,
}
impl<'a, P> PreparedSourceProvider<'a, P> {
    pub fn new(captures: &'a PreparedSources, fallback: &'a P) -> Self {
        Self {
            batch: None,
            streaming: None,
            pending: Mutex::default(),
            captures,
            fallback,
            changes: None,
        }
    }
    /// Ordered replay can help complete the next input while parallel readers
    /// acquire the rest of the manifest.
    pub fn with_stream(mut self, get: &'a dyn Fn(&Path) -> Option<Arc<PreparedSource>>) -> Self {
        self.streaming = Some(get);
        self
    }
    pub fn with_batches(mut self, reader: &'a BatchReader<'a>) -> Self {
        self.batch=Some(reader);
        self
    }
    /// Serve the input revision and change log of a query database alongside the captures.
    pub fn with_changes(mut self, changes: &'a dyn crate::SourceChanges) -> Self {
        self.changes = Some(changes);
        self
    }
}
impl<P: crate::SourceProvider> crate::SourceProvider for PreparedSourceProvider<'_, P> {
    fn prefetch_sources(&self, paths:&[PathBuf]) {
        let Some(batch)=self.batch else {return};
        let mut seen=std::collections::HashSet::new();
        let mut pending=self.pending.lock().unwrap_or_else(|e|e.into_inner());
        let missing: Vec<_>=paths.iter().filter(|p|
            !self.captures.sources.contains_key(*p) && !pending.contains_key(*p) && seen.insert(*p)
        ).cloned().collect();
        if missing.len()<8 {return}
        let prepared=batch(&missing);
        for (path,source) in missing.into_iter().zip(prepared) {
            if let Some(source)=source {pending.insert(path,source);}
        }
    }
    fn read(&self, path: &Path) -> Result<String, String> {
        match self.captures.get(path) {
            Some(source) => Ok(source.original().to_string()),
            None => self.fallback.read(path),
        }
    }
    fn prepared_source(&self, path: &Path) -> Option<Arc<PreparedSource>> {
        self.captures
            .get(path)
            .or_else(|| self.streaming.and_then(|get| get(path)))
            .or_else(|| self.batch.and_then(|_| self.pending.lock().unwrap_or_else(|e|e.into_inner()).get(path).cloned()))
            .or_else(|| self.fallback.prepared_source(path))
    }
    fn revision(&self) -> Option<u64> {
        self.changes.map(|changes| changes.revision())
    }
    fn changes_since(&self, revision: u64) -> Option<Arc<std::collections::BTreeSet<PathBuf>>> {
        self.changes?.changes_since(revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regions::{expand_regions, plan_regions};
    use crate::SourceProvider;
    struct Memory {
        files: BTreeMap<PathBuf, Arc<str>>,
        reads: Mutex<Vec<PathBuf>>,
    }
    impl SourceProvider for Memory {
        fn read(&self, path: &Path) -> Result<String, String> {
            self.reads.lock().unwrap().push(path.to_owned());
            self.files
                .get(path)
                .map(ToString::to_string)
                .ok_or_else(|| "missing".into())
        }
    }
    #[test]
    fn parallel_preparations_preserve_conditional_include_replay_and_origins() {
        let files: BTreeMap<_, Arc<str>> = [
            ("project.dme", "/* #include \"absent.dm\" */\n#define ENABLE 1\n#include \"parent.dm\"\n#include \"parent.dm\"\n#if 0\n#include \"absent.dm\"\n#endif\n"),
            ("parent.dm", "#define VALUE 1\nvar/before = VALUE\n#include \"child.dm\"\nvar/after = VALUE\nvar/joined = (\n#include \"fragment.dm\"\n)\n"),
            ("child.dm", "#if ENABLE\n#define VALUE 2\nvar/child = VALUE\n#endif\n"),
            ("fragment.dm", "VALUE + 3\n"),
        ].into_iter().map(|(path, text)| (PathBuf::from(path), Arc::from(text))).collect();
        let direct = Memory {
            files: files.clone(),
            reads: Mutex::new(Vec::new()),
        };
        let reference = plan_regions(Path::new("project.dme"), &direct, &BTreeMap::new());
        let reference_output = expand_regions(&reference, 1);
        assert!(reference_output.diagnostics.is_empty());
        for workers in [1, 2, 8] {
            let prepared = PreparedSources::prepare(
                files
                    .iter()
                    .filter(|(path, _)| path.as_path() != Path::new("child.dm"))
                    .map(|(path, source)| (path.clone(), source.clone())),
                workers,
            )
            .unwrap();
            let fallback = Memory {
                files: files.clone(),
                reads: Mutex::new(Vec::new()),
            };
            let provider = PreparedSourceProvider::new(&prepared, &fallback);
            let plan = plan_regions(Path::new("project.dme"), &provider, &BTreeMap::new());
            let output = expand_regions(&plan, workers);
            assert_eq!(output.text, reference_output.text);
            assert_eq!(output.tokens, reference_output.tokens);
            assert_eq!(output.diagnostics, reference_output.diagnostics);
            assert_eq!(plan.dependencies, reference.dependencies);
            assert_eq!(plan.source_line_starts, reference.source_line_starts);
            assert_eq!(
                plan.occurrences
                    .iter()
                    .map(|entry| (&entry.path, entry.parent, entry.suppressed))
                    .collect::<Vec<_>>(),
                reference
                    .occurrences
                    .iter()
                    .map(|entry| (&entry.path, entry.parent, entry.suppressed))
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                output
                    .origins
                    .iter()
                    .map(|entry| (entry.origin, entry.source_span, entry.region))
                    .collect::<Vec<_>>(),
                reference_output
                    .origins
                    .iter()
                    .map(|entry| (entry.origin, entry.source_span, entry.region))
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                *fallback.reads.lock().unwrap(),
                vec![PathBuf::from("child.dm")]
            );
            let parent = prepared.get(Path::new("parent.dm")).unwrap();
            let before = plan
                .regions
                .iter()
                .flat_map(|region| region.segments.iter())
                .flat_map(|segment| segment.lines.iter())
                .find(|line| line.text.contains("var/before"))
                .unwrap();
            let prepared_before = parent
                .lines()
                .iter()
                .find(|line| line.text.contains("var/before"))
                .unwrap();
            assert!(before.text.shares_backing(prepared_before.text));
            assert!(Arc::ptr_eq(
                &plan.source_line_starts[Path::new("parent.dm")],
                parent.line_starts()
            ));
        }
    }
    #[test]
    fn unsupported_worker_request_is_a_preparation_error() {
        let error =
            PreparedSources::prepare(Vec::<(PathBuf, Arc<str>)>::new(), usize::MAX).unwrap_err();
        assert!(
            matches!(error, PreparationError::ExecutorCreation(message) if !message.is_empty())
        );
    }

    #[test]
    fn duplicate_access_paths_are_rejected_before_preparation() {
        let error = PreparedSources::prepare(
            [
                (PathBuf::from("folder/../same.dm"), Arc::from("var/a = 1\n")),
                (PathBuf::from("same.dm"), Arc::from("var/a = 2\n")),
            ],
            2,
        )
        .unwrap_err();
        assert_eq!(
            error,
            PreparationError::DuplicatePath(PathBuf::from("same.dm"))
        );
    }
    #[test]
    fn borrowed_executor_preparation_is_reusable_and_checks_duplicate_paths() {
        let executor = dm_exec::BuildExecutor::new(3).unwrap();
        for _ in 0..2 {
            let prepared = PreparedSources::prepare_with_executor(
                [
                    (PathBuf::from("a.dm"), Arc::from("var/a = 1\n")),
                    (PathBuf::from("b.dm"), Arc::from("var/b = 2\n")),
                ],
                &executor,
            )
            .unwrap();
            assert_eq!(prepared.len(), 2);
            assert_eq!(
                prepared.get(Path::new("a.dm")).unwrap().original().as_ref(),
                "var/a = 1\n"
            );
        }
        let error = PreparedSources::prepare_with_executor(
            [
                (PathBuf::from("folder/../same.dm"), Arc::from("var/a = 1\n")),
                (PathBuf::from("same.dm"), Arc::from("var/a = 2\n")),
            ],
            &executor,
        )
        .unwrap_err();
        assert_eq!(
            error,
            PreparationError::DuplicatePath(PathBuf::from("same.dm"))
        );
    }

    #[test]
    fn logical_offsets_preserve_comments_continuations_and_multiline_literals() {
        let source: Arc<str> = Arc::from("/* comment\ncontinued */\n#define VALUE \\\n  4\nvar/name = {\"first\nsecond\"}\nvar/r = @\"^\\[abc\\]$\"\n");
        let prepared = PreparedSource::new(source.clone());
        prepared.original().visit_storage(|_, _, storage| {
            let crate::SourceTextStorage::Original(text) = storage else {
                panic!("original source must share its Arc")
            };
            assert!(Arc::ptr_eq(text, &source));
        });
        let direct = logical_lines(&strip_source_comments(&source));
        assert_eq!(
            prepared
                .lines()
                .iter()
                .map(|line| (line.text.as_ref(), line.source_lines))
                .collect::<Vec<_>>(),
            direct
                .iter()
                .map(|line| (line.text.as_str(), line.source_lines))
                .collect::<Vec<_>>()
        );
        for line in prepared.lines() {
            assert!(source.get(line.source_span.range()).is_some());
            assert_eq!(
                line.source_span.start,
                prepared.line_starts()[line.source_line - 1]
            );
        }
    }
    #[test]
    fn equal_texts_share_one_preparation_while_any_holder_lives() {
        let text = "#define SHARED_PREPARATION 1\n/proc/a()\n\treturn SHARED_PREPARATION\n";
        let first = shared_prepared(String::from(text).into());
        let second = shared_prepared(String::from(text).into());
        assert!(Arc::ptr_eq(&first, &second));
        let other = shared_prepared(String::from("/proc/b()\n\treturn 2\n").into());
        assert!(!Arc::ptr_eq(&first, &other));
        assert_eq!(first.original().as_str(), text);
        drop((first, second));
        // Nothing is kept alive by the pool: the text is prepared again, to the same result.
        let again = shared_prepared(String::from(text).into());
        assert_eq!(again.original().as_str(), text);
        assert_eq!(again.lines().len(), PreparedSource::new(Arc::from(text)).lines().len());
    }
    #[test]
    fn issued_preparations_reuse_bytes_and_exact_access_path_policy() {
        let issued = Arc::new(PreparedSource::new(Arc::from(
            "#define VALUE 3\nvar/value = VALUE\n",
        )));
        let captures = PreparedSources::from_prepared([(
            PathBuf::from("folder/../project.dme"),
            issued.clone(),
        )])
        .unwrap();
        assert!(Arc::ptr_eq(
            &captures.get(Path::new("./project.dme")).unwrap(),
            &issued
        ));
        assert_eq!(
            captures.read(Path::new("project.dme")).unwrap(),
            issued.original().as_ref()
        );
        let error = PreparedSources::from_prepared([
            (PathBuf::from("folder/../project.dme"), issued.clone()),
            (PathBuf::from("project.dme"), issued),
        ])
        .unwrap_err();
        assert_eq!(
            error,
            PreparationError::DuplicatePath(PathBuf::from("project.dme"))
        );
        assert_eq!(
            super::super::literal_include_path(r#"  "code\sub\file.dm"  "#),
            Some(PathBuf::from("code/sub/file.dm"))
        );
        assert_eq!(super::super::literal_include_path("INCLUDE_MACRO"), None);
        assert_eq!(
            literal_include_path(r#"  #include "code\sub\file.dm" "#),
            Some(PathBuf::from("code/sub/file.dm"))
        );
        assert_eq!(
            literal_include_path(r##"var/text = "#include fake.dm""##),
            None
        );
        assert_eq!(literal_include_path("#include INCLUDE_MACRO"), None);
    }
    #[test]
    fn implicit_terminal_offset_matches_sentinel_provenance() {
        for text in [
            "",
            "\n",
            "var/a = 1",
            "var/a = 1\n",
            "var/a = 1\n\n",
            "/* block\ncomment */\nvar/a = 1",
            "var/a = 1 // comment\n",
            "#define VALUE (1 + \\\n2)\nvar/a = VALUE",
            "var/text = {\"first\n\nlast\"}\nvar/after = 2\n",
        ] {
            let prepared = PreparedSource::new(Arc::from(text));
            let mut starts = vec![0];
            starts.extend(
                text.bytes()
                    .enumerate()
                    .filter_map(|(index, byte)| (byte == b'\n').then_some(index + 1)),
            );
            assert_eq!(prepared.line_starts().as_ref(), starts.as_slice());
            starts.push(text.len());
            let mut line = 0;
            let expected = logical_lines(&strip_source_comments(text))
                .into_iter()
                .map(|logical| {
                    let first = line;
                    line += logical.source_lines;
                    (
                        Span::new(starts[first], starts[line]),
                        first + 1,
                        logical.source_lines,
                        logical.text,
                    )
                })
                .collect::<Vec<_>>();
            let actual = prepared
                .lines()
                .iter()
                .map(|logical| {
                    (
                        logical.source_span,
                        logical.source_line,
                        logical.source_lines,
                        logical.text.to_string(),
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "{text:?}");
        }
    }
}

#[path = "directive_index.rs"]
mod directive_index;
#[path = "directive_syntax.rs"]
mod directive_syntax;

#[path = "prepared_lines.rs"]
mod prepared_lines;
pub use prepared_lines::{PreparedLineView, PreparedLines};
#[test]
fn prepared_source_keeps_owned_utf8_buffer_and_line_views_share_it() {
    let mut original = String::with_capacity(8192);
    original.push_str("/proc/p()\n    return \"λ\"\n");
    let pointer = original.as_ptr();
    let capacity = original.capacity();
    let source = PreparedSource::from_text(original.into());
    let mut owner = None;
    source.original().visit_storage(|identity, _, storage| {
        owner = Some(identity);
        let crate::SourceTextStorage::Transformed(text) = storage else {
            panic!("owned source must retain its String backing")
        };
        assert_eq!(text.as_ptr(), pointer);
        assert_eq!(text.capacity(), capacity);
    });
    for line in source.lines().iter() {
        line.text
            .visit_storage(|identity, _, _| assert_eq!(Some(identity), owner));
    }
    assert_eq!(source.original().as_str(), "/proc/p()\n    return \"λ\"\n");
    assert_eq!(source.line_starts().as_ref(), &[0, 10, 26]);
}

#[test]
#[ignore = "benchmark: DM_BENCH_ROOT=<dir with .dm files>"]
fn prepare_phase_bench() {
    let root = std::env::var("DM_BENCH_ROOT").expect("DM_BENCH_ROOT");
    let mut files = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(root)];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "dm") {
                files.push(std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    let nfiles = files.len();
    let bytes: usize = files.iter().map(String::len).sum();
    let t = std::time::Instant::now();
    let uncommented: Vec<_> = files.iter().map(|f| strip_source_comments(f).into_owned()).collect();
    let strip = t.elapsed();
    let t = std::time::Instant::now();
    let planned = uncommented.iter().map(|u| crate::logical_arena::plan(u).lines.len()).sum::<usize>();
    let plan = t.elapsed();
    let t = std::time::Instant::now();
    let total: usize = files.iter().map(|f| PreparedSource::from_text(SourceText::from(f.clone())).lines().len()).sum();
    let all = t.elapsed();
    let layouts: Vec<_> =
        files.iter().map(|f| PreparedSource::from_text(SourceText::from(f.clone())).encode_layout().unwrap()).collect();
    let t = std::time::Instant::now();
    let restored: usize = files
        .iter()
        .zip(&layouts)
        .map(|(f, layout)| PreparedSource::from_layout(SourceText::from(f.clone()), layout).unwrap().lines().len())
        .sum();
    let from_layout = t.elapsed();
    let layout_bytes: usize = layouts.iter().map(Vec::len).sum();
    eprintln!("files={nfiles} bytes={bytes} strip={strip:?} plan={plan:?} ({planned} lines) from_text total={all:?} ({total} lines) from_layout={from_layout:?} ({restored} lines, {layout_bytes} layout bytes)");
}

/// A stored layout restores exactly the preparation of its text, and never one of another text.
#[test]
fn a_prepared_layout_restores_the_same_preparation() {
    let texts = [
        "",
        "/proc/p()\n    return \"λ\"\n",
        "#define A(x) \\\n  x + 1 // comment\n/obj/a\n\tvar/b = A(2) /* block\n comment */ + 3\n#if A(1)\n#include \"b.dm\"\n#endif\n",
        "/* unterminated\n",
        "line one\r\nline two \\\r\ncontinued\r\n",
    ];
    for text in texts {
        let built = PreparedSource::from_text(SourceText::from(text.to_owned()));
        let layout = built.encode_layout().unwrap();
        let restored = PreparedSource::from_layout(SourceText::from(text.to_owned()), &layout).unwrap();
        assert_eq!(restored.line_starts(), built.line_starts());
        assert_eq!(restored.lines().len(), built.lines().len());
        for (index, (a, b)) in restored.lines().iter().zip(built.lines().iter()).enumerate() {
            assert_eq!((a.source_span, a.source_line, a.source_lines), (b.source_span, b.source_line, b.source_lines));
            assert_eq!(a.text.as_str(), b.text.as_str());
            // A line that views the original text still does.
            assert_eq!(a.text.range_in(restored.original()).is_some(), b.text.range_in(built.original()).is_some());
            assert_eq!(restored.directive(index).is_some(), built.directive(index).is_some());
            assert_eq!(restored.is_include(index), built.is_include(index));
        }
        assert_eq!(restored.encode_layout().unwrap(), layout, "re-encoding a restored layout changed it");
        for length in 0..layout.len() {
            assert!(PreparedSource::from_layout(SourceText::from(text.to_owned()), &layout[..length]).is_none());
        }
    }
    // A layout of another text: its views fall outside, or it describes other lines; never accepted for a shorter text.
    let long = PreparedSource::from_text(SourceText::from("/obj/a\n\tvar/b = 1\n".to_owned())).encode_layout().unwrap();
    assert!(PreparedSource::from_layout(SourceText::from("x".to_owned()), &long).is_none());
}
