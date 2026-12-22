//! Uncached Phase 1 frontend. No Salsa database, session, graph or legacy index
//! participates in this path. Directive planning freezes expansion environments;
//! the combined encounter AST supplies scope before the resolved tree is built.

#[path = "frontend_callable_roster.rs"]
mod callable_roster;
#[path = "frontend_parallel.rs"]
pub(crate) mod parallel;
#[path = "frontend_delta.rs"]
mod delta;
#[path = "frontend_origin_reuse.rs"]
mod origin_reuse;
pub use delta::{Change, DeclarationKey, FrontendDelta};
#[cfg(test)]
#[path = "frontend_delta_tests.rs"]
mod delta_tests;
#[path = "frontend_procedure_delta.rs"]
mod procedure_delta;
pub use procedure_delta::ProcedureInputDelta;
#[path = "frontend_read_delta.rs"]
mod read_delta;
pub use read_delta::FrontendReadHost;
#[path = "frontend_compile_only.rs"]
mod compile_only;
pub use callable_roster::{
    CallableAbiEntry, CallableAbiGraph, CallableAbiMeaning, CallableAbiRoster, CallableRoster,
    CallableRosterStorage,
};
#[path = "frontend_diagnostic_cursor.rs"]
mod diagnostic_cursor;
#[path = "parserwire.rs"]
mod parserwire;

use crate::{MemberId, MemberKind, OccurrenceId, Skeleton, SnapshotError, Target, TreeSnapshot};
use dm_ir::{FileId, Span, SymbolTable};
use dm_preprocess::regions::{
    plan_regions, DirectivePlan, ExpandedOriginView, ExpandedRegions, MacroExpansion, NonTextKind,
};
use dm_preprocess::SourceProvider;
use dm_syntax::{AstFile, Item, ItemKind};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
#[path = "frontend_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "frontend_eol_tests.rs"]
mod eol_tests;
#[cfg(test)]
#[path = "frontend_plan_store_tests.rs"]
mod plan_store_tests;

#[derive(Clone, Debug)]
pub struct SourceFile {
    pub id: FileId,
    pub path: Arc<PathBuf>,
    pub text: dm_preprocess::SourceText,
    /// False for non-text inputs awaiting their consumer or a failed source read.
    pub captured: bool,
    pub line_starts: Arc<[usize]>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceLocation {
    pub span: Span,
    pub path: Arc<PathBuf>,
    pub semantic_path: Arc<str>,
    pub line: usize,
    pub encounter_ordinal: usize,
    pub include_occurrence: usize,
    pub include_chain: Arc<[usize]>,
    pub macro_expansions: Arc<Vec<MacroExpansion>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiagnosticStage {
    Preprocess,
    Syntax,
    Declaration,
    Resolution,
    Internal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiagnosticKind {
    SourceError,
    UnsupportedModel,
    Internal,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub stage: DiagnosticStage,
    pub message: String,
    pub location: Option<SourceLocation>,
}

/// Bodies refer into the current expanded source arena, independently of the semantic
/// tree. Editing executable statements changes this occurrence, not tree identity.
#[derive(Clone, Debug)]
pub struct BodyOccurrence {
    stored_candidates: bool,
    pub declaration: OccurrenceId,
    pub member: MemberId,
    pub ast_path: Arc<[usize]>,
    pub expanded_span: dm_syntax::Span,
    pub source: SourceLocation,
    /// Current source origins for retained setting/guard/context headers, in
    /// compact encounter order. These never enter procedure semantic identity.
    pub setting_context_origins: Arc<[SourceLocation]>,
}

/// Measured uncached stages. Provider lookup latency belongs to directive planning;
/// caller input snapshot capture and executable lowering are outside these values.
#[derive(Clone, Debug, Default)]
pub struct FrontendTimings {
    pub directive_planning: Duration,
    pub expansion: Duration,
    pub declaration_parsing: Duration,
    pub tree_resolution: Duration,
    pub provenance_and_body_indexing: Duration,
    pub total: Duration,
    pub declaration_reuse: DeclarationReuseStats,
    /// Every step of the build in order, each with its own wall time (the stages above group several of them). The daemon
    /// and `dmbc analyze` print it (`phase_summary`) so a request shows which tree-wide step an edit still pays for.
    pub phases: Vec<(&'static str, Duration)>,
    /// Declarations whose origin was taken from the previous revision (`frontend_origin_reuse.rs`).
    pub reused_origins: usize,
    /// Procedure body terminations taken from the previous revision (interior carried chunks).
    pub reused_terminations: usize,
}
impl FrontendTimings {
    pub(crate) fn phase(&mut self, name: &'static str, started: Instant) {
        self.phases.push((name, started.elapsed()));
    }
    /// `name=0.012s name=...` in build order.
    pub fn phase_summary(&self) -> String {
        let mut out = String::new();
        for (name, elapsed) in &self.phases {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&format!("{name}={:.3}s", elapsed.as_secs_f64()));
        }
        out
    }
}
/// Worker durations are summed across workers, not stage elapsed.
#[derive(Clone, Debug, Default)]
pub struct DeclarationReuseStats {
    pub chunks: usize,
    pub region_hits: usize,
    pub independent_hits: usize,
    pub facts_hits: usize,
    pub parsed_chunks: usize,
    /// Chunks whose bytes the expansion copied from the previous revision: their key and bound contribution were taken
    /// from the previous request's chunk table instead of hashing and comparing the bytes.
    pub carried_chunks: usize,
    pub descriptor_scan: Duration,
    pub worker_lookup_decode_and_parse: Duration,
    pub worker_fresh_facts: Duration,
    pub ordered_merge: Duration,
}

/// Decoder-independent engine input. Only hierarchy is materialized as type
/// skeletons. Presence/slot inventory is deliberately incomplete: binary member
/// records do not supply decoded types, defaults, settings or signatures here.
#[derive(Clone, Debug)]
pub struct EngineSeed {
    /// Exact caller-pinned engine input identity; never a fabricated typed meaning.
    pub identity: u128,
    pub symbols: SymbolTable,
    pub hierarchy: crate::EngineHierarchy,
    pub intrinsics: Arc<[crate::IntrinsicMember]>,
    pub fields: Arc<[dm_ir::OpaqueFieldBase]>,
}

#[derive(Clone, Copy)]
pub struct FrontendConfig<'a> {
    pub workers: usize,
    pub engine: Option<&'a EngineSeed>,
    pub observer: Option<&'a dyn Fn(FrontendProgress)>,
}
impl std::fmt::Debug for FrontendConfig<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FrontendConfig")
            .field("workers", &self.workers)
            .field("engine", &self.engine.map(|seed| seed.identity))
            .field("observer", &self.observer.is_some())
            .finish()
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontendStage {
    DirectivePlanning,
    Expansion,
    SourceIndexing,
    DeclarationParsing,
    DeclarationOrigins,
    TreeResolution,
    BodyIndexing,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProgressKind {
    Started,
    Advanced,
    Completed,
}
#[derive(Clone, Copy, Debug)]
pub struct FrontendProgress {
    pub stage: FrontendStage,
    pub kind: ProgressKind,
    pub elapsed: Duration,
    pub completed_items: usize,
    pub total_items: usize,
}
fn observe(
    config: FrontendConfig<'_>,
    stage: FrontendStage,
    kind: ProgressKind,
    elapsed: Duration,
    completed_items: usize,
    total_items: usize,
) {
    if let Some(observer) = config.observer {
        observer(FrontendProgress {
            stage,
            kind,
            elapsed,
            completed_items,
            total_items,
        });
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EngineModelStatus {
    pub identity: u128,
    pub schema: u128,
    pub type_count: usize,
    pub known_intrinsic_members: usize,
    pub member_catalog_complete: bool,
    pub typed_member_metadata_decoded: bool,
}

#[derive(Clone, Debug)]
pub struct ColdFrontend {
    pub timings: FrontendTimings,
    pub engine: Option<EngineModelStatus>,
    pub plan: DirectivePlan,
    pub expanded: ExpandedRegions,
    pub syntax: Arc<DeclarationSyntax>,
    /// Original grammar groups, before flattened declaration normalization.
    pub allocation_ledger: Arc<crate::allocation_ledger::AllocationLedger>,
    pub snapshot: TreeSnapshot,
    pub files: Arc<[SourceFile]>,
    source_by_path: Arc<HashMap<PathBuf, FileId>>,
    pub bodies: Arc<[BodyOccurrence]>,
    callable_roster: Arc<CallableRoster>,
    abi_settings_complete: bool,
    body_by_declaration: Arc<BodyIndex>,
    issued_bodies: Arc<[BodyOccurrence]>,
    issued_body_codes: Arc<[body_code::BodyCodeOwner]>,
    issued_settings: Arc<[Option<Arc<dm_ir::ProcedureMetadata>>]>,
    issued_syntax: Arc<DeclarationSyntax>,
    issued_arena: dm_preprocess::SourceText,
    /// Explicit linker projection. It never changes semantic override priority
    /// or reorders origins independently from their declaration targets.
    pub emission_order: Arc<[OccurrenceId]>,
    source_export_mapping: Arc<source_export_mapping::SourceExportMapping>,
    /// The plan region of every declaration (by declaration index), for the delta and the origin reuse of the next revision.
    declaration_regions: Arc<[u32]>,
    /// The expanded offset every declaration starts at, for the origin reuse of the next revision.
    declaration_starts: Arc<[u32]>,
    /// The source text hash of every plan region (`Provenance::region`).
    region_hashes: Arc<[u128]>,
    /// This revision's number in its session (`RetainedSemanticTree`), 0 for a one-shot build.
    pub revision: u64,
    /// What changed against the revision this one was built from; `None` when it was built without one (or its plan
    /// copied nothing), so a consumer recomputes everything.
    pub delta: Option<FrontendDelta>,
}

impl ColdFrontend {
    /// The expanded offset every declaration starts at, by declaration index (`TreeSnapshot::declarations` order).
    pub fn declaration_starts(&self) -> &[u32] {
        &self.declaration_starts
    }
    pub fn settings_owner_storage(&self) -> &Arc<[Option<Arc<dm_ir::ProcedureMetadata>>]> {
        &self.issued_settings
    }

    /// Aggregate authority is issued only after all current setting receipts agree
    /// with current metadata. Public compatibility mutation declines this path.
    pub fn callable_abi_roster(&self) -> Result<Option<&Arc<CallableAbiRoster>>, String> {
        let roster = self.callable_roster()?;
        Ok(
            (self.abi_settings_complete && Arc::ptr_eq(&self.syntax, &self.issued_syntax))
                .then(|| roster.abi())
                .flatten(),
        )
    }
    /// Borrow only the exact issued source-neutral roster beside current bodies.
    pub fn callable_roster(&self) -> Result<&Arc<CallableRoster>, String> {
        if !Arc::ptr_eq(&self.bodies, &self.issued_bodies)
            || !self.callable_roster.authenticates_tree(&self.snapshot.tree)
        {
            return Err("callable roster differs from current frontend issuance".into());
        }
        Ok(&self.callable_roster)
    }

    /// Borrow the issuer's declaration/settings projection without parsing an
    /// executable body. Occurrence and syntax addresses are checked together;
    /// unsupported setting ancestors and their original spans remain intact.
    pub fn compact_body(&self, occurrence: &BodyOccurrence) -> Result<ItemView<'_>, Diagnostic> {
        let reject = || Diagnostic {
            kind: DiagnosticKind::Internal,
            stage: DiagnosticStage::Internal,
            location: Some(occurrence.source.clone()),
            message: "body occurrence differs from compact frontend capture".into(),
        };
        if !Arc::ptr_eq(&self.syntax, &self.issued_syntax)
            || !self.expanded.text.same_view(&self.issued_arena)
        {
            return Err(reject());
        }
        let issued = self
            .body_by_declaration
            .get(&occurrence.declaration)
            .and_then(|index| self.issued_bodies.get(*index))
            .ok_or_else(reject)?;
        if issued.member != occurrence.member
            || issued.ast_path != occurrence.ast_path
            || issued.expanded_span != occurrence.expanded_span
        {
            return Err(reject());
        }
        let item = self
            .syntax
            .item_path(&occurrence.ast_path)
            .ok_or_else(reject)?;
        if item.span() != occurrence.expanded_span
            || !matches!(item.kind(), ItemKind::Proc | ItemKind::Verb)
        {
            return Err(reject());
        }
        Ok(item)
    }
    /// Current parser-issued settings proof, never constructible by callers.
    /// Unissued/custom syntax retains the ordinary extraction path.
    pub fn procedure_settings(
        &self,
        occurrence: &BodyOccurrence,
    ) -> Result<Option<IssuedProcedureSettings<'_>>, Diagnostic> {
        let compact = self.compact_body(occurrence)?;
        let index = self.body_by_declaration[&occurrence.declaration];
        Ok(self
            .issued_settings
            .get(index)
            .and_then(|owner| owner.as_ref())
            .map(|owner| IssuedProcedureSettings { compact, owner }))
    }
    /// Borrow exact captured procedure bytes without parsing executable syntax.
    /// This certifies source identity only; consumers still need their own
    /// immutable ABI/compiler receipt before skipping semantic preparation.
    pub fn body_input<'a>(
        &'a self,
        occurrence: &BodyOccurrence,
    ) -> Result<IssuedBodyInput<'a>, Diagnostic> {
        let compact = self.compact_body(occurrence)?;
        let issued = &self.issued_bodies[self.body_by_declaration[&occurrence.declaration]];
        let source = self
            .issued_arena
            .get(issued.expanded_span.range())
            .ok_or_else(|| internal("issued body lies outside captured arena"))?;
        Ok(IssuedBodyInput {
            issuer: self,
            occurrence: issued,
            compact,
            source,
        })
    }
    pub fn validate_body_input(
        &self,
        input: &IssuedBodyInput<'_>,
        occurrence: &BodyOccurrence,
    ) -> Result<(), Diagnostic> {
        let compact = self.compact_body(occurrence)?;
        let issued = &self.issued_bodies[self.body_by_declaration[&occurrence.declaration]];
        if !std::ptr::eq(self, input.issuer)
            || !std::ptr::eq(issued, input.occurrence)
            || !compact.same_node(input.compact)
        {
            return Err(internal(
                "body input was issued by a different frontend occurrence",
            ));
        }
        Ok(())
    }
    pub fn parse_body<'a>(
        &'a self,
        occurrence: &BodyOccurrence,
    ) -> Result<ParsedBody<'a>, Diagnostic> {
        self.compact_body(occurrence)?;
        let issued = &self.issued_bodies[self.body_by_declaration[&occurrence.declaration]];
        let item = dm_syntax::parse_proc_at_span(&self.issued_arena, issued.expanded_span)
            .map_err(|error| Diagnostic {
                kind: syntax_kind(error.kind),
                stage: DiagnosticStage::Syntax,
                location: self
                    .location(error.span.start)
                    .or_else(|| Some(occurrence.source.clone())),
                message: error.message,
            })?;
        Ok(ParsedBody {
            statements: None,
            statement_attempted: false,
            static_receipt: std::sync::OnceLock::new(),
            item,
            issuer: self,
            occurrence: issued,
        })
    }
    pub fn validate_parsed_body(
        &self,
        parsed: &ParsedBody<'_>,
        occurrence: &BodyOccurrence,
    ) -> Result<(), Diagnostic> {
        self.compact_body(occurrence)?;
        if !std::ptr::eq(self, parsed.issuer) || !std::ptr::eq(parsed.occurrence, occurrence) {
            return Err(internal(
                "parsed body was issued by a different frontend occurrence",
            ));
        }
        Ok(())
    }
    pub fn body(&self, occurrence: &BodyOccurrence) -> Result<Item, Diagnostic> {
        self.parse_body(occurrence).map(|parsed| parsed.item)
    }

    /// Current logical source span for a token in the joined expanded stream.
    /// Macro traces retain invocation/definition ancestry; character-level inverse
    /// substitution mapping is not claimed by this logical-line projection.
    pub fn location(&self, expanded_offset: usize) -> Option<SourceLocation> {
        Mapping {
            projection: Default::default(),
            plan: &self.plan,
            expanded: &self.expanded,
            files: &self.files,
            by_path: &self.source_by_path,
            hints: Default::default(),
        }
        .output(expanded_offset)
    }

    /// Exact logical debug path/line without allocating diagnostic provenance.
    /// Uses the same captured origin and validity checks as `location`.
    pub fn debug_site(&self, expanded_offset: usize) -> Option<(Arc<str>, usize)> {
        Mapping {
            projection: Default::default(),
            plan: &self.plan,
            expanded: &self.expanded,
            files: &self.files,
            by_path: &self.source_by_path,
            hints: Default::default(),
        }
        .debug_site(expanded_offset)
    }

    /// [`Self::debug_site`] with a 1-based byte column: where the offset falls in its source line when the expanded text there is a
    /// verbatim copy of the source, else (a macro expansion) the column of the origin's start, the invocation.
    /// A mapper for many [`Self::debug_site_column`] questions in a row: it remembers where the last answer was, so questions asked in
    /// source order (a body's tokens) skip the search over every origin.
    pub fn site_mapper(&self) -> SiteMapper<'_> {
        SiteMapper(Mapping {
            projection: Default::default(),
            plan: &self.plan,
            expanded: &self.expanded,
            files: &self.files,
            by_path: &self.source_by_path,
            hints: Default::default(),
        })
    }
    pub fn debug_site_column(&self, expanded_offset: usize) -> Option<(Arc<str>, usize, usize)> {
        Mapping {
            projection: Default::default(),
            plan: &self.plan,
            expanded: &self.expanded,
            files: &self.files,
            by_path: &self.source_by_path,
            hints: Default::default(),
        }
        .debug_site_column(expanded_offset)
    }
    pub fn source(&self, id: FileId) -> Option<&SourceFile> {
        self.files.get(id.index())
    }

    pub fn maps(&self) -> impl Iterator<Item = &Path> {
        self.plan.non_text(NonTextKind::Map)
    }

    pub fn skins(&self) -> impl Iterator<Item = &Path> {
        self.plan.non_text(NonTextKind::Skin)
    }
}

/// Immutable owned frontend revision. Hosts may share/move it but cannot mutate
/// the enclosed public compatibility model or expose its Arc for replacement.
#[derive(Clone, Debug)]
pub struct FrontendRevision(Arc<ColdFrontend>);
impl FrontendRevision {
    pub fn new(frontend: ColdFrontend) -> Self {
        Self(Arc::new(frontend))
    }
    pub fn issuance(&self) -> FrontendIssuance {
        FrontendIssuance(Arc::downgrade(&self.0))
    }
}
impl std::ops::Deref for FrontendRevision {
    type Target = ColdFrontend;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
/// A weak identity retains only the fixed frontend control block after payload
/// destruction, never a strong source arena or copied provenance ledger.
#[derive(Clone, Debug)]
pub struct FrontendIssuance(std::sync::Weak<ColdFrontend>);
impl FrontendIssuance {
    pub fn matches(&self, revision: &FrontendRevision) -> bool {
        std::sync::Weak::ptr_eq(&self.0, &Arc::downgrade(&revision.0))
    }
}

/// A bounded executable parse tied to an immutable source capture. Callers may
/// inspect its AST, but cannot replace it or manufacture its source authority.
pub struct IssuedProcedureSettings<'a> {
    compact: ItemView<'a>,
    owner: &'a Arc<dm_ir::ProcedureMetadata>,
}
impl IssuedProcedureSettings<'_> {
    pub fn authenticates(&self, item: ItemView<'_>, metadata: &dm_ir::ProcedureMetadata) -> bool {
        self.compact.same_node(item)
            && (Arc::ptr_eq(&self.owner.settings, &metadata.settings)
                || self.owner.settings.as_ref() == metadata.settings.as_ref())
    }
}
pub struct IssuedBodyInput<'a> {
    issuer: &'a ColdFrontend,
    occurrence: &'a BodyOccurrence,
    compact: ItemView<'a>,
    source: &'a str,
}
impl<'a> IssuedBodyInput<'a> {
    /// Lexical prefilter minted with the exact relative source recipe. This is
    /// only a candidate fact; actual declarations still require semantic capture.
    pub fn may_contain_stored_declarations(&self) -> bool {
        self.occurrence.stored_candidates
    }
    pub fn source(&self) -> &'a str {
        self.source
    }
    /// Current lexical context outside the envelope, issued from the same private arena.
    pub fn termination(&self) -> dm_syntax::BodyTermination {
        dm_syntax::termination_after_with_context(
            &self.issuer.issued_arena,
            self.occurrence.expanded_span.end,
            &|offset| self.issuer.issued_syntax.declaration_header_at(offset),
        )
    }
    pub fn compact(&self) -> ItemView<'_> {
        self.compact
    }
    pub fn occurrence(&self) -> &'a BodyOccurrence {
        self.occurrence
    }
}

#[path = "frontend_relative_declarations.rs"]
mod relative_declarations;
#[path = "frontend_body_code.rs"]
mod body_code;
pub use body_code::IssuedBodyCode;
#[path = "frontend_body_archive.rs"]
mod body_archive;
pub use body_archive::{ArchivedBody, BodyArchive};
pub use relative_declarations::BodyCodeIdentity;
pub use relative_declarations::{CurrentSyntaxChunk, DeclarationSyntax, ItemView, RelativeSyntax};
#[path = "body_arena.rs"]
mod body_arena;
pub use body_arena::{BodyArena, BodyArenaStorage};

#[path = "frontend_static_receipt.rs"]
mod static_receipt;
pub use static_receipt::{IssuedStaticPlan, RelativeStaticPlan};
#[path = "frontend_expression_site.rs"]
mod expression_site;

pub struct ParsedBody<'a> {
    static_receipt: std::sync::OnceLock<Result<Arc<IssuedStaticPlan>, String>>,
    item: Item,
    statements: Option<Arc<StatementBody>>,
    statement_attempted: bool,
    issuer: &'a ColdFrontend,
    occurrence: &'a BodyOccurrence,
}
/// A typed statement tree issued from an exact lossless procedure parse.
/// Full lossless children are released once the target admits this model.
pub struct StatementBody {
    parsed: dm_syntax::ParsedBody,
    declaration_headers: std::collections::HashSet<(usize, usize)>,
    stored_candidates: bool,
}
impl StatementBody {
    pub fn parsed(&self) -> &dm_syntax::ParsedBody {
        &self.parsed
    }
    pub fn declaration_header_storage(&self) -> (usize, usize) {
        (
            self.declaration_headers.len(),
            self.declaration_headers.capacity(),
        )
    }
    pub fn may_contain_stored_declarations(&self) -> bool {
        self.stored_candidates
    }
    pub(crate) fn declaration_headers(&self) -> &std::collections::HashSet<(usize, usize)> {
        &self.declaration_headers
    }
    pub fn view(&self) -> dm_syntax::StatementView<'_> {
        dm_syntax::StatementView::all(&self.parsed.statements)
    }
}
impl ParsedBody<'_> {
    pub fn item(&self) -> &Item {
        &self.item
    }
    pub fn occurrence(&self) -> &BodyOccurrence {
        self.occurrence
    }
    /// Consume this issued parse without copying its executable items.
    pub fn into_item(self) -> Item {
        self.item
    }
    pub fn statement_attempted(&self) -> bool {
        self.statement_attempted
    }
    pub fn statement_body(&self) -> Option<&StatementBody> {
        self.statements.as_deref()
    }
    pub fn shared_statement_body(&self) -> Option<Arc<StatementBody>> {
        self.statements.clone()
    }
    pub fn into_parts(self) -> (Item, Option<Arc<StatementBody>>) {
        (self.item, self.statements)
    }
    pub(super) fn admit_statements(
        mut self,
        supported: fn(&[dm_syntax::Statement]) -> bool,
    ) -> Self {
        self.statement_attempted = true;
        self.statements = Some(body_archive::parse_statements(
            &mut self.item,
            &self.issuer.issued_arena,
            &self.issuer.issued_syntax,
            supported,
        ));

        self
    }
}

struct Captured<'a, P> {
    provider: &'a P,
    sources: RefCell<BTreeMap<PathBuf, dm_preprocess::SourceText>>,
}

impl<P: SourceProvider> SourceProvider for Captured<'_, P> {
    fn prefetch_sources(&self, paths: &[PathBuf]) {
        self.provider.prefetch_sources(paths);
    }
    fn prepared_source(
        &self,
        path: &Path,
    ) -> Option<Arc<dm_preprocess::regions::prepared_source::PreparedSource>> {
        let prepared = self.provider.prepared_source(path)?;
        self.sources
            .borrow_mut()
            .insert(path.to_owned(), prepared.original().clone());
        Some(prepared)
    }
    fn read(&self, path: &Path) -> Result<String, String> {
        let source = self.provider.read(path)?;
        self.sources.borrow_mut().insert(
            path.to_owned(),
            dm_preprocess::SourceText::from(source.as_str()),
        );
        Ok(source)
    }
    fn revision(&self) -> Option<u64> {
        self.provider.revision()
    }
    fn changes_since(&self, revision: u64) -> Option<Arc<std::collections::BTreeSet<PathBuf>>> {
        self.provider.changes_since(revision)
    }
}

/// Build a resolved source model from a captured provider. Map/resource consumers
/// receive the ordered non-text ledger and terminal FILE_DIR domain afterward.
#[cfg(test)]
#[path = "frontend_ast_capacity.rs"]
mod ast_capacity;
#[path = "frontend_pipeline.rs"]
mod pipeline;
pub use pipeline::{
    build, build_with_config, build_with_executor, build_with_executor_and_semantic_state,
    build_with_expansion_memo,
};
#[path = "frontend_semantic_state.rs"]
mod semantic_state;
#[path = "frontend_symbol_catalog.rs"]
pub(crate) mod symbol_catalog;
pub use crate::owner_normalization::NormalizationStorageView;
pub use semantic_state::{RetainedSemanticTree, StoredTrees};
pub(crate) use semantic_state::GraphStore;
/// The format version of a stored front-end tree (part of its cache key).
pub const STORED_TREE_VERSION: u32 = crate::tree_codec::VERSION;
#[path = "frontend_grammar_roster.rs"]
mod grammar_roster;
pub use grammar_roster::{GrammarAnswer, GrammarDescriptors, GrammarQuery};
#[path = "frontend_declaration_state.rs"]
mod declaration_state;
pub(crate) use declaration_state::Contribution;
pub use declaration_state::{
    ChunkSourceAnswer, DeclarationContributionView, DeclarationRequest, DeclarationRetentionStats,
    DeclarationStorageView,
};
#[path = "frontend_parse.rs"]
mod declaration_parse;
#[cfg(test)]
use declaration_parse::parse_declarations;
use declaration_parse::ParsedDeclarations;

#[path = "chunkfacts.rs"]
mod chunkfacts;

fn syntax_kind(kind: dm_syntax::DiagnosticKind) -> DiagnosticKind {
    if kind == dm_syntax::DiagnosticKind::Unsupported {
        DiagnosticKind::UnsupportedModel
    } else {
        DiagnosticKind::SourceError
    }
}

fn internal(message: &str) -> Diagnostic {
    Diagnostic {
        kind: DiagnosticKind::Internal,
        stage: DiagnosticStage::Internal,
        message: message.into(),
        location: None,
    }
}

fn shift_items(items: &mut [Item], offset: usize) {
    for item in items {
        item.span.start += offset;
        item.span.end += offset;
        item.header_span.start += offset;
        item.header_span.end += offset;
        shift_items(&mut item.children, offset);
    }
}

fn compact_declarations(items: Vec<Item>, offset: usize) -> Vec<Item> {
    items
        .into_iter()
        .map(|mut item| {
            item.span.start += offset;
            item.span.end += offset;
            item.header_span.start += offset;
            item.header_span.end += offset;
            if matches!(item.kind, ItemKind::Proc | ItemKind::Verb) {
                item.children = crate::settings::compact_setting_items(item.children);
            }
            item.children = compact_declarations(item.children, offset);
            item
        })
        .collect()
}

fn source_span(file: FileId, span: dm_syntax::Span) -> Result<Span, Vec<Diagnostic>> {
    Ok(Span {
        file,
        start: u32::try_from(span.start).map_err(|_| vec![internal("source span exceeds u32")])?,
        end: u32::try_from(span.end).map_err(|_| vec![internal("source span exceeds u32")])?,
    })
}

#[path = "frontend_source_export_mapping.rs"]
mod source_export_mapping;
pub use source_export_mapping::SourceExportMapping;
#[path = "frontend_source_projection.rs"]
mod source_projection;
#[path = "frontend_expansion_site.rs"]
mod expansion_site;
pub use expansion_site::InvocationOutput;
/// See [`ColdFrontend::site_mapper`].
pub struct SiteMapper<'a>(Mapping<'a>);
impl SiteMapper<'_> {
    /// [`ColdFrontend::debug_site`] through this mapper's remembered row, so questions asked in ascending order (a body's
    /// debug anchors) do not search every origin row each time.
    pub fn debug_site(&self, expanded_offset: usize) -> Option<(Arc<str>, usize)> {
        self.0.debug_site(expanded_offset)
    }
    pub fn debug_site_column(&self, expanded_offset: usize) -> Option<(Arc<str>, usize, usize)> {
        self.0.debug_site_column(expanded_offset)
    }
    /// The macro invocation written in the source whose expansion holds the expanded byte at `expanded_offset`
    /// (`frontend_expansion_site.rs`); `None` for a byte copied from the source or a row it cannot align.
    pub fn invocation_output(&self, expanded_offset: usize) -> Option<InvocationOutput<'_>> {
        self.0.invocation_output(expanded_offset)
    }
}
#[derive(Clone, Copy)]
struct MappingParts<'a> {
    plan: &'a DirectivePlan,
    expanded: &'a ExpandedRegions,
    files: &'a [SourceFile],
    by_path: &'a HashMap<PathBuf, FileId>,
}
impl<'a> MappingParts<'a> {
    fn mapping(self) -> Mapping<'a> {
        Mapping {
            projection: Default::default(),
            plan: self.plan,
            expanded: self.expanded,
            files: self.files,
            by_path: self.by_path,
            hints: Default::default(),
        }
    }
}
/// Where an invocation whose name ends at `name_end` ends in `source`: after its parenthesized arguments when it has them (strings and
/// nested parentheses skipped), else at its name.
fn invocation_end(source: &[u8], name_end: usize) -> usize {
    let mut i = name_end;
    while i < source.len() && matches!(source[i], b' ' | b'\t') {
        i += 1;
    }
    if source.get(i) != Some(&b'(') {
        return name_end;
    }
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    while i < source.len() {
        let b = source[i];
        match quote {
            Some(q) => {
                if b == b'\\' {
                    i += 1;
                } else if b == q {
                    quote = None;
                }
            }
            None => match b {
                b'"' | b'\'' => quote = Some(b),
                b'(' | b'[' => depth += 1,
                b')' | b']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return i + 1;
                    }
                }
                _ => {}
            },
        }
        i += 1;
    }
    name_end
}

struct Mapping<'a> {
    projection: source_projection::CurrentSourceProjection,
    plan: &'a DirectivePlan,
    expanded: &'a ExpandedRegions,
    files: &'a [SourceFile],
    by_path: &'a HashMap<PathBuf, FileId>,
    /// Where the last two questions were answered: declarations and bodies are asked about in
    /// source order, so the next answer is almost always the same file and the same or a nearby row.
    hints: MappingHints,
}
#[derive(Default)]
struct MappingHints {
    file: std::cell::Cell<Option<(usize, FileId)>>,
    row: std::cell::Cell<usize>,
}

impl<'a> Mapping<'a> {
    /// What the mapping reads, without its lookup hints and projection cache: a worker of a parallel pass makes its own
    /// mapping from it (`MappingParts::mapping`).
    fn parts(&self) -> MappingParts<'a> {
        MappingParts { plan: self.plan, expanded: self.expanded, files: self.files, by_path: self.by_path }
    }
    fn origin(&self, offset: usize) -> Option<ExpandedOriginView<'_>> {
        let index = self
            .expanded
            .origins
            .partition_point_near(self.hints.row.get(), |origin| origin.output_span.end <= offset);
        self.hints.row.set(index);
        self.expanded
            .origins
            .get(index)
            .or_else(|| self.expanded.origins.last())
    }
    /// The file of a path, remembering the last answer by the path allocation (every row of a
    /// file shares one).
    fn file_of(&self, path: &Arc<PathBuf>) -> Option<FileId> {
        let pointer = Arc::as_ptr(path) as usize;
        if let Some((known, file)) = self.hints.file.get() {
            if known == pointer {
                return Some(file);
            }
        }
        let file = *self.by_path.get(path.as_ref())?;
        self.hints.file.set(Some((pointer, file)));
        Some(file)
    }
    fn debug_site(&self, offset: usize) -> Option<(Arc<str>, usize)> {
        let origin = self.origin(offset)?;
        let occurrence = self.plan.regions[origin.region].occurrence;
        let file = self.file_of(origin.origin.path)?;
        source_span(file, origin.source_span).ok()?;
        Some((
            self.plan.occurrences[occurrence].semantic_path.clone(),
            origin.origin.source_line,
        ))
    }
    fn debug_site_column(&self, offset: usize) -> Option<(Arc<str>, usize, usize)> {
        let (path, line) = self.debug_site(offset)?;
        let origin = self.origin(offset)?;
        let file = self.file_of(origin.origin.path)?;
        let starts = &self.files.get(file.index())?.line_starts;
        let (out, src) = (origin.output_span, origin.source_span);
        let source_len = src.end - src.start;
        let delta = offset.saturating_sub(out.start);
        // Only the invocations written in this statement's own source: an expansion nested in a replacement or an argument rescan
        // carries a span in that text, not in the source, so its name is not found at the position it names.
        let source_text = self.files.get(file.index())?.text.as_str().as_bytes();
        let expansions: Vec<_> = origin
            .macro_expansions
            .iter()
            .filter(|e| source_text.get(src.start + e.invocation_span.start..).is_some_and(|rest| rest.starts_with(e.name.as_bytes())))
            .collect();
        // Text before the first macro invocation and after the last one is copied verbatim: measure from the origin's start or
        // end. Inside an expansion, dreammaker places the tokens at the invocation.
        let from_start = src.start + delta.min(source_len);
        let from_end = src.end.saturating_sub(out.end.saturating_sub(offset));
        // Invocation spans are relative to the origin's source start.
        let first = expansions.iter().map(|e| src.start + e.invocation_span.start).min();
        let last = expansions.iter().map(|e| src.start + e.invocation_span.end).max();
        let _ = last;
        // A candidate source position is right when the source text there is the expanded text at `offset` (a window of a few
        // bytes): before the first invocation measure from the origin's start, after an expansion from its end.
        let expanded = self.expanded.text.as_str().as_bytes();
        let source = self.files.get(file.index())?.text.as_str().as_bytes();
        let window = 6usize;
        let matches = |p: usize| {
            let a = expanded.get(offset..(offset + window).min(expanded.len()));
            let b = source.get(p..(p + window).min(source.len()));
            matches!((a, b), (Some(a), Some(b)) if !a.is_empty() && a.len() == b.len() && a == b)
        };
        let leading = expansions.is_empty() || first.is_some_and(|f| from_start < f);
        // The expander may lay a statement over several lines out on other rows (`animate(\n\t\ta,\n...)`): walk the expanded
        // text and the source together from the origin's start, or back from its end, matching the non-blank bytes, up to the
        // first (from the end: last) invocation. Exact where the text was copied verbatim, whatever its whitespace.
        let is_blank = |b: u8| b == b' ' || b == b'\t' || b == b'\r' || b == b'\n' || b == b'\\';
        let invocation_at = |p: usize| expansions.iter().any(|e| (src.start + e.invocation_span.start..src.start + e.invocation_span.end).contains(&p));
        // Bounded: an origin of a long statement (a big list) is placed by the estimate below instead.
        const WALK_LIMIT: usize = 8192;
        // An output row may map the whole statement's source span (one origin per row of a statement laid out over several), so
        // the row is aligned where its own text is: the first source position, outside any invocation, from which the row's
        // non-blank bytes match up to the row's end (or an invocation). The walk then reads `offset`'s place on the way.
        let walk_forward = || -> Option<usize> {
            if offset.saturating_sub(out.start) > WALK_LIMIT {
                return None;
            }
            let row_end = out.end.min(expanded.len());
            let s_end = src.end.min(source.len());
            let mut row = out.start;
            while row < offset && is_blank(expanded[row]) {
                row += 1;
            }
            let lead = *expanded.get(row)?;
            let try_from = |start: usize| -> Option<usize> {
                let (mut e, mut s) = (row, start);
                let mut at = None;
                loop {
                    while e < row_end && is_blank(expanded[e]) {
                        e += 1;
                    }
                    while s < s_end && is_blank(source[s]) {
                        s += 1;
                    }
                    if e >= offset && at.is_none() {
                        if e != offset {
                            return None;
                        }
                        at = Some(s);
                    }
                    if e >= row_end || (s < s_end && invocation_at(s)) {
                        return at;
                    }
                    if s >= s_end || expanded[e] != source[s] {
                        return None;
                    }
                    e += 1;
                    s += 1;
                }
            };
            let mut budget = WALK_LIMIT;
            let mut c = src.start;
            while c < s_end && budget > 0 {
                if source[c] == lead && !invocation_at(c) {
                    if let Some(found) = try_from(c) {
                        return Some(found);
                    }
                    budget = budget.saturating_sub(64);
                }
                c += 1;
            }
            None
        };
        let walk_back = || -> Option<usize> {
            // Pointers one past the byte compared next.
            let (mut e, mut s) = (out.end.min(expanded.len()), src.end.min(source.len()));
            if offset >= e || e - offset > WALK_LIMIT {
                return None;
            }
            loop {
                while e > offset + 1 && is_blank(expanded[e - 1]) {
                    e -= 1;
                }
                while s > src.start && is_blank(source[s - 1]) {
                    s -= 1;
                }
                if s <= src.start || invocation_at(s - 1) {
                    return None;
                }
                if expanded[e - 1] != source[s - 1] {
                    return None;
                }
                if e - 1 == offset {
                    return Some(s - 1);
                }
                e -= 1;
                s -= 1;
            }
        };
        let aligned = if expanded.get(offset).copied().is_some_and(is_blank) { None } else { walk_forward().or_else(walk_back) };
        let found = if let Some(p) = aligned {
            Some(p)
        } else if leading && matches(from_start) {
            Some(from_start)
        } else if matches(from_end) {
            Some(from_end)
        } else {
            // The expander may lay one source span (a statement over several lines) out as several output rows, so offsets from the
            // origin's start drift: find the expanded text itself in the source span, nearest the estimate, outside any invocation.
            let rest = expanded.get(offset..).unwrap_or(&[]);
            let end = rest.iter().take(16).position(|&b| b == b'\n' || b == b'\r').unwrap_or(16.min(rest.len()));
            let needle = &rest[..end];
            let inside = |p: usize| expansions.iter().any(|e| (src.start + e.invocation_span.start..src.start + e.invocation_span.end).contains(&p));
            let hay = source.get(src.start..src.end.min(source.len())).unwrap_or(&[]);
            let found = (needle.len() >= 3)
                .then(|| {
                    hay.windows(needle.len())
                        .enumerate()
                        .filter(|(_, w)| *w == needle)
                        .map(|(i, _)| src.start + i)
                        .filter(|&p| !inside(p))
                        .min_by_key(|&p| p.abs_diff(from_start))
                })
                .flatten();
            found.or(expansions.is_empty().then_some(from_start))
        };
        if let Ok(probe) = std::env::var("SITE_COLUMN_TRACE") {
            if probe == "1" || path.ends_with(&probe) {
                eprintln!("site {offset} {path}:{line}: output {:?} source {:?} found {found:?}", origin.output_span, origin.source_span);
            }
        }
        // A position inside an invocation written in the source (a function-like macro's argument, copied into its expansion): dreammaker
        // places every token of an expansion at the invocation.
        let found = found.map(|pos| {
            expansions
                .iter()
                .map(|e| (src.start + e.invocation_span.start, invocation_end(source, src.start + e.invocation_span.end)))
                .find(|&(start, end)| start < pos && pos < end)
                .map_or(pos, |(start, _)| start)
        });
        // Found: the physical line and column. Otherwise (inside an expansion) dreammaker places the token at the invocation: the
        // nearest invocation start before the position, on `debug_site`'s line.
        let (line, column) = match found {
            Some(pos) => {
                let row = starts.partition_point(|&s| s <= pos).saturating_sub(1);
                (row + 1, pos - starts.get(row).copied().unwrap_or(0) + 1)
            }
            None => {
                let pos = expansions.iter().map(|e| src.start + e.invocation_span.start).filter(|&s| s <= from_start).max().unwrap_or(src.start);
                let row = starts.partition_point(|&s| s <= pos).saturating_sub(1);
                if row + 1 == line { (line, pos - starts.get(row).copied().unwrap_or(0) + 1) } else { (line, 1) }
            }
        };
        Some((path, line, column))
    }
    fn output(&self, offset: usize) -> Option<SourceLocation> {
        let origin = self.origin(offset)?;
        let occurrence = self.plan.regions[origin.region].occurrence;
        source_export_mapping::source_location_in(
            self.file_of(origin.origin.path)?,
            origin,
            &self.plan.occurrences[occurrence].path,
            &self.plan.occurrences[occurrence].semantic_path,
            self.plan.regions[origin.region].encounter_ordinal,
            occurrence,
            self.include_chain(occurrence),
        )
    }

    fn line(&self, path: &Path, line: usize) -> Option<SourceLocation> {
        let file = *self.by_path.get(path)?;
        let source = &self.files[file.index()];
        let start = *source
            .line_starts
            .get(line.saturating_sub(1))
            .unwrap_or(&source.text.len());
        let end = *source.line_starts.get(line).unwrap_or(&source.text.len());
        let occurrence = self
            .plan
            .occurrences
            .iter()
            .position(|occurrence| occurrence.path.as_path() == path)?;
        Some(SourceLocation {
            span: source_span(file, dm_syntax::Span::new(start, end)).ok()?,
            path: self.plan.occurrences[occurrence].path.clone(),
            semantic_path: self.plan.occurrences[occurrence].semantic_path.clone(),
            line,
            encounter_ordinal: self
                .plan
                .regions
                .iter()
                .find(|region| {
                    region.occurrence == occurrence
                        && region.source_span.start <= start
                        && start <= region.source_span.end
                })
                .map_or(occurrence, |region| region.encounter_ordinal),
            include_occurrence: occurrence,
            include_chain: self.include_chain(occurrence),
            macro_expansions: Arc::new(Vec::new()),
        })
    }
    fn chain(&self, mut occurrence: usize) -> Vec<usize> {
        let mut chain = vec![occurrence];
        while let Some(parent) = self.plan.occurrences[occurrence].parent {
            chain.push(parent);
            occurrence = parent;
        }
        chain.reverse();
        chain
    }
}

#[path = "frontend_duplicate_diagnostics.rs"]
mod duplicate_diagnostics;

fn resolution_error(
    error: &SnapshotError,
    skeletons: &[Skeleton],
    origins: &[crate::Provenance],
    mapping: &Mapping<'_>,
    opaque_engine: bool,
    symbols: &SymbolTable,
    intrinsics: &[crate::IntrinsicMember],
) -> Diagnostic {
    let index = match &error {
        SnapshotError::Tree(crate::TreeError::Duplicate { owner, name, kind }
            | crate::TreeError::MissingOverride { owner, name, kind }) => skeletons.iter().rposition(|skeleton| matches!(skeleton,
                Skeleton::Member { owner: found_owner, name: found_name, kind: found_kind, .. } if found_owner == owner && found_name == name && found_kind == kind)),
        SnapshotError::Tree(crate::TreeError::ConflictingParent(path)
            | crate::TreeError::InheritanceCycle(path)) => skeletons.iter().rposition(|skeleton| matches!(skeleton, Skeleton::Type { path: found, explicit_parent: Some(_), .. } if found == path)).or_else(|| skeletons.iter().rposition(|skeleton| matches!(skeleton, Skeleton::Type { path: found, .. } if found == path))),
        SnapshotError::Tree(crate::TreeError::MissingParent(path)) => skeletons.iter().rposition(|skeleton| matches!(skeleton, Skeleton::Type { explicit_parent: Some(parent), .. } if parent == path)),
        _ => None,
    };
    let location = index
        .and_then(|index| origins.get(index))
        .and_then(|origin| {
            let source = mapping.files.get(origin.span.file.index())?;
            let line = source
                .line_starts
                .partition_point(|start| *start <= origin.span.start as usize);
            mapping.line(&source.path, line)
        });
    Diagnostic {
        kind: match &error {
            // A partial engine inventory cannot prove a built-in absent; a name
            // that is no BYOND built-in anywhere is still the author's error.
            SnapshotError::Tree(crate::TreeError::MissingOverride { owner, name, kind })
                if opaque_engine
                    && (intrinsics.iter().any(|member| {
                        member.name == *name
                            && member.kind == *kind
                            && authored_ancestry(*owner, skeletons, symbols).contains(&member.owner)
                    })
                        || symbols.text(*name).is_none_or(|name| {
                        let plain = plain_datum_owner(*owner, skeletons, symbols);
                        match kind {
                            MemberKind::Var => dm_ir::builtin_names::is_builtin_var_in(plain, name),
                            MemberKind::Proc | MemberKind::Verb => {
                                dm_ir::builtin_names::is_builtin_proc_in(plain, name)
                            }
                        }
                    })) =>
            {
                DiagnosticKind::UnsupportedModel
            }
            SnapshotError::Inventory(_) => DiagnosticKind::Internal,
            SnapshotError::Origins(_)
            | SnapshotError::Tree(
                crate::TreeError::Symbol(_)
                | crate::TreeError::ConflictingIntrinsicField { .. }
                | crate::TreeError::UnknownSymbol(_)
                | crate::TreeError::TooManyNodes,
            ) => DiagnosticKind::Internal,
            _ => DiagnosticKind::SourceError,
        },
        stage: DiagnosticStage::Resolution,
        message: resolution_message(error, symbols),
        location,
    }
}

#[path = "frontend_resolution_messages.rs"]
mod resolution_messages;
use resolution_messages::{authored_ancestry, plain_datum_owner, resolution_message};

/// What `collect_bodies` may take from the previous revision: its bodies, for the declarations whose origin was reused
/// (`origins[index] = (region, previous declaration)`), when the tree is the previous one.
struct BodyReuse<'a> {
    base: &'a ColdFrontend,
    origins: &'a [Option<(usize, u32)>],
    plan: &'a DirectivePlan,
}
impl BodyReuse<'_> {
    /// The source location of declaration `index`'s body, from the previous revision's body of the same declaration, with
    /// this plan's place: when the member and the body length are the same.
    fn source<'b>(
        &'b self,
        index: usize,
        member: MemberId,
        span: dm_syntax::Span,
        mapping: &Mapping<'_>,
    ) -> Option<(SourceLocation, &'b BodyOccurrence, usize)> {
        let (region, previous) = (*self.origins.get(index)?)?;
        let at = *self.base.body_by_declaration.get(&OccurrenceId(previous))?;
        let old = self.base.bodies.get(at)?;
        if old.member != member || old.expanded_span.end - old.expanded_span.start != span.end - span.start {
            return None;
        }
        let region_now = self.plan.regions.get(region)?;
        let occurrence = region_now.occurrence;
        let mut source = old.source.clone();
        source.encounter_ordinal = region_now.encounter_ordinal;
        if source.include_occurrence != occurrence {
            source.include_occurrence = occurrence;
            source.path = Arc::clone(&self.plan.occurrences[occurrence].path);
            source.semantic_path = Arc::clone(&self.plan.occurrences[occurrence].semantic_path);
            source.include_chain = mapping.include_chain(occurrence);
        }
        Some((source, old, at))
    }
}

/// The declaration whose expanded span starts at `start` and is a proc or verb (the last such one, by index, when several
/// start there), by binary search over `(start, declaration)` sorted by start and then index.
/// For bodies asked in ascending order, `cursor` remembers where the previous search ended, and the next
/// one walks forward from there (a few declarations lie between two bodies) instead of searching all 374k starts again, whose
/// cache misses were most of body indexing.
fn body_declaration_from(
    tree: &crate::SemanticTree,
    starts: &[(usize, usize)],
    start: usize,
    cursor: &mut Option<usize>,
) -> Option<(OccurrenceId, MemberId)> {
    const WALK: usize = 64;
    let first = match *cursor {
        Some(from) if from <= starts.len() && (from == 0 || starts[from - 1].0 < start) => {
            let window = &starts[from..(from + WALK).min(starts.len())];
            match window.iter().position(|&(at, _)| at >= start) {
                Some(offset) => from + offset,
                None if from + WALK >= starts.len() => starts.len(),
                None => from + WALK + starts[from + WALK..].partition_point(|&(at, _)| at < start),
            }
        }
        _ => starts.partition_point(|&(at, _)| at < start),
    };
    *cursor = Some(first);
    let mut found = None;
    for &(at, index) in &starts[first..] {
        if at != start {
            break;
        }
        if let Target::Member(member) = tree.declarations()[index] {
            if tree.member(member).is_some_and(|node| matches!(node.kind, MemberKind::Proc | MemberKind::Verb)) {
                found = Some((OccurrenceId(index as u32), member));
            }
        }
    }
    found
}

/// Each declaration's body ordinal, by declaration id: a dense table (one slot per declaration up to the last with a body), so
/// building it is a fill, not 120k hashed inserts.
#[derive(Debug, Default)]
pub struct BodyIndex {
    slots: Vec<usize>,
    len: usize,
}
impl BodyIndex {
    const NONE: usize = usize::MAX;
    pub(crate) fn new(bodies: &[BodyOccurrence]) -> Self {
        let size = bodies.iter().map(|body| body.declaration.0 as usize + 1).max().unwrap_or(0);
        let mut slots = vec![Self::NONE; size];
        for (index, body) in bodies.iter().enumerate() {
            // A declaration with two bodies keeps the last, as the map this replaces did.
            slots[body.declaration.0 as usize] = index;
        }
        let len = slots.iter().filter(|&&slot| slot != Self::NONE).count();
        Self { slots, len }
    }
    pub fn get(&self, declaration: &OccurrenceId) -> Option<&usize> {
        self.slots.get(declaration.0 as usize).filter(|&&slot| slot != Self::NONE)
    }
    /// How many declarations have a body.
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    /// The table's slots (for the heap census).
    pub fn capacity(&self) -> usize {
        self.slots.capacity()
    }
}
impl std::ops::Index<&OccurrenceId> for BodyIndex {
    type Output = usize;
    fn index(&self, declaration: &OccurrenceId) -> &usize {
        self.get(declaration).expect("declaration has a body")
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_bodies(
    syntax: &DeclarationSyntax,
    tree: &crate::SemanticTree,
    starts: &[(usize, usize)],
    mapping: &Mapping<'_>,
    bodies: &mut Vec<BodyOccurrence>,
    settings: &mut Vec<Option<Arc<dm_ir::ProcedureMetadata>>>,
    codes: &mut Vec<Arc<BodyCodeIdentity>>,
    executor: &dm_exec::BuildExecutor,
    reuse: Option<&BodyReuse<'_>>,
    previous_bodies: &mut Vec<Option<usize>>,
) -> Result<usize, Vec<Diagnostic>> {
    let started = std::time::Instant::now();
    let recipes: Vec<_> = syntax.body_recipes().collect();
    let recipes_elapsed = started.elapsed();
    let parts = mapping.parts();
    let reused = std::sync::atomic::AtomicUsize::new(0);
    // Every body in parallel chunks (each with its own lookup hints), joined in body order.
    let (previous, codes_out, settings_out, bodies_out): (Vec<_>, Vec<_>, Vec<_>, Vec<_>) =
        parallel::chunked_columns(executor, &recipes, |_, part| {
        let mapping = parts.mapping();
        let mut rows: (Vec<_>, Vec<_>, Vec<_>, Vec<_>) = parallel::Columns::with_capacity(part.len());
        let mut cursor = None;
        for recipe in part {
            let code = recipe.code_identity();
            let span = recipe.span();
            let declaration = body_declaration_from(tree, starts, span.start, &mut cursor)
                .ok_or_else(|| vec![internal("procedure body has no resolved declaration")])?;
            // A body without setting origins in a reused declaration takes its source location from the previous body.
            let reused_source = if recipe.settings().next().is_none() {
                reuse.and_then(|reuse| reuse.source(declaration.0 .0 as usize, declaration.1, span, &mapping))
            } else {
                None
            };
            if reused_source.is_some() {
                reused.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            // The previous body's path, when it is this body's (no new allocation for an unchanged body).
            let ast_path = match &reused_source {
                Some((_, old, _)) if recipe.has_path(&old.ast_path) => Arc::clone(&old.ast_path),
                _ => recipe.path(),
            };
            let previous = reused_source.as_ref().map(|(_, _, at)| *at);
            let source = match reused_source {
                Some((source, _, _)) => source,
                None => mapping
                    .output(span.start)
                    .ok_or_else(|| vec![internal("procedure body has no source origin")])?,
            };
            let setting_context_origins = recipe
                .settings()
                .map(|span| {
                    mapping
                        .output(span.start)
                        .ok_or_else(|| vec![internal("procedure setting has no current source origin")])
                })
                .collect::<Result<Vec<_>, _>>()?;
            let setting = recipe.settings_owner().and_then(|issued| {
                let current = tree.member(declaration.1)?.metadata.procedure.as_ref()?;
                (Arc::ptr_eq(&issued.settings, &current.settings)
                    || issued.settings.as_ref() == current.settings.as_ref())
                .then(|| Arc::clone(current))
            });
            rows.0.push(previous);
            rows.1.push(code);
            rows.2.push(setting);
            rows.3.push(
                BodyOccurrence {
                    stored_candidates: recipe.stored_candidates(),
                    declaration: declaration.0,
                    member: declaration.1,
                    ast_path,
                    expanded_span: span,
                    source,
                    setting_context_origins: setting_context_origins.into(),
                },
            );
        }
        Ok::<_, Vec<Diagnostic>>(rows)
    })?;
    let rows_elapsed = started.elapsed();
    *previous_bodies = previous;
    *codes = codes_out;
    *settings = settings_out;
    *bodies = bodies_out;
    crate::change_set::record_outcome(format!(
        "frontend bodies detail: recipes={:.3}s rows={:.3}s split={:.3}s",
        recipes_elapsed.as_secs_f64(),
        (rows_elapsed - recipes_elapsed).as_secs_f64(),
        (started.elapsed() - rows_elapsed).as_secs_f64(),
    ));
    Ok(reused.into_inner())
}

#[cfg(test)]
mod worker_facts_tests {
    use super::*;
    #[test]
    fn worker_declaration_facts_equal_complete_ast_adapter_and_allocation_order() {
        struct Source(String);
        impl dm_preprocess::SourceProvider for Source {
            fn read(&self, _: &std::path::Path) -> Result<String, String> {
                Ok(self.0.clone())
            }
        }
        let mut text = String::new();
        for index in 0..750 {
            text.push_str(&format!("/datum/unit{index}\n    var\n        list/obj/items\n        value = {index}\n    proc\n        read(arg = 2)\n            if(1)\n                set waitfor = 0\n            return value\n"));
        }
        text.push_str(
            "/datum/unit0/child\n    parent_type = /datum/unit1\n/datum/unit0/value = 7\n",
        );
        let source = Source(text);
        let plan = dm_preprocess::regions::plan_regions(
            std::path::Path::new("project.dme"),
            &source,
            &std::collections::BTreeMap::new(),
        );
        let expanded = dm_preprocess::regions::expand_regions_text(&plan, 1);
        for workers in [1, 2] {
            let parsed = parse_declarations(
                &expanded,
                FrontendConfig {
                    workers,
                    engine: None,
                    observer: None,
                },
                None,
            )
            .unwrap();
            assert!(parsed.diagnostics.is_empty());
            assert!(parsed.declaration_errors.is_empty());
            let ast = AstFile {
                items: parsed
                    .syntax
                    .items()
                    .map(|item| item.materialize())
                    .collect(),
                ..AstFile::default()
            };
            let mut expected =
                crate::from_ast(&ast, SymbolTable::default(), FileId(0), 0, 0).unwrap();
            let ledger =
                crate::allocation_ledger::capture(&ast.items, "/", &mut expected.symbols).unwrap();
            assert!(
                parsed
                    .adapted
                    .skeletons
                    .iter()
                    .eq(expected.skeletons.iter()),
                "worker skeleton order differs"
            );
            assert!(
                parsed.adapted.origins == expected.origins,
                "worker origins differ"
            );
            assert!(
                parsed.adapted.symbols.ordered() == expected.symbols.ordered(),
                "worker spelling dictionary differs"
            );
            assert!(
                parsed.allocation_ledger.events == ledger.events,
                "worker allocation order differs"
            );
        }
    }
}

pub(crate) use declaration_state::shared::SharedContributionStore;
pub(crate) use declaration_state::wave::ParseWaves;

#[cfg(test)]
#[path = "frontend_settings_receipt_tests.rs"]
mod settings_receipt_tests;
