use super::prepared_source::PreparedLineView;
use super::*;
use crate::{expand_traced, DiagnosticKind, ExpandLocation};
use dm_syntax::{lex_spans, SpanToken};
use std::borrow::Cow;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Clone, Debug, Default)]
pub struct ExpandedRegions {
    /// Admission key of every region of the plan this expanded (see `ExpansionInputs`), kept so a
    /// later expansion that copies a region copies its key too.
    pub input_keys: Arc<Vec<Option<[u8; 16]>>>,
    pub text: crate::SourceText,
    /// Lex the joined stream once: declarations and expressions may cross
    /// include boundaries and cannot be parsed as independent file programs.
    pub tokens: Vec<SpanToken>,
    pub origins: ExpandedOriginArena,
    /// Declaration ordering projection; grammar is always parsed in encounter order.
    pub emission_regions: Vec<usize>,
    pub diagnostics: Vec<Diagnostic>,
    pub receipts: Vec<region_memo::RegionReceipt>,
    pub lexical_diagnostics: Vec<dm_syntax::Diagnostic>,
    /// The spans of `text` that `expand_regions_reusing` copied byte for byte from the previous expansion's text; `None` for a
    /// full expansion. Consumers that keep per-offset results of the previous revision reuse them for these spans instead of
    /// comparing or hashing the bytes again.
    pub carried: Option<Arc<CarriedText>>,
}

/// Which bytes of an expansion's text are copies of the previous expansion's (`ExpandedRegions::carried`). The claim is about two
/// exact storages: a consumer uses it only when `text` is a view of the expansion's own `text` and `previous` of the text its
/// remembered results were made from, so a text replaced after the fact (or a stale previous) falls back to the bytes.
#[derive(Clone, Debug)]
pub struct CarriedText {
    pub text: crate::WeakSourceText,
    pub previous: crate::WeakSourceText,
    /// Ascending, disjoint runs.
    pub runs: Vec<CarriedRun>,
}

/// `len` bytes at `start` of this text are the bytes at `previous_start` of the previous text, and the receipts `receipts` of
/// this expansion are the previous expansion's receipts from `previous_receipt` on (same records, same lengths, spans shifted).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarriedRun {
    pub start: usize,
    pub previous_start: usize,
    pub len: usize,
    pub receipts: (usize, usize),
    pub previous_receipt: usize,
}

impl CarriedText {
    /// Whether this claim describes `text` (copied from `previous`).
    pub fn describes(&self, text: &crate::SourceText, previous: &crate::WeakSourceText) -> bool {
        self.text.is_view_of(text) && self.previous.same_storage(previous)
    }
    /// The run that holds all of `start..start + len`, if any.
    pub fn run_holding(&self, start: usize, len: usize) -> Option<&CarriedRun> {
        let index = self.runs.partition_point(|run| run.start + run.len <= start);
        self.runs.get(index).filter(|run| run.start <= start && start + len <= run.start + run.len)
    }
    /// The previous text's offset of `offset` in a run.
    pub fn previous_offset(run: &CarriedRun, offset: usize) -> usize {
        offset - run.start + run.previous_start
    }
}

pub(super) struct RegionOutput {
    pub(super) text: crate::SourceText,
    pub(super) receipt: Option<Arc<region_memo::ExpansionRecord>>,
    /// Shared with every session that hydrated equal rows from the same record (`RowsPool`).
    pub(super) lines: Arc<output_lines::OutputLines>,
    pub(super) diagnostics: Vec<Diagnostic>,
}

/// Freeze directive state first, then expand independent regions in a bounded
/// scoped pool. Completion order never determines emission or diagnostics order.
pub fn expand_regions(plan: &DirectivePlan, workers: usize) -> ExpandedRegions {
    expand_regions_with_executor(
        plan,
        &dm_exec::BuildExecutor::new(workers).expect("expansion executor creation failed"),
    )
}

/// Large cold frontends lex bounded declaration chunks themselves. Retaining
/// millions of whole-project lexical spans would defeat the source arena model.
pub fn expand_regions_text(plan: &DirectivePlan, workers: usize) -> ExpandedRegions {
    expand_regions_text_with_executor(
        plan,
        &dm_exec::BuildExecutor::new(workers).expect("expansion executor creation failed"),
        None,
    )
}

pub fn expand_regions_text_with_memo(
    plan: &DirectivePlan,
    workers: usize,
    memo: &dyn region_memo::ExpansionMemo,
) -> ExpandedRegions {
    expand_regions_text_with_executor(
        plan,
        &dm_exec::BuildExecutor::new(workers).expect("expansion executor creation failed"),
        Some(memo),
    )
}
/// Expand on the build's shared workers without creating another pool.
pub fn expand_regions_with_executor(
    plan: &DirectivePlan,
    executor: &dm_exec::BuildExecutor,
) -> ExpandedRegions {
    expand_regions_inner(plan, executor, true, None)
}

/// Expand text with optional memo reuse on the explicitly supplied executor.
pub fn expand_regions_text_with_executor(
    plan: &DirectivePlan,
    executor: &dm_exec::BuildExecutor,
    memo: Option<&dyn region_memo::ExpansionMemo>,
) -> ExpandedRegions {
    expand_regions_inner(plan, executor, false, memo)
}

fn expand_regions_inner(
    plan: &DirectivePlan,
    executor: &dm_exec::BuildExecutor,
    retain_tokens: bool,
    memo: Option<&dyn region_memo::ExpansionMemo>,
) -> ExpandedRegions {
    let input_keys = memo
        .and_then(|memo| memo.input_admissions())
        .map(|admissions| admissions.retain_current(plan));
    let count = plan.regions.len();
    let worker_count = executor.workers().min(count.max(1));
    let outputs = if worker_count == 1 {
        (0..count)
            .map(|index| match memo {
                Some(memo) => region_memo::expand(plan, index, memo),
                None => expand_region(plan, index, None),
            })
            .collect()
    } else {
        let next = AtomicUsize::new(0);
        let outputs = Mutex::new((0..count).map(|_| None).collect::<Vec<_>>());
        executor.scope(|scope| {
            for _ in 0..worker_count {
                let next = &next;
                let outputs = &outputs;
                scope.spawn(move |_| {
                    let _profile = dm_profile::stage("frontend.expansion");
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= count {
                            break;
                        }
                        let output = match memo {
                            Some(memo) => region_memo::expand(plan, index, memo),
                            None => expand_region(plan, index, None),
                        };
                        outputs.lock().expect("expansion output lock poisoned")[index] =
                            Some(output);
                    }
                });
            }
        });
        outputs
            .into_inner()
            .expect("expansion output lock poisoned")
            .into_iter()
            .map(|output| output.expect("every assigned region has one expansion result"))
            .collect::<Vec<_>>()
    };
    let mut diagnostics = plan
        .diagnostics
        .iter()
        .cloned()
        .zip(plan.diagnostic_ordinals.iter().copied())
        .map(|(diagnostic, ordinal)| (ordinal, diagnostic.line, diagnostic))
        .collect::<Vec<_>>();
    for (index, output) in outputs.iter().enumerate() {
        diagnostics.extend(output.diagnostics.iter().cloned().map(|diagnostic| {
            (
                plan.regions[index].encounter_ordinal,
                diagnostic.line,
                diagnostic,
            )
        }));
    }
    diagnostics.sort_by_key(|(ordinal, line, _)| (*ordinal, *line));
    let origin_capacity = outputs.len();
    let text = match memo.and_then(|memo| memo.input_admissions()) {
        Some(admissions) => admissions.joined_text(plan, &outputs),
        None => super::joined_text::assemble(plan, &outputs),
    };
    let mut output_offset = 0usize;
    let mut result = ExpandedRegions {
        input_keys: Arc::new(input_keys.unwrap_or_default()),
        origins: ExpandedOriginArena::default(),
        diagnostics: diagnostics
            .into_iter()
            .map(|(_, _, diagnostic)| diagnostic)
            .collect(),
        emission_regions: plan.emission_regions().collect(),
        ..ExpandedRegions::default()
    };
    let mut origins = super::origin_arena::OriginArenaBuilder::with_capacity(origin_capacity);
    let mut outputs: Vec<_> = outputs.into_iter().map(Some).collect();
    // Grammar context crosses include boundaries, including DME type headers.
    // Deferred declaration ordering is a separate tree/link projection.
    for item in &plan.items {
        let OrderedItem::Text(index) = item else {
            continue;
        };
        let region = &plan.regions[*index];
        let output = outputs[*index]
            .take()
            .expect("a text region is emitted once");
        let path = plan.occurrences[region.occurrence].path.clone();
        let output_start = output_offset;
        output_offset += output.text.len();
        if let Some(record) = output.receipt {
            result.receipts.push(region_memo::RegionReceipt {
                region: *index,
                output: Span::new(output_start, output_offset),
                record,
                rows: output.lines.len(),
            });
        }
        origins.push_region(output.lines, output_start, *index, path);
    }
    result.origins = origins.finish();
    debug_assert_eq!(output_offset, text.len());
    result.text = text;
    if retain_tokens {
        let lexed = lex_spans(&result.text);
        result.tokens = lexed.tokens;
        result.lexical_diagnostics = lexed.diagnostics;
    }
    result
}

/// The line `__LINE__` reads on a logical line (measured against DreamMaker 516.1687): the physical line it ends on,
/// plus one for every line a still-open parenthesis joined to it (a backslash join adds nothing).
fn end_line(line: PreparedLineView<'_>, source: &str) -> usize {
    line.source_line + line.source_lines.saturating_sub(1) + source.matches('\n').count()
}

// A line without expansion candidates can pass through verbatim. Every
// negative name lookup must still enter the read set, so later #defines
// invalidate it. Leave ambiguous lexical forms to the complete scanner.
fn verbatim_line(source: &str, macros: &dyn crate::MacroLookup) -> bool {
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = i;
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let name = &source[start..i];
                if matches!(name, "__FILE__" | "__LINE__" | "defined") || macros.contains_key(name) {
                    return false;
                }
            }
            b'0'..=b'9' => {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
                if i < bytes.len() && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
                    return false;
                }
            }
            b'/' if matches!(bytes.get(i+1), Some(b'/' | b'*')) => return false,
            quote @ (b'"' | 39) => {
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    match bytes[i] {
                        b'\\' | b'[' | b'\n' | b'\r' | 128..=255 => return false,
                        _ => i += 1,
                    }
                }
                if i == bytes.len() { return false; }
                i += 1;
            }
            b'#' | b'@' | 128..=255 => return false,
            _ => i += 1,
        }
    }
    true
}

pub(super) fn expand_region(
    plan: &DirectivePlan,
    index: usize,
    recorder: Option<&region_memo::Recorder>,
) -> RegionOutput {
    let region = &plan.regions[index];
    let file_name = plan.semantic_path(region.occurrence);
    let mut text_buffer = String::new();
    let mut diagnostics = Vec::new();
    let mut lines = output_lines::OutputLineBuilder::default();
    let mut input = 0;
    let mut trace_arena = super::trace_arena::TraceArena::default();
    for (segment_index, segment) in region.segments.iter().enumerate() {
        // A macro call whose arguments continue past a preprocessor directive
        // (`#ifdef` inside the argument list) reaches this segment as separate
        // logical lines: the plan already applied the directives, so the active
        // lines either side of them are adjacent here. Lines whose macro call is
        // still open are held and joined with the following active lines
        // (DreamMaker accepts this); a call never closed by the end of the segment
        // (or within MAX_OPEN_CALL_LINES) is expanded line by line, diagnostics
        // included, exactly as before.
        let mut held: Vec<PreparedLineView<'_>> = Vec::new();
        for line in segment.lines.iter() {
            let mut macro_expansions = Vec::new();
            let mut trace = |name: &str, invocation_span: Span, chain: &[&str]| {
                macro_expansions.push(MacroExpansion {
                    name: trace_arena.name(name),
                    invocation_span,
                    replacement_chain: trace_arena.chain(chain),
                    definition: segment.macros.definition_origin(name).cloned(),
                });
            };
            let recording = recorder.map(|recorder| region_memo::RecordingLookup {
                env: &segment.macros,
                recorder,
                segment: segment_index,
                input,
            });
            input += 1;
            let lookup: &dyn crate::MacroLookup = recording
                .as_ref()
                .map_or(&segment.macros as &dyn crate::MacroLookup, |lookup| lookup);
            let source = line.text.trim_end_matches(['\r', '\n']);
            let mut joined = false;
            let (text, meta): (Cow<str>, PreparedLineView<'_>) =
                if held.is_empty() && verbatim_line(source, lookup) {
                    (Cow::Borrowed(source), line)
                } else if !held.is_empty() {
                    let mut text = String::new();
                    for earlier in &held {
                        text.push_str(earlier.text.trim_end_matches(['\r', '\n']));
                        text.push('\n');
                    }
                    text.push_str(source);
                    match expand_traced(
                        &text,
                        lookup,
                        // A call that stayed open over several lines reads `__LINE__` as the line it ends on plus the lines it
                        // held back (measured against DreamMaker 516.1687: a call over n lines on 5..11 reads 17).
                        ExpandLocation {
                            file_name: &file_name,
                            line: end_line(line, source) + held.len(),
                        },
                        &mut trace,
                    ) {
                        Ok(text) => {
                            joined = true;
                            (Cow::Owned(text), held[0])
                        }
                        Err(message)
                            if message == crate::MISSING_CALL_CLOSE
                                && held.len() < crate::MAX_OPEN_CALL_LINES =>
                        {
                            held.push(line);
                            continue;
                        }
                        Err(_) => {
                            // Not a call later lines close: the held lines stand
                            // alone, and so does this one.
                            held.push(line);
                            flush_held(
                                &mut held,
                                &segment.macros,
                                &file_name,
                                plan,
                                region.occurrence,
                                &mut trace_arena,
                                &mut text_buffer,
                                &mut lines,
                                &mut diagnostics,
                            );
                            continue;
                        }
                    }
                } else {
                    match expand_traced(
                        source,
                        lookup,
                        ExpandLocation {
                            file_name: &file_name,
                            line: end_line(line, source),
                        },
                        &mut trace,
                    ) {
                        Ok(text) => (Cow::Owned(text), line),
                        Err(message) if message == crate::MISSING_CALL_CLOSE => {
                            held.push(line);
                            continue;
                        }
                        Err(message) => {
                            diagnostics.push(Diagnostic {
                                path: plan.occurrences[region.occurrence].path.as_ref().clone(),
                                line: line.source_line,
                                kind: DiagnosticKind::Macro,
                                message,
                            });
                            (Cow::Borrowed(source), line)
                        }
                    }
                };
            if joined {
                held.clear();
            }
            // Traces survive through analysis and lowering. Release growth
            // slack before publishing immutable backing shared by emitted lines.
            let macro_expansions = trace_arena.freeze_expansions(macro_expansions);
            // The terminal separator is not another emitted line. Interior
            // empty lines are source content, including inside block strings.
            for part in text.strip_suffix('\n').unwrap_or(&text).split('\n') {
                let start = text_buffer.len();
                text_buffer.push_str(part);
                text_buffer.push('\n');
                lines.push((
                    Span::new(start, text_buffer.len()),
                    meta.source_line,
                    meta.source_span,
                    macro_expansions.clone(),
                ));
            }
        }
        flush_held(
            &mut held,
            &segment.macros,
            &file_name,
            plan,
            region.occurrence,
            &mut trace_arena,
            &mut text_buffer,
            &mut lines,
            &mut diagnostics,
        );
    }
    // The text is retained in the record and the joined output: release the builder's growth slack.
    text_buffer.shrink_to_fit();
    RegionOutput {
        text: text_buffer.into(),
        receipt: None,
        lines: Arc::new(lines.finish()),
        diagnostics,
    }
}

/// Expands lines held for an open macro call that nothing closed, one line at a
/// time with its own diagnostic: the behaviour before calls could span directives.
#[allow(clippy::too_many_arguments)]
fn flush_held(
    held: &mut Vec<PreparedLineView<'_>>,
    macros: &MacroEnvironment,
    file_name: &str,
    plan: &DirectivePlan,
    occurrence: usize,
    trace_arena: &mut super::trace_arena::TraceArena,
    text_buffer: &mut String,
    lines: &mut output_lines::OutputLineBuilder,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for line in held.drain(..) {
        let source = line.text.trim_end_matches(['\r', '\n']);
        let mut macro_expansions = Vec::new();
        let mut trace = |name: &str, invocation_span: Span, chain: &[&str]| {
            macro_expansions.push(MacroExpansion {
                name: trace_arena.name(name),
                invocation_span,
                replacement_chain: trace_arena.chain(chain),
                definition: macros.definition_origin(name).cloned(),
            });
        };
        let text = match expand_traced(
            source,
            macros,
            ExpandLocation {
                file_name,
                line: end_line(line, source),
            },
            &mut trace,
        ) {
            Ok(text) => Cow::Owned(text),
            Err(message) => {
                diagnostics.push(Diagnostic {
                    path: plan.occurrences[occurrence].path.as_ref().clone(),
                    line: line.source_line,
                    kind: DiagnosticKind::Macro,
                    message,
                });
                Cow::Borrowed(source)
            }
        };
        let macro_expansions = trace_arena.freeze_expansions(macro_expansions);
        for part in text.strip_suffix('\n').unwrap_or(&text).split('\n') {
            let start = text_buffer.len();
            text_buffer.push_str(part);
            text_buffer.push('\n');
            lines.push((
                Span::new(start, text_buffer.len()),
                line.source_line,
                line.source_span,
                macro_expansions.clone(),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Memory(BTreeMap<PathBuf, String>);
    impl SourceProvider for Memory {
        fn read(&self, path: &Path) -> Result<String, String> {
            self.0.get(path).cloned().ok_or_else(|| "missing".into())
        }
    }
    #[test]
    fn indentation_only_lines_match_full_expansion_and_preserve_origins() {
        let provider = Memory(
            [(
                PathBuf::from("project.dme"),
                "#define VALUE 9\n\n \t\nvar/value = VALUE\n\t\n".into(),
            )]
            .into_iter()
            .collect(),
        );
        let plan = plan_regions(Path::new("project.dme"), &provider, &BTreeMap::new());
        let mut blank_count = 0;
        for (index, region) in plan.regions.iter().enumerate() {
            let output = expand_region(&plan, index, None);
            let mut expected = String::new();
            let mut origins = Vec::new();
            let mut traces = Vec::new();
            for segment in region.segments.iter() {
                for line in segment.lines.iter() {
                    let source = line.text.trim_end_matches(['\r', '\n']);
                    if source.bytes().all(|byte| matches!(byte, b' ' | b'\t')) {
                        blank_count += 1;
                    }
                    let mut trace = Vec::new();
                    let text = expand_traced(
                        source,
                        &segment.macros,
                        ExpandLocation {
                            file_name: &plan.semantic_path(region.occurrence),
                            line: end_line(line, source),
                        },
                        &mut |name, invocation_span, chain| {
                            trace.push(MacroExpansion {
                                name: Arc::from(name),
                                invocation_span,
                                replacement_chain: chain
                                    .iter()
                                    .map(|name| Arc::from(*name))
                                    .collect(),
                                definition: segment.macros.definition_origin(name).cloned(),
                            });
                        },
                    )
                    .unwrap();
                    for part in text.strip_suffix('\n').unwrap_or(&text).split('\n') {
                        let start = expected.len();
                        expected.push_str(part);
                        expected.push('\n');
                        origins.push((
                            Span::new(start, expected.len()),
                            line.source_line,
                            line.source_span,
                        ));
                        traces.push(format!("{trace:?}"));
                    }
                }
            }
            assert_eq!(output.text.as_str(), expected);
            assert!(output.diagnostics.is_empty());
            assert_eq!(
                output
                    .lines
                    .iter()
                    .map(|(_, _, _, trace)| format!("{trace:?}"))
                    .collect::<Vec<_>>(),
                traces,
            );
            assert_eq!(
                output
                    .lines
                    .iter()
                    .map(|(span, line, source, _)| (span, line, source))
                    .collect::<Vec<_>>(),
                origins
            );
        }
        assert!(blank_count > 0);
    }
    #[test]
    fn contiguous_regions_preserve_line_origins_and_macro_chains() {
        let provider = Memory(
            [
                (
                    PathBuf::from("project.dme"),
                    "#define VALUE 1\nvar/root = VALUE\n#include \"child.dm\"\nvar/tail = VALUE\n"
                        .into(),
                ),
                (
                    PathBuf::from("child.dm"),
                    "#define VALUE 7\nvar/text = {\"alpha\nomega\"}\nvar/child = VALUE\n".into(),
                ),
            ]
            .into_iter()
            .collect(),
        );
        let plan = plan_regions(Path::new("project.dme"), &provider, &BTreeMap::new());
        let serial = expand_regions_text(&plan, 1);
        assert!(serial.diagnostics.is_empty());
        assert_eq!(
            serial.text.as_ref(),
            "var/root = 1\nvar/text = {\"alpha\nomega\"}\nvar/child = 7\nvar/tail = 7\n"
        );
        assert_eq!(
            serial
                .origins
                .iter()
                .map(|origin| origin.origin.source_line)
                .collect::<Vec<_>>(),
            vec![2, 2, 2, 4, 4]
        );
        let mut offset = 0;
        for origin in &serial.origins {
            assert_eq!(origin.output_span.start, offset);
            let emitted = &serial.text[origin.output_span.range()];
            assert!(emitted.ends_with('\n'));
            assert_eq!(emitted.bytes().filter(|byte| *byte == b'\n').count(), 1);
            offset = origin.output_span.end;
        }
        assert_eq!(offset, serial.text.len());
        assert_eq!(
            serial.origins.get(0).unwrap().macro_expansions[0]
                .name
                .as_ref(),
            "VALUE"
        );
        assert!(Arc::ptr_eq(
            serial.origins.get(1).unwrap().macro_expansions,
            serial.origins.get(2).unwrap().macro_expansions,
        ));
        assert_eq!(
            serial.origins.get(4).unwrap().macro_expansions[0]
                .definition
                .as_ref()
                .unwrap()
                .path
                .as_path(),
            Path::new("child.dm")
        );
        let parallel = expand_regions_text(&plan, 4);
        assert_eq!(serial.text.as_ref(), parallel.text.as_ref());
        assert_eq!(
            serial
                .origins
                .iter()
                .map(|origin| (
                    origin.origin,
                    origin.output_span,
                    origin.source_span,
                    origin.region
                ))
                .collect::<Vec<_>>(),
            parallel
                .origins
                .iter()
                .map(|origin| (
                    origin.origin,
                    origin.output_span,
                    origin.source_span,
                    origin.region
                ))
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn internal_empty_block_string_line_keeps_following_source() {
        let provider = Memory(
            [(
                PathBuf::from("project.dme"),
                "var/text = {\"first\n\nlast\"}\nvar/after = 7\n/world/New()\n\t..()\n".into(),
            )]
            .into_iter()
            .collect(),
        );
        let plan = plan_regions(Path::new("project.dme"), &provider, &BTreeMap::new());
        for workers in [1, 4] {
            let expanded = expand_regions_text(&plan, workers);
            assert!(expanded.diagnostics.is_empty());
            assert_eq!(
                expanded.text.as_ref(),
                provider.0[Path::new("project.dme")].as_str()
            );
            assert_eq!(expanded.origins.len(), 6);
            assert_eq!(
                &expanded.text[expanded.origins.get(1).unwrap().output_span.range()],
                "\n"
            );
            assert_eq!(
                expanded.origins.get(0).unwrap().source_span,
                expanded.origins.get(2).unwrap().source_span
            );
            assert_eq!(expanded.origins.get(3).unwrap().origin.source_line, 4);
            assert_eq!(expanded.origins.get(5).unwrap().origin.source_line, 6);
        }
    }
}

#[path = "output_lines.rs"]
pub(super) mod output_lines;
