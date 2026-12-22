//! Native DM compiler. No dependency on dmbc, its session, or a linked DMB.
//! The caller owns the worker pool and the live revisions.
mod partition;
mod publication;
pub use publication::{PackedEdits, ProjectPublication, Publication};
mod workspace;
pub use workspace::Workspace;
mod link;
mod lower;
mod maps;
mod schema;
mod startup;
use dm_preprocess::{regions, SourceProvider};
use dm_syntax::Item;
use rayon::prelude::*;
use rustydream_image::ProgramImage;
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::{Arc, Mutex, OnceLock, Weak},
};

type Result<T> = std::result::Result<T, String>;
struct Entry<T> {
    text: Box<str>,
    result: OnceLock<Result<T>>,
}
type Shared<T> = Arc<Entry<T>>;

// Keep the source bytes with their consumers. The registry itself cannot
// pin a checkout, its expanded text, or even a dead chunk's bytes. A hash
// is only a bucket address. Compare exact inputs before sharing a result.
// Most hash buckets contain one source. Only allocate a second buffer on
// a real collision. Weak references still release the payload on eviction.
struct Entries<T> {
    first: Weak<Entry<T>>,
    others: Vec<Weak<Entry<T>>>,
}
impl<T> Default for Entries<T> {
    fn default() -> Self { Self { first: Weak::new(), others: Vec::new() } }
}
type Bucket<T> = foldhash::HashMap<u64, Entries<T>>;
struct Pool<T> {
    shards: [Mutex<Bucket<T>>; 64],
    hash: foldhash::fast::RandomState,
}
impl<T> Default for Pool<T> {
    fn default() -> Self {
        Self {
            shards: std::array::from_fn(|_| Mutex::default()),
            hash: Default::default(),
        }
    }
}
impl<T> Pool<T> {
    fn intern(&self, text: &str) -> Shared<T> {
        use std::hash::BuildHasher;
        let id = self.hash.hash_one(text);
        let mut map = self.shards[id as usize % self.shards.len()].lock().unwrap();
        let bucket = map.entry(id).or_default();
        for live in std::iter::once(&bucket.first).chain(&bucket.others).filter_map(Weak::upgrade) {
            if live.text.as_ref() == text {
                return live;
            }
        }
        let cell = Arc::new(Entry {
            text: text.into(),
            result: OnceLock::new(),
        });
        if bucket.first.strong_count() == 0 {
            bucket.first = Arc::downgrade(&cell);
        } else {
            bucket.others.push(Arc::downgrade(&cell));
        }
        cell
    }
    fn sweep(&self) {
        for shard in &self.shards {
            shard.lock().unwrap().retain(|_, bucket| {
                bucket.others.retain(|v| v.strong_count() != 0);
                bucket.first.strong_count() != 0 || !bucket.others.is_empty()
            })
        }
    }
}
#[derive(Default)]
pub struct Compiler {
    receipts: workspace::ReceiptPool,
    images: Mutex<Vec<Weak<publication::SharedImage>>>,
    readers: OnceLock<Result<dm_exec::BuildExecutor>>,
    asset_workers: OnceLock<Result<dm_exec::BuildExecutor>>,
    syntax: Pool<Vec<Item>>,
    functions: Pool<lower::Function>,
}
struct Chunk {
    // Source-relative symbolic methods survive movement of a whole chunk.
    // Bindings and owner IDs belong to each individual layout.
    methods: Arc<OnceLock<Vec<Shared<lower::Function>>>>,
    end: Option<dm_syntax::BoundaryCheckpoint>,
    offset: usize,
    items: Shared<Vec<Item>>,
}
pub struct Revision {
    pub acquired: std::time::Duration,
    /// Aggregate worker time, excluding serial traversal of the include plan.
    pub acquisition_work: [std::time::Duration; 3],
    pub phases: [std::time::Duration; 4],
    chunks: Vec<Chunk>,
    plan: regions::DirectivePlan,
    expanded: regions::ExpandedRegions,
    pub reused_regions: usize,
    pub files: usize,
    pub warnings: Vec<dm_preprocess::Diagnostic>,
    pub parsed: usize,
}
struct PreparedLayout {
    slots: Vec<usize>,
    schema: schema::Schema,
    collect: std::time::Duration,
    layout: std::time::Duration,
}
struct Lowered {
    functions: Vec<Shared<lower::Function>>,
    lowered: usize,
}
#[derive(Clone)]
pub struct Build {
    resource_paths: Vec<rustydream_image::StrId>,
    pub link_phases: [std::time::Duration; 4],
    _bindings: Vec<Arc<link::Bound>>,
    pub reused_code: usize,
    pub image: ProgramImage,
    pub lowered: usize,
    // Bind the reusable symbolic functions to the lifetime of live outputs.
    functions: Vec<Shared<lower::Function>>,
}
impl Build {
    // Instructions use ordered resource slots. Content ids and kinds belong
    // to the verified archive, and only become available after asset I/O.
    fn resolve_resources(&mut self, answers: &[(&str, u32, u8)]) -> Result<()> {
        if self.resource_paths.len() != answers.len() {
            return Err("resource layout differs from captured demand".into());
        }
        self.image.resources = self
            .resource_paths
            .iter()
            .zip(answers)
            .map(|(&path, &(_, id, kind))| rustydream_image::ResourceDef {
                path: Some(path),
                id,
                kind,
            })
            .collect();
        Ok(())
    }

    pub fn functions(&self) -> usize {
        self.functions.len()
    }
}
impl Revision {
    fn diagnostic(&self, offset: usize, reason: String) -> String {
        let origins = &self.expanded.origins;
        let index = origins.partition_point(|row| row.output_span.end <= offset);
        if let Some(row) = origins.get(index) {
            format!(
                "{}:{}: {reason}",
                row.origin.path.display(),
                row.origin.source_line
            )
        } else {
            format!("expanded offset {offset}: {reason}")
        }
    }
    pub fn compare(&self, other: &Self) -> Result<()> {
        regions::expansions_equal(&self.expanded, &other.expanded)?;
        if self.warnings != other.warnings
            || self.plan.dependencies != other.plan.dependencies
            || self.chunks.len() != other.chunks.len()
        {
            return Err("index metadata differs".into());
        }
        for (a, b) in self.chunks.iter().zip(&other.chunks) {
            if a.offset != b.offset
                || a.end != b.end
                || a.items.result.get() != b.items.result.get()
            {
                return Err(format!("different declaration group at {}", a.offset));
            }
        }
        Ok(())
    }
    /// Count the first local error per top-level declaration or procedure.
    /// This intentionally excludes cross-declaration checks and image linking.
    pub fn audit(&self) -> BTreeMap<String, usize> {
        let text = self.expanded.text.as_str();
        self.chunks
            .par_iter()
            .map(|chunk| {
                let mut counts = BTreeMap::<String, usize>::new();
                let mut schema = schema::Schema::default();
                let mut record = |stage: &str, error: String| {
                    let issue = error
                        .split_whitespace()
                        .take(
                            if matches!(
                                error.split_whitespace().nth(1),
                                Some(
                                    "statement"
                                        | "binary"
                                        | "unary"
                                        | "call"
                                        | "expression"
                                        | "parameter"
                                        | "identifier"
                                        | "assignment"
                                )
                            ) {
                                3
                            } else {
                                2
                            },
                        )
                        .collect::<Vec<_>>()
                        .join(" ");
                    *counts.entry(format!("{stage} {issue}")).or_default() += 1;
                };
                for item in chunk.items.result.get().unwrap().as_ref().unwrap() {
                    if let Err(e) = schema.visit("", item, chunk.offset) {
                        record("declaration", e)
                    }
                }
                for (start, end, _) in schema.jobs {
                    if let Err(e) = lower::function(&text[start..end]) {
                        if std::env::var_os("RD_AUDIT_SITES").is_some() {
                            eprintln!(
                                "site {} {}",
                                self.diagnostic(start, e.clone()),
                                text[start..end].lines().next().unwrap_or("")
                            );
                        }
                        record("procedure", e)
                    }
                }
                counts
            })
            .reduce(BTreeMap::new, |mut a, b| {
                for (k, v) in b {
                    *a.entry(k).or_default() += v
                }
                a
            })
    }
    pub fn declarations(&self) -> usize {
        self.chunks
            .iter()
            .map(|c| c.items.result.get().unwrap().as_ref().unwrap().len())
            .sum()
    }
    pub fn chunks(&self) -> usize {
        self.chunks.len()
    }
    pub fn shared_chunks(&self, other: &Self) -> usize {
        let ids: std::collections::HashSet<_> =
            other.chunks.iter().map(|c| Arc::as_ptr(&c.items)).collect();
        self.chunks
            .iter()
            .filter(|c| ids.contains(&Arc::as_ptr(&c.items)))
            .count()
    }
}
impl Compiler {
    pub fn collect(&self) {
        self.syntax.sweep();
        self.functions.sweep()
    }
    pub fn index(
        &self,
        project: &Path,
        provider: &(impl SourceProvider + Sync),
        defines: &BTreeMap<String, String>,
        workers: usize,
    ) -> Result<Revision> {
        let executor = dm_exec::BuildExecutor::new(workers).map_err(|e| format!("{e:?}"))?;
        self.index_inner(project, provider, defines, &executor, None, None)
    }
    fn index_inner(
        &self,
        project: &Path,
        provider: &(impl SourceProvider + Sync),
        defines: &BTreeMap<String, String>,
        executor: &dm_exec::BuildExecutor,
        previous: Option<&Revision>,
        changes: Option<&dyn dm_preprocess::SourceChanges>,
    ) -> Result<Revision> {
        let mut target = defines.clone();
        for (name, value) in [("DM_VERSION", "516"), ("DM_BUILD", "1687")] {
            if target
                .insert(name.into(), value.into())
                .is_some_and(|v| v != value)
            {
                return Err(format!("unsupported {name}"));
            }
        }
        use regions::prepared_source::{shared_prepared, PreparedSourceProvider, PreparedSources};
        let start = std::time::Instant::now();
        // Capture the root once. The region planner batches nested includes,
        // but assumes the manifest was already acquired in parallel.
        // A first visit to a new macro configuration needs an ordered
        // directive pass. Replaying another variant's include trace touches
        // the manifest serially and then rematches every region. Stream
        // prepared sources and reuse the macro-validated expansion receipts,
        // syntax and symbolic methods. Same-variant edits keep the journal.
        let previous = previous.filter(|r| r.plan.defines == target);
        let root = provider
            .prepared_source(project)
            .map(Ok)
            .unwrap_or_else(|| provider.read(project).map(|s| shared_prepared(s.into())))?;
        let captures = PreparedSources::from_prepared([(project.to_owned(), root.clone())])
            .map_err(|e| format!("{e:?}"))?;
        use std::sync::atomic::{AtomicU64, Ordering};
        let counts = [const { AtomicU64::new(0) }; 3];
        let fetch = |p: &Path| {
            let begin = std::time::Instant::now();
            let ready = provider.prepared_source(p);
            let lookup = begin.elapsed();
            let bytes = ready.is_none().then(|| provider.read(p).ok()).flatten();
            let read = begin.elapsed();
            let result = ready.or_else(|| bytes.map(|s| shared_prepared(s.into())));
            for (counter, elapsed) in
                counts
                    .iter()
                    .zip([lookup, read - lookup, begin.elapsed() - read])
            {
                counter.fetch_add(elapsed.as_nanos() as u64, Ordering::Relaxed);
            }
            result
        };
        let mut candidates = Vec::new();
        if previous.is_none() {
            let dir = project.parent().unwrap_or(Path::new(""));

            for line in root.lines().iter() {
                let Some(path) = regions::prepared_source::literal_include_path(line.text) else {
                    continue;
                };
                if path.components().all(|c| {
                    matches!(
                        c,
                        std::path::Component::Normal(_) | std::path::Component::CurDir
                    )
                }) && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("dm"))
                {
                    candidates.push(regions::canonical_path(&dir.join(path)));
                }
            }
        }
        let readers = if candidates.len() >= 128 {
            self.readers
                .get_or_init(|| {
                    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
                    dm_exec::BuildExecutor::new((2 * n).clamp(4, 32)).map_err(|e| format!("{e:?}"))
                })
                .as_ref()
                .unwrap_or(executor)
        } else {
            executor
        };

        let batch = |paths: &[std::path::PathBuf]| {
            provider.prefetch_sources(paths);
            readers.install(|| paths.par_iter().map(|p| fetch(p)).collect())
        };
        let plan = |inputs: &PreparedSourceProvider<'_, _>| {
            regions::plan_regions_incremental(
                project,
                inputs,
                &target,
                None,
                previous.map(|r| &r.plan),
            )
        };
        let inputs = PreparedSourceProvider::new(&captures, provider).with_batches(&batch);
        let inputs = if let Some(journal) = changes {
            inputs.with_changes(journal)
        } else {
            inputs
        };
        let ((plan, reuse), acquired) = if candidates.len() < 128 {
            inputs.prefetch_sources(&candidates);
            let acquired = start.elapsed();
            (plan(&inputs), acquired)
        } else {
            // No blocking consumer queue. Whichever side reaches an input
            // first prepares it once. Missing inputs retain normal diagnostics.
            provider.prefetch_sources(&candidates);
            let slots: Vec<_> = candidates.iter().map(|_| OnceLock::new()).collect();
            let by_path: HashMap<_, _> =
                candidates.iter().map(|p| p.as_path()).zip(&slots).collect();
            let lookup = |path: &Path| by_path.get(path)?.get_or_init(|| fetch(path)).clone();
            std::thread::scope(|scope| {
                let producer = scope.spawn(|| {
                    readers.install(|| {
                        candidates.par_iter().zip(&slots).for_each(|(p, slot)| {
                            slot.get_or_init(|| fetch(p));
                        })
                    });
                    start.elapsed()
                });
                let ordered = plan(&inputs.with_stream(&lookup));
                (ordered, producer.join().expect("manifest reader panicked"))
            })
        };
        let planned = start.elapsed();
        if let Some(d) = plan.diagnostics.first() {
            return Err(format!("{}:{} {}", d.path.display(), d.line, d.message));
        }
        self.receipts.sweep();
        let (expanded, reused_regions) = previous
            .and_then(|r| {
                regions::expand_regions_reusing(
                    &r.expanded,
                    &plan,
                    &reuse,
                    &self.receipts,
                    executor,
                )
            })
            .map(|(expanded, stats)| (expanded, stats.reused))
            .unwrap_or_else(|| {
                (
                    regions::expand_regions_text_with_executor(
                        &plan,
                        executor,
                        Some(&self.receipts),
                    ),
                    0,
                )
            });
        if let Some(d) = expanded.diagnostics.first() {
            return Err(format!("{}:{} {}", d.path.display(), d.line, d.message));
        }
        if let Some(d) = expanded.lexical_diagnostics.first() {
            return Err(d.message.clone());
        }
        let expanded_at = start.elapsed();
        let source = &expanded.text;
        let text = source.as_str();
        let parsed = std::sync::atomic::AtomicUsize::new(0);
        self.collect();
        let parse = |r: partition::Part| {
            let offset = r.range.start;
            let end = r.end;
            if let Some(i) = r.prior {
                return Chunk {
                    offset,
                    end,
                    items: previous.unwrap().chunks[i].items.clone(),
                    methods: previous.unwrap().chunks[i].methods.clone(),
                };
            }
            let part = &text[r.range];
            let items = self.syntax.intern(part);
            items.result.get_or_init(|| {
                parsed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let (items, diagnostics) = dm_syntax::parse_executable_items(part);
                if let Some(d) = diagnostics.first() {
                    return Err(format!("+{} {}", d.span.start, d.message));
                }
                Ok(items)
            });
            Chunk { offset, end, items, methods: Default::default() }
        };
        // Boundaries are discovered serially. Start parsing as soon as a
        // group is sealed, without waiting for the rest of the manifest.
        // The ordinal merge also preserves first-error order.
        let completed = Mutex::new(Vec::new());
        let partitioned = rayon::in_place_scope_fifo(|scope| {
            let mut pending = Vec::with_capacity(16);
            let mut sequence = 0usize;
            let mut dispatch = |batch: Vec<partition::Part>| {
                let ordinal = sequence;
                sequence += 1;
                let completed = &completed;
                let parse = &parse;
                scope.spawn_fifo(move |_| {
                    let chunks = batch.into_iter().map(parse).collect::<Vec<_>>();
                    completed.lock().unwrap().push((ordinal, chunks));
                });
            };
            partition::partition(&expanded, previous, |part| {
                pending.push(part);
                if pending.len() == 16 {
                    dispatch(std::mem::replace(&mut pending, Vec::with_capacity(16)));
                }
            })?;
            if !pending.is_empty() {
                dispatch(pending);
            }
            Ok::<_, String>(start.elapsed())
        })?;
        let mut groups = completed.into_inner().unwrap();
        groups.sort_unstable_by_key(|(i, _)| *i);
        let chunks: Vec<_> = groups.into_iter().flat_map(|(_,batch)| batch).collect();
        for c in &chunks {
            if let Err(e) = c.items.result.get().unwrap() {
                return Err(format!("expanded offset {} {e}", c.offset));
            }
        }
        Ok(Revision {
            acquired,
            acquisition_work: counts.map(|n| std::time::Duration::from_nanos(n.into_inner())),
            phases: [
                planned,
                expanded_at - planned,
                partitioned - expanded_at,
                start.elapsed() - partitioned,
            ],
            chunks,
            expanded,
            reused_regions,
            files: plan.dependencies.len(),
            warnings: plan.warnings.clone(),
            plan,
            parsed: parsed.into_inner(),
        })
    }
    pub fn compile(&self, revision: &Revision) -> Result<Build> {
        self.compile_selected(
            revision,
            None,
            &[],
            None,
            self.lower_revision(revision, None),
        )
    }
    /// Resource answers belong to a captured input revision, never to the
    /// shared procedure. Each tuple is (authored alias, content id, kind).
    pub fn compile_with_assets(
        &self,
        revision: &Revision,
        assets: &[(&str, u32, u8)],
    ) -> Result<Build> {
        self.compile_selected(
            revision,
            None,
            assets,
            None,
            self.lower_revision(revision, None),
        )
    }
    /// Capture once through the shared FILE_DIR search. The owner keeps
    /// the payloads alongside the compiled image until publication.
    pub fn compile_project<P: dm_resources::capture::CaptureProvider + Sync>(
        &self,
        revision: &Revision,
        provider: &P,
    ) -> Result<(Build, dm_resources::capture::CapturedResources)> {
        // Resource capture depends on source spans, but symbolic method bodies
        // contain no resource IDs. Start both directly from the syntax revision.
        let (assets, methods) = rayon::join(
            || self.capture_project(revision, provider),
            || self.lower_revision(revision, None),
        );
        let (captured, extra) = assets?;
        let build = self.bind_project(revision, &captured, &extra, methods)?;
        Ok((build, captured))
    }
    fn bind_project(
        &self,
        revision: &Revision,
        captured: &dm_resources::capture::CapturedResources,
        extra: &maps::Inputs,
        methods: Lowered,
    ) -> Result<Build> {
        let assets = Self::project_assets(captured, extra)?;
        self.compile_selected(revision, None, &assets, Some(extra), methods)
    }
    fn project_assets<'a>(
        captured: &'a dm_resources::capture::CapturedResources,
        extra: &'a maps::Inputs,
    ) -> Result<Vec<(&'a str, u32, u8)>> {
        let mut assets = Vec::new();
        use dm_resources::native_resolver::CapturedResourceOutcome;
        let mut aliases = std::collections::HashSet::new();
        for lookup in &captured.lookups {
            match lookup.outcome {
                CapturedResourceOutcome::Found(i) => {
                    if aliases.insert(lookup.path.as_str()) {
                        let resource = &captured.resources.inputs[i].named;
                        assets.push((lookup.path.as_str(), resource.id, resource.kind));
                    }
                }
                CapturedResourceOutcome::Missing => {
                    return Err(format!("missing resource {}", lookup.path))
                }
                CapturedResourceOutcome::Unsupported => {
                    return Err(format!("unsupported asset {}", lookup.path))
                }
            }
        }
        for skin in &extra.encoded {
            let input = &skin.input;
            if aliases.insert(input.archive_name.as_str()) {
                assets.push((&input.archive_name, input.named.id, input.named.kind));
            }
        }
        Ok(assets)
    }
    fn capture_project<P: dm_resources::capture::CaptureProvider + Sync>(
        &self,
        revision: &Revision,
        provider: &P,
    ) -> Result<(dm_resources::capture::CapturedResources, maps::Inputs)> {
        let (demand, extra) = self.discover_project(revision, provider)?;
        let captured = self.read_project(demand, &extra, provider)?;
        Ok((captured, extra))
    }
    fn discover_project<P: dm_resources::capture::CaptureProvider + Sync>(
        &self,
        revision: &Revision,
        provider: &P,
    ) -> Result<(dm_resources::capture::ResourceDemand, maps::Inputs)> {
        use dm_resources::capture::discover_demand_in_pieces;
        let start = std::time::Instant::now();
        let policy = dm_resources::encoding::byond516_raw_policy();
        let extra = maps::Inputs::capture(revision, provider, &policy)?;
        let mapped = start.elapsed();
        let boundaries = revision.chunks.iter().map(|c| c.offset).collect::<Vec<_>>();
        let demand = discover_demand_in_pieces(
            &revision.plan,
            &revision.expanded,
            &boundaries,
            &extra.literals,
            &extra.skins,
        )
        .map_err(|e| format!("asset discovery {e:?}"))?;
        let discovered = start.elapsed();
        if std::env::var_os("DMB_TIMINGS_DETAIL").is_some() {
            eprintln!(
                "native assets map={mapped:?} discovery={:?}",
                discovered - mapped
            );
        }
        Ok((demand, extra))
    }
    fn read_project<P: dm_resources::capture::CaptureProvider + Sync>(
        &self,
        demand: dm_resources::capture::ResourceDemand,
        extra: &maps::Inputs,
        provider: &P,
    ) -> Result<dm_resources::capture::CapturedResources> {
        use dm_resources::capture::{capture_discovered_on_executor, CaptureConfig};
        let policy = dm_resources::encoding::byond516_raw_policy();
        let started = std::time::Instant::now();
        let workers = self
            .asset_workers
            .get_or_init(|| dm_exec::BuildExecutor::new(4).map_err(|e| format!("{e:?}")))
            .as_ref()
            .map_err(Clone::clone)?;
        let captured = capture_discovered_on_executor(
            demand,
            CaptureConfig {
                policy: &policy,
                encoded: &extra.encoded,
                additional: &extra.skins,
            },
            provider,
            workers,
        )
        .map_err(|e| format!("asset capture {e:?}"))?;
        if std::env::var_os("DMB_TIMINGS_DETAIL").is_some() {
            eprintln!("native assets reads={:?}", started.elapsed());
        }
        captured
            .require_complete()
            .map_err(|e| format!("{e}: {:?}", captured.unsupported.first()))?;
        Ok(captured)
    }
    /// Compile a top-level declaration for isolation tests. Never used to
    /// publish an application. Unresolved references are still errors.
    pub fn isolated(&self, revision: &Revision, header: &str) -> Result<Build> {
        self.compile_selected(
            revision,
            Some(header),
            &[],
            None,
            self.lower_revision(revision, Some(header)),
        )
    }
    fn lower_revision(&self, revision: &Revision, header: Option<&str>) -> Lowered {
        fn gather<'a>(item: &'a Item, offset: usize, spans: &mut Vec<(usize, usize, &'a Item)>) {
            use dm_syntax::ItemKind;
            match item.kind {
                ItemKind::Proc | ItemKind::Verb => {
                    spans.push((item.span.start + offset, item.span.end + offset,item))
                }
                ItemKind::Type => {
                    for child in &item.children {
                        gather(child, offset, spans);
                    }
                }
                _ => {}
            }
        }
        let lowered = std::sync::atomic::AtomicUsize::new(0);
        let functions = revision.chunks.par_iter().flat_map_iter(|chunk| {
            let lower = || {
                let mut spans = Vec::new();
                for item in chunk.items.result.get().unwrap().as_ref().unwrap() {
                    if header.is_none_or(|h| h == item.header.trim()) {
                        gather(item, 0, &mut spans);
                    }
                }
                spans.into_iter().map(|(start, end, item)| {
                    let cell = self.functions.intern(&chunk.items.text[start..end]);
                    cell.result.get_or_init(|| {
                        lowered.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        lower::function_item(item)
                    });
                    cell
                }).collect::<Vec<_>>()
            };
            // Isolated requests may select only part of the chunk.
            if header.is_some() {
                lower()
            } else {
                chunk.methods.get_or_init(lower).clone()
            }
        }).collect();
        Lowered {
            functions,
            lowered: lowered.into_inner(),
        }
    }
    fn compile_selected(
        &self,
        revision: &Revision,
        header: Option<&str>,
        assets: &[(&str, u32, u8)],
        extra: Option<&maps::Inputs>,
        methods: Lowered,
    ) -> Result<Build> {
        let mut out =
            self.link_layout(revision, header, assets.iter().map(|a| a.0), extra, methods)?;
        out.resolve_resources(assets)?;
        Ok(out)
    }
    fn link_layout<'a>(
        &self,
        revision: &Revision,
        header: Option<&str>,
        assets: impl Iterator<Item = &'a str>,
        extra: Option<&maps::Inputs>,
        methods: Lowered,
    ) -> Result<Build> {
        let prepared = self.prepare_layout(revision, header, assets, extra)?;
        self.finish_layout(revision, prepared, methods, None)
    }
    fn prepare_layout<'a>(
        &self,
        revision: &Revision,
        header: Option<&str>,
        assets: impl Iterator<Item = &'a str>,
        extra: Option<&maps::Inputs>,
    ) -> Result<PreparedLayout> {
        let started = std::time::Instant::now();
        let mut found = false;
        let mut schema = schema::Schema::default();
        for path in [
            "/callee",
            "/exception",
            "/regex",
            "/generator",
            "/alist",
            "/dm_filter",
            "/database/query",
        ] {
            schema.declare(path)?;
        }
        // The VM synthesizes stack frames even in programs that never declare /callee.
        for key in ["proc", "file", "line", "src", "usr", "args", "caller"] {
            schema.strings.intern(key.as_bytes());
        }
        for alias in assets {
            schema.add_resource(alias)?;
        }
        for c in &revision.chunks {
            for item in c.items.result.get().unwrap().as_ref().unwrap() {
                if header.is_some_and(|h| h != item.header.trim()) {
                    continue;
                }
                found = true;
                schema
                    .visit("", item, c.offset)
                    .map_err(|e| revision.diagnostic(c.offset + item.span.start, e))?
            }
        }
        if !found && header.is_some() {
            return Err("requested declaration absent".into());
        }
        let collect = started.elapsed();
        schema.bind()?;
        if let Some(input) = extra {
            input.bind(&mut schema)?
        }
        let layout = started.elapsed();
        Ok(PreparedLayout {
            slots: Vec::new(),
            schema,
            collect,
            layout,
        })
    }
    fn finish_layout(
        &self,
        revision: &Revision,
        prepared: PreparedLayout,
        methods: Lowered,
        previous: Option<&Build>,
    ) -> Result<Build> {
        let PreparedLayout {
            slots,
            mut schema,
            collect,
            layout,
        } = prepared;
        let started = std::time::Instant::now();
        let jobs = std::mem::take(&mut schema.jobs);
        let Lowered { functions, lowered } = methods;
        if jobs.len() != functions.len()
            || jobs.iter().zip(&functions).any(|(&(start, end, _), cell)| {
                *cell.text != revision.expanded.text.as_str()[start..end]
            })
        {
            return Err("procedure layout differs from symbolic method order".into());
        }
        let mut defs = Vec::new();
        for ((offset, _, owner), cell) in jobs.iter().zip(&functions) {
            defs.push((
                *owner,
                cell.result
                    .get()
                    .unwrap()
                    .as_ref()
                    .map_err(|e| revision.diagnostic(*offset, e.clone()))?,
            ))
        }
        let lower = started.elapsed();
        let resource_paths = std::mem::take(&mut schema.resource_paths);
        let (image, bindings, reused_code) = link::image(schema, &defs, previous, slots)?;
        if std::env::var_os("DMB_TIMINGS_DETAIL").is_some() {
            eprintln!("native compiler declarations={collect:?} layout={:?} lowering={:?} linking={:?} shared={reused_code}",layout-collect,lower,started.elapsed()-lower);
        }
        Ok(Build {
            resource_paths,
            link_phases: [collect, layout - collect, lower, started.elapsed() - lower],
            _bindings: bindings,
            reused_code,
            image,
            functions,
            lowered,
        })
    }
}
