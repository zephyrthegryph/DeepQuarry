//! Ordered directive planning and parallel expansion with caller-owned optional memoization.
//!
//! Source regions preserve directive encounter order separately from DME text
//! emission order. Macro snapshots share persistent ordered-map roots and Arc replacement bodies.
//! Even token-pasting retains the complete environment without duplicating it.

use crate::{Diagnostic, Macro, Origin, SourceProvider};
use dm_syntax::Span;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

mod directive_memo;
mod segment_lines;
mod intern_wire;
mod directives;
/// The macros every native preprocess starts with, before the caller's defines: (name, parameters, replacement). Another front end
/// that must see the same environment (dmbc analysis-parity's dreammaker parse) installs these.
pub fn predefined_macros() -> Vec<(String, Option<Vec<String>>, String)> {
    let functions = directives::FUNCTION_PREDEFINES.iter().map(|(n, r)| (n.to_string(), Some(vec!["message".to_string()]), r.to_string()));
    let objects = directives::OBJECT_PREDEFINES.iter().map(|(n, r)| (n.to_string(), None, r.to_string()));
    functions.chain(objects).collect()
}
mod plan_trace;
mod plan_codec;
pub use plan_codec::{
    encode_plan, plan_digest, restore_plan, stored_plan_header, stored_plan_key, PlanRestoreStats, RestoredPlan,
    STORED_PLAN_VERSION,
};
pub use plan_trace::{PlanReuse, PlanTimings, PlanTrace};
mod path_prefix;
pub use directive_memo::{DirectiveRecord, DIRECTIVE_VERSION};
mod environment;
pub mod prepared_source;
pub use environment::MacroEnvironment;
pub use segment_lines::SegmentLines;
mod reuse;
pub use reuse::{expand_regions_reusing, expansions_equal, plans_equal, ExpansionReuse};
mod expansion;
mod expansion_input;
mod joined_text;
pub use expansion_input::{share_expansion_inputs, ExpansionInputs};
mod origin_arena;
pub mod region_memo;
pub use region_memo::storage::ExpansionStorageView;
mod trace_arena;
pub use origin_arena::{ExpandedOriginArena, ExpandedOriginView, OriginIter, OriginView};
pub use region_memo::{
    ExpansionMemo, ExpansionRecord, FragmentRecord, EXPANSION_VERSION, FRAGMENT_VERSION,
};
#[cfg(test)]
mod reuse_tests;
#[cfg(test)]
mod tests;

pub use expansion::{
    expand_regions, expand_regions_text, expand_regions_text_with_executor,
    expand_regions_text_with_memo, expand_regions_with_executor, CarriedRun, CarriedText, ExpandedRegions,
};

/// An accepted or suppressed include directive, including its parent chain.
#[derive(Clone, Debug)]
pub struct IncludeOccurrence {
    pub path: Arc<PathBuf>,
    /// Include spelling emitted by __FILE__, distinct from the access identity.
    pub semantic_path: Arc<str>,
    pub parent: Option<usize>,
    pub directive_span: Span,
    pub directive_line: usize,
    pub suppressed: bool,
    return_cursor: Option<IncludeReturnCursor>,
    eof_cursor_line: Option<usize>,
    eof_cursor_encounter: Option<usize>,
}

/// Current directive planner authority; offsets are decoded physical source bytes.
#[derive(Clone, Copy, Debug)]
pub struct IncludeReturnCursor {
    parent_occurrence: usize,
    decoded_offset: usize,
    directive_anchor_line: Option<usize>,
    encounter_ordinal: Option<usize>,
}
impl IncludeReturnCursor {
    /// Ordered item-stream position issued immediately after the child returns.
    pub fn encounter_ordinal(self) -> Option<usize> {
        self.encounter_ordinal
    }
    pub fn parent_occurrence(self) -> usize {
        self.parent_occurrence
    }
    pub fn decoded_offset(self) -> usize {
        self.decoded_offset
    }
    /// Completed parent planning certified a following omitted directive.
    pub fn directive_anchor_line(self) -> Option<usize> {
        self.directive_anchor_line
    }
}
impl IncludeOccurrence {
    pub fn return_cursor(&self) -> Option<IncludeReturnCursor> {
        self.return_cursor
    }
    /// Logical reader EOF after completed planning, including unterminated last lines.
    /// Ordered item-stream position issued at successful occurrence EOF.
    pub fn eof_cursor_encounter(&self) -> Option<usize> {
        self.eof_cursor_encounter
    }
    pub fn eof_cursor_line(&self) -> Option<usize> {
        self.eof_cursor_line
    }
}

/// One logical source line; offsets refer to the original decoded source.
#[derive(Clone, Debug)]
pub struct RegionLine {
    pub source_span: Span,
    pub source_line: usize,
    /// Physical lines this logical line joins (backslash continuations).
    pub source_lines: usize,
    pub text: crate::SourceText,
}

/// Contiguous active text with one exact expansion environment. A region may
/// contain multiple segments when a define/undef changes its state mid-region.
#[derive(Clone, Debug)]
pub struct ExpansionSegment {
    pub lines: SegmentLines,
    pub macros: MacroEnvironment,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefinitionOrigin {
    pub path: Arc<PathBuf>,
    pub source_span: Span,
    pub source_line: usize,
}

/// One actually executed macro expansion, with its replacement ancestry. The
/// invocation span is relative to the expansion input, not an invented absolute
/// byte range when that input came from a replacement or argument rescan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MacroExpansion {
    pub name: Arc<str>,
    pub invocation_span: Span,
    pub replacement_chain: Arc<[Arc<str>]>,
    pub definition: Option<DefinitionOrigin>,
}

#[derive(Clone, Debug)]
pub enum MacroEffect {
    Define { name: String, definition: Macro },
    Undef { name: String },
    PushFileDir { path: PathBuf, definition: Macro },
    PopFileDir,
}

/// Maximal source interval between include directives. Directives and inactive
/// text remain inside its source extent, even when no text is emitted.
#[derive(Clone, Debug)]
pub struct IncludeRegion {
    pub occurrence: usize,
    pub source_span: Span,
    pub encounter_ordinal: usize,
    pub manifest_source: bool,
    /// Shared, so a region reused by a later plan is a pointer copy, not a copy of its lines.
    pub segments: Arc<Vec<ExpansionSegment>>,
    pub effects: Arc<Vec<MacroEffect>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NonTextKind {
    Map,
    Skin,
}

#[derive(Clone, Debug)]
pub enum OrderedItem {
    Text(usize),
    NonText {
        occurrence: usize,
        kind: NonTextKind,
    },
}

#[derive(Clone, Debug, Default)]
pub struct DirectivePlan {
    pub source_texts: BTreeMap<PathBuf, crate::SourceText>,
    pub occurrences: Vec<IncludeOccurrence>,
    pub regions: Vec<IncludeRegion>,
    pub items: Vec<OrderedItem>,
    /// Shared: a patched plan keeps the previous plan's set (a pointer copy, not 8k paths).
    pub dependencies: Arc<BTreeSet<PathBuf>>,
    /// Original decoded-source line starts, reused from lexical preparation.
    pub source_line_starts: BTreeMap<PathBuf, Arc<[usize]>>,
    pub diagnostics: Vec<Diagnostic>,
    /// `#warn` directives in active code, in encounter order; never failures.
    pub warnings: Vec<Diagnostic>,
    /// Parallel vector identifying each directive diagnostic's encounter item.
    pub diagnostic_ordinals: Vec<usize>,
    /// Shared: a patched plan keeps the previous plan's terminal macros (a pointer copy, not 20k definitions).
    pub final_macros: Arc<BTreeMap<String, Macro>>,
    /// Terminal resource domain; resource literals do not use token encounter
    /// FILE_DIR snapshots (see the unique-name paired fixtures).
    pub file_dirs: Vec<PathBuf>,
    pub project_dir: PathBuf,
    /// Reuse records of every include subtree this plan visited or reused, so the next request
    /// can adopt unchanged subtrees whole (`plan_regions_incremental`).
    pub trace: Option<Arc<plan_trace::PlanTrace>>,
    /// The provider's input revision this plan was made at (`SourceProvider::revision`).
    pub input_revision: Option<u64>,
    /// The caller's defines the plan was made with. A plan of other defines is a base for the ordered pass (it adopts
    /// the subtrees that read none of the differing macros), never for the changed-files patch.
    pub defines: BTreeMap<String, String>,
}

/// Sequentially interpret directives. Actual text expansion is a separate,
/// independently schedulable step after all region environments are frozen.
pub fn plan_regions<P: SourceProvider>(
    project: &Path,
    provider: &P,
    defines: &BTreeMap<String, String>,
) -> DirectivePlan {
    directives::plan(project, provider, defines)
}

pub fn plan_regions_with_memo<P: SourceProvider>(
    project: &Path,
    provider: &P,
    defines: &BTreeMap<String, String>,
    memo: &dyn ExpansionMemo,
) -> DirectivePlan {
    directives::plan_with_memo(project, provider, defines, Some(memo)).0
}

/// The ordered directive pass, adopting every include subtree of `previous` whose files, incoming
/// state and include context are unchanged instead of interpreting it again. The result equals a
/// full pass; `PlanReuse` says which regions are verbatim copies of the previous plan's.
pub fn plan_regions_incremental<P: SourceProvider>(
    project: &Path,
    provider: &P,
    defines: &BTreeMap<String, String>,
    memo: Option<&dyn ExpansionMemo>,
    previous: Option<&DirectivePlan>,
) -> (DirectivePlan, PlanReuse) {
    directives::plan_incremental(project, provider, defines, memo, previous)
}

/// As `plan_regions_incremental`, from a previous plan whose changed files are known instead of asked of the provider:
/// `changed` names every file `previous` read whose text differs now (a restored plan's, `restore_plan`). The result equals
/// a full pass.
pub fn plan_regions_after<P: SourceProvider>(
    project: &Path,
    provider: &P,
    defines: &BTreeMap<String, String>,
    memo: Option<&dyn ExpansionMemo>,
    previous: &DirectivePlan,
    changed: &BTreeSet<PathBuf>,
) -> (DirectivePlan, PlanReuse) {
    directives::plan_after(project, provider, defines, memo, previous, changed)
}

impl DirectivePlan {
    /// Source declaration projection follows directive encounter order.
    /// BYOND groups some output tables by owner; that is a LINK policy, not
    /// permission to defer all manifest declarations in the grammar pipeline.
    pub fn emission_regions(&self) -> impl Iterator<Item = usize> + '_ {
        self.items.iter().filter_map(|item| match item {
            OrderedItem::Text(index) => Some(*index),
            _ => None,
        })
    }

    pub fn semantic_path(&self, occurrence: usize) -> String {
        self.occurrences[occurrence].semantic_path.to_string()
    }

    pub fn non_text(&self, kind: NonTextKind) -> impl Iterator<Item = &Path> {
        self.items.iter().filter_map(move |item| match item {
            OrderedItem::NonText {
                occurrence,
                kind: item_kind,
            } if *item_kind == kind => Some(self.occurrences[*occurrence].path.as_path()),
            _ => None,
        })
    }
}

/// Lexical normalization preserves unresolved leading parents. It never
/// silently drops an external relative path component.
pub fn canonical_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Compare lexical filesystem containment without changing provider keys or
/// authored provenance. Only equivalent ordinary Windows drive spellings unify.
pub fn relative_filesystem_path(path: &Path, root: &Path) -> Option<PathBuf> {
    let path = path_prefix::equivalent_prefix(canonical_path(path));
    let root = path_prefix::equivalent_prefix(canonical_path(root));
    path.strip_prefix(root).ok().map(Path::to_path_buf)
}

/// Decode the literal operand using the ordered directive pass's exact path
/// spelling policy. This does not expand macros or select conditional includes.
pub fn literal_include_path(operand: &str) -> Option<PathBuf> {
    crate::parse_include(operand)
}

/// Expanded line provenance, retaining the source interval for analysis tools.
#[derive(Clone, Debug)]
pub struct ExpandedOrigin {
    pub origin: Origin,
    pub output_span: Span,
    pub source_span: Span,
    pub region: usize,
    pub macro_expansions: Arc<Vec<MacroExpansion>>,
}
