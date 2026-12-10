//! DreamMaker's `unused_var` warning over the current procedure bodies.
//!
//! DreamMaker warns when a procedure-local `var` is never read. A read is any
//! reference except a plain assignment target (`x = ...`) or an increment or
//! decrement (`x++`, `--x`); compound assignments, indexing, `for(x in ...)`
//! and text embedding (`"[x]"`) are reads. `static`, `global` and `const`
//! locals and `for(var/...)` headers never warn. Scope follows indentation:
//! a declaration is visible to the lines after it until the block ends.
//! This is a lexical pass over the macro-expanded body text; it never changes
//! lowering or output bytes.
use crate::initializer_diagnostics::InitializerLoweringError;
use crate::initializer_policy::warnings::{InitializerWarning, WarningLocation};
use dm_ir::WarningCode;
use dm_syntax::TokenKind;
use dm_tree::frontend::{BodyOccurrence, ColdFrontend};
use rayon::prelude::*;

/// One physical line of significant tokens: (kind, text, offset in body).
pub(crate) struct Line<'a> {
    pub indent: usize,
    /// The leading whitespace as authored (tabs and spaces).
    pub indent_text: &'a str,
    /// Starts inside an open bracket: a continuation of the previous line,
    /// whose indentation carries no block structure.
    pub continuation: bool,
    pub tokens: Vec<(TokenKind, &'a str, usize)>,
}

/// Lex a body into physical lines of significant tokens with their indentation.
pub(crate) fn significant_lines(source: &str) -> Vec<Line<'_>> {
    let lexed = dm_syntax::lex_spans(source);
    let mut lines = vec![Line {
        indent: 0,
        indent_text: "",
        continuation: false,
        tokens: Vec::new(),
    }];
    let mut at_line_start = true;
    let mut depth = 0usize;
    for token in &lexed.tokens {
        match token.kind {
            TokenKind::Newline => {
                lines.push(Line {
                    indent: 0,
                    indent_text: "",
                    continuation: depth > 0,
                    tokens: Vec::new(),
                });
                at_line_start = true;
            }
            TokenKind::Whitespace => {
                if at_line_start {
                    let line = lines.last_mut().expect("line");
                    line.indent = token.span.range().len();
                    line.indent_text = token.text(source);
                }
            }
            TokenKind::Comment => {}
            kind => {
                at_line_start = false;
                if kind == TokenKind::Punctuation {
                    match token.text(source) {
                        "(" | "[" | "{" => depth += 1,
                        ")" | "]" | "}" => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                }
                lines
                    .last_mut()
                    .expect("line")
                    .tokens
                    .push((kind, token.text(source), token.span.start));
            }
        }
    }
    lines
}

/// A procedure-local declaration at the start of a line.
struct Declaration<'a> {
    name: &'a str,
    offset: usize,
    /// Declared type path (`/datum/x` for `var/datum/x/name`), if any.
    declared_type: Option<String>,
}

/// `var/.../name` at the start of a line.
fn local_declaration<'a>(line: &Line<'a>) -> Option<Declaration<'a>> {
    let tokens = &line.tokens;
    if tokens.first()?.1 != "var" || tokens.get(1)?.1 != "/" {
        return None;
    }
    let mut index = 2;
    let mut parts = Vec::new();
    while let Some((TokenKind::Ident, text, offset)) = tokens.get(index) {
        if matches!(*text, "static" | "global" | "const") {
            return None;
        }
        parts.push((*text, *offset));
        if tokens.get(index + 1).is_some_and(|token| token.1 == "/") {
            index += 2;
        } else {
            break;
        }
    }
    let (name, offset) = parts.pop()?;
    let path: Vec<&str> = parts.iter().map(|part| part.0).filter(|part| *part != "tmp").collect();
    Some(Declaration {
        name,
        offset,
        declared_type: (!path.is_empty()).then(|| format!("/{}", path.join("/"))),
    })
}

/// Whether `owner` declares `field` as static, global or const: DreamMaker
/// reads such a field through a typed local without loading the local.
pub(crate) type SharedField<'f> = dyn Fn(&str, &str) -> bool + Sync + 'f;

fn is_read(
    tokens: &[(TokenKind, &str, usize)],
    index: usize,
    declared_type: Option<&str>,
    shared_field: &SharedField<'_>,
) -> bool {
    let text = |offset: isize| -> Option<&str> {
        usize::try_from(index as isize + offset)
            .ok()
            .and_then(|at| tokens.get(at))
            .map(|token| token.1)
    };
    if text(-1) == Some(".") {
        return false;
    }
    // `T:name` is a member; `cond ? a : name` (spaced) is a ternary operand.
    if text(-1) == Some(":") && tokens[index - 1].2 + 1 == tokens[index].2 {
        return false;
    }
    // A type path segment (`/obj/name`), unlike a division operand.
    if text(-1) == Some("/") {
        let before = usize::try_from(index as isize - 2).ok().and_then(|at| tokens.get(at));
        if !before.is_some_and(|token| {
            matches!(token.0, TokenKind::Ident | TokenKind::Number) || matches!(token.1, ")" | "]")
        }) {
            return false;
        }
    }
    // `typed.shared_field` never loads the local (`typed?.field` does: it
    // tests the local for null first).
    // A further member (`typed.shared.len`) is a read again.
    if let (Some(owner), Some("."), Some(field)) = (declared_type, text(1), text(2)) {
        if text(3) != Some(".") && shared_field(owner, field) {
            return false;
        }
    }
    let assignment = text(1) == Some("=") && text(2) != Some("=");
    // `x++` or `--x` alone is not a read; inside a larger expression it is.
    let statement_end = |at: isize| matches!(text(at), None | Some(";"));
    let postfix = matches!((text(1), text(2)), (Some("+"), Some("+")) | (Some("-"), Some("-")))
        && statement_end(-1)
        && statement_end(3);
    let prefix = matches!((text(-2), text(-1)), (Some("+"), Some("+")) | (Some("-"), Some("-")))
        && statement_end(-3)
        && statement_end(1);
    !(assignment || postfix || prefix)
}

fn embeds(text: &str, name: &str) -> bool {
    let Some(open) = text.find('[') else {
        return false;
    };
    let bytes = text.as_bytes();
    let ident = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    text[open..].match_indices(name).any(|(at, _)| {
        let start = open + at;
        let end = start + name.len();
        (start == 0 || !ident(bytes[start - 1])) && (end >= bytes.len() || !ident(bytes[end]))
    })
}

/// DreamMaker's `var_before_def` in a procedure body: a bare name used before the `var/` line that
/// declares it, in the block that line belongs to (or a block nested in it). DreamMaker scopes a local
/// over its whole enclosing block, so the earlier use names the local; it warns twice (the use, the
/// definition) and code generation then fails with a bare `invalid variable` that has no location.
/// A use that a declaration of the same name precedes (a `for(var/x ...)` header, an earlier `var/x`),
/// a member access (`src.x`), a call (`x()`), a path segment, a named argument or a parameter is not one.
/// Returns (name, use offset, definition offset), one per definition, in authored order.
pub(crate) fn uses_before_definition(lines: &[Line<'_>]) -> Vec<(String, usize, usize)> {
    let Some(header) = lines.first() else {
        return Vec::new();
    };
    let open = header.tokens.iter().position(|token| token.1 == "(");
    let parameters: Vec<&str> = header
        .tokens
        .iter()
        .skip(open.map_or(header.tokens.len(), |at| at + 1))
        .filter(|token| token.0 == TokenKind::Ident)
        .map(|token| token.1)
        .collect();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate().skip(1) {
        if line.continuation || line.tokens.is_empty() {
            continue;
        }
        let Some(declaration) = local_declaration(line) else {
            continue;
        };
        if parameters.contains(&declaration.name) {
            continue;
        }
        // The block the declaration belongs to starts after the nearest shallower statement line.
        let start = (1..at)
            .rev()
            .find(|&k| !lines[k].continuation && !lines[k].tokens.is_empty() && lines[k].indent < line.indent)
            .map_or(1, |k| k + 1);
        // An earlier declaration of the name: the uses below it are its own.
        let declared_before = lines[1..at].iter().position(|earlier| declares(earlier, declaration.name));
        let mut depth = 0usize;
        let mut first_use = None;
        for (index, earlier) in lines.iter().enumerate().take(at).skip(1) {
            if !earlier.continuation {
                depth = 0;
            }
            for (position, token) in earlier.tokens.iter().enumerate() {
                match token.1 {
                    "(" | "[" => depth += 1,
                    ")" | "]" => depth = depth.saturating_sub(1),
                    _ => {}
                }
                if index < start || token.0 != TokenKind::Ident || token.1 != declaration.name {
                    continue;
                }
                if declared_before.is_some_and(|k| k + 1 <= index) {
                    continue;
                }
                let previous = position.checked_sub(1).map(|k| earlier.tokens[k].1);
                let next = earlier.tokens.get(position + 1).map(|next| next.1);
                let after = earlier.tokens.get(position + 2).map(|next| next.1);
                if matches!(previous, Some("." | ":" | "/")) || next == Some("(") {
                    continue;
                }
                if depth > 0 && next == Some("=") && after != Some("=") {
                    continue; // a named argument
                }
                first_use = Some(token.2);
                break;
            }
            if first_use.is_some() {
                break;
            }
        }
        if let Some(use_offset) = first_use {
            found.push((declaration.name.to_string(), use_offset, declaration.offset));
        }
    }
    found
}

/// Whether `line` declares `name` anywhere (`var/.../name` at its start or in a `for(` header).
fn declares(line: &Line<'_>, name: &str) -> bool {
    let tokens = &line.tokens;
    tokens.iter().enumerate().any(|(index, token)| {
        token.1 == "var"
            && tokens.get(index + 1).is_some_and(|slash| slash.1 == "/")
            && {
                let mut at = index + 2;
                let mut last = None;
                while let Some((TokenKind::Ident, text, _)) = tokens.get(at) {
                    last = Some(*text);
                    if tokens.get(at + 1).is_some_and(|slash| slash.1 == "/") {
                        at += 2;
                    } else {
                        break;
                    }
                }
                last == Some(name)
            }
    })
}

/// Offsets (in body text) of locals declared but never read.
pub(crate) fn unused_locals(source: &str, shared_field: &SharedField<'_>) -> Vec<(String, usize)> {
    unused_locals_typed(source, shared_field, &|_| true)
}

/// As `unused_locals`; a local whose declared type does not exist is never
/// used (DreamMaker rejects each read of it).
pub(crate) fn unused_locals_typed(
    source: &str,
    shared_field: &SharedField<'_>,
    known_type: &(dyn Fn(&str) -> bool + Sync),
) -> Vec<(String, usize)> {
    let lines = significant_lines(source);
    let mut unused = Vec::new();
    // Line 0 is the procedure header; parameters are not locals.
    for (number, line) in lines.iter().enumerate().skip(1) {
        if line.continuation {
            continue;
        }
        let Some(Declaration {
            name,
            offset,
            declared_type,
        }) = local_declaration(line)
        else {
            continue;
        };
        let reads = |tokens: &[(TokenKind, &str, usize)], from: usize| {
            tokens.iter().enumerate().skip(from).any(|(index, (kind, text, _))| match kind {
                TokenKind::Ident => {
                    *text == name
                        && is_read(tokens, index, declared_type.as_deref(), shared_field)
                }
                TokenKind::String | TokenKind::Interpolation => embeds(text, name),
                _ => false,
            })
        };
        // Statements after `;` on the declaration line (macro expansions)
        // share its scope.
        let same_line = line
            .tokens
            .iter()
            .position(|token| token.1 == ";")
            .is_some_and(|end| reads(&line.tokens, end + 1));
        let undefined = declared_type
            .as_deref()
            .is_some_and(|path| !path.starts_with("/list") && !known_type(path));
        let used = !undefined
            && (same_line
                || lines[number + 1..]
                .iter()
                .take_while(|later| {
                    later.tokens.is_empty() || later.continuation || later.indent >= line.indent
                })
                .any(|later| reads(&later.tokens, 0)));
        if !used {
            unused.push((name.to_owned(), offset));
        }
    }
    unused
}

/// `if(x = 1)` / `while(x = 1)`: a plain assignment as the whole condition.
pub(crate) fn accidental_assignments(source: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for line in significant_lines(source).iter().skip(1) {
        if line.continuation {
            continue;
        }
        let tokens = &line.tokens;
        let start = match tokens.iter().map(|token| token.1).collect::<Vec<_>>().as_slice() {
            ["if" | "while", "(", ..] => 1,
            ["else", "if", "(", ..] => 2,
            _ => continue,
        };
        let mut depth = 0usize;
        for index in start..tokens.len() {
            match tokens[index].1 {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                "=" if depth == 1 => {
                    let previous = tokens[index - 1];
                    let operator_before = previous.0 == TokenKind::Operator
                        && previous.2 + previous.1.len() == tokens[index].2;
                    let equals_after = tokens.get(index + 1).is_some_and(|next| next.1 == "=");
                    if !operator_before && !equals_after {
                        found.push(line.tokens[0].2);
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    found
}

/// One body's findings: (code, name, offset in the body's text).
/// None for a body with no findings (most bodies): the memo then holds 24 bytes for it, about 3 MB for FluffStation.
type BodyFindings = Option<std::sync::Arc<Vec<(WarningCode, Option<String>, usize)>>>;
/// A question a body's findings asked the declarations (`shared_field`, `known_type`).
#[derive(Clone, PartialEq, Eq, Hash)]
enum DeclarationRead {
    SharedField(Box<str>, Box<str>),
    KnownType(Box<str>),
}
/// A body's findings with the declaration reads they were found from.
#[derive(Clone)]
struct BodyCapture {
    findings: BodyFindings,
    reads: std::sync::Arc<[DeclarationRead]>,
}
/// The last capture (one process-wide set: the latest capture replaces it, so it holds at most one program's bodies): its
/// declaration identity, each body's findings by body text hash, and the answer every read gave under that identity.
/// With them, what the next capture reuses without visiting a body (`by_delta`): the front end revision it was taken at,
/// the body roster's length, each file's bodies (by semantic path, indexes into the roster), each body's rank in warning
/// order, and the positioned warnings of the bodies that have findings.
struct LastCapture {
    declarations: u128,
    bodies: std::collections::HashMap<u128, BodyCapture>,
    answers: std::collections::HashMap<DeclarationRead, bool>,
    revision: u64,
    roster: usize,
    by_file: std::sync::Arc<std::collections::HashMap<std::sync::Arc<str>, Vec<u32>>>,
    rank: std::sync::Arc<[u32]>,
    found: std::collections::HashMap<u32, Vec<InitializerWarning>>,
}
static LAST_CAPTURE: std::sync::Mutex<Option<LastCapture>> = std::sync::Mutex::new(None);
/// A read's sort key (reads are kept sorted and unique per body).
fn format_read(read: &DeclarationRead) -> (u8, &str, &str) {
    match read {
        DeclarationRead::SharedField(owner, field) => (0, owner, field),
        DeclarationRead::KnownType(path) => (1, path, ""),
    }
}
/// One body's findings and the declaration reads they were found from.
fn scan(source: &str, tree: &dm_tree::SemanticTree, shared_field: &SharedField<'_>) -> BodyCapture {
    let reads = std::sync::Mutex::new(Vec::new());
    let asked_shared = |owner: &str, field: &str| {
        let shared = shared_field(owner, field);
        reads
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(DeclarationRead::SharedField(owner.into(), field.into()));
        shared
    };
    let asked_type = |path: &str| {
        let known = crate::source_checks::known_type(tree, path);
        reads.lock().unwrap_or_else(|error| error.into_inner()).push(DeclarationRead::KnownType(path.into()));
        known
    };
    let mut found: Vec<_> =
        accidental_assignments(source).into_iter().map(|offset| (WarningCode::AccidentalAssign, None, offset)).collect();
    for (name, use_offset, definition_offset) in uses_before_definition(&significant_lines(source)) {
        found.push((WarningCode::VarBeforeDef, Some(name.clone()), use_offset));
        found.push((WarningCode::VarBeforeDefDefinition, Some(name), definition_offset));
    }
    found.extend(
        unused_locals_typed(source, &asked_shared, &asked_type)
            .into_iter()
            .map(|(name, offset)| (WarningCode::UnusedVar, Some(name), offset)),
    );
    let mut reads = reads.into_inner().unwrap_or_else(|error| error.into_inner());
    reads.sort_unstable_by(|a, b| format_read(a).cmp(&format_read(b)));
    reads.dedup();
    BodyCapture { findings: Some(std::sync::Arc::new(found)).filter(|found| !found.is_empty()), reads: reads.into() }
}
/// Current `unused_var` warnings in authored body order.
pub(crate) fn capture(
    frontend: &ColdFrontend,
) -> Result<Vec<InitializerWarning>, InitializerLoweringError> {
    let tree = &frontend.snapshot.tree;
    let shared_field = |owner: &str, field: &str| {
        tree.lookup_type(dm_ir::SymbolId::of(owner))
            .and_then(|owner| tree.resolve(owner, dm_ir::SymbolId::of(field), dm_tree::MemberKind::Var))
            .and_then(|member| tree.member(member))
            // static (1), const (2) and global (8) declaration flags.
            .is_some_and(|member| member.metadata.flags & (1 | 2 | 8) != 0)
    };
    let declarations = tree.declaration_identity();
    // A front end delta from the last capture's revision under the same declarations and body roster: only the bodies of
    // the files it names are visited (`by_delta`); `DMB_SOURCE_CHECKS_VERIFY=1` captures in full as well and compares.
    let by_delta = {
        let mut held = LAST_CAPTURE.lock().unwrap_or_else(|error| error.into_inner());
        match held.as_mut() {
            Some(last) => by_delta(last, frontend, declarations, &shared_field)?,
            None => None,
        }
    };
    let by_delta = match by_delta {
        Some(warnings) if !crate::source_checks::source_checks_verify() => return Ok(warnings),
        other => other,
    };
    let full = capture_full(frontend, declarations, &shared_field)?;
    if let Some(delta) = by_delta {
        let equal = delta.len() == full.len()
            && delta.iter().zip(&full).all(|(a, b)| {
                a.source_ordinal == b.source_ordinal
                    && a.code == b.code
                    && a.name == b.name
                    && a.location.semantic_path == b.location.semantic_path
                    && a.location.line == b.location.line
            });
        crate::daemon_eprintln!(
            "native local warnings verify: by delta {} warnings, in full {}{}",
            delta.len(),
            full.len(),
            if equal { ", equal" } else { ", MISMATCH" }
        );
    }
    Ok(full)
}

/// The capture by the front end's delta (None when it cannot be taken: no delta from the last capture's revision, other
/// declarations, a body added or removed, another roster). Bodies of the files the delta names are found by digest or
/// scanned and their warnings placed again; every other body's warnings are the last capture's (its file is a verbatim
/// copy, so its text and lines are the same).
fn by_delta(
    last: &mut LastCapture,
    frontend: &ColdFrontend,
    declarations: u128,
    shared_field: &SharedField<'_>,
) -> Result<Option<Vec<InitializerWarning>>, InitializerLoweringError> {
    let _timer = dm_profile::detail_timer("init.local_warnings.delta");
    let Some(delta) = frontend.delta.as_ref() else {
        return Ok(None);
    };
    if delta.base != last.revision
        || last.declarations != declarations
        || last.roster != frontend.bodies.len()
        || delta.bodies.iter().any(|(_, change)| matches!(change, dm_tree::frontend::Change::Added | dm_tree::frontend::Change::Removed))
    {
        return Ok(None);
    }
    let tree = &frontend.snapshot.tree;
    let mut visited = Vec::new();
    for path in &delta.files {
        for &index in last.by_file.get(path).map_or(&[][..], Vec::as_slice) {
            let Some(body) = frontend.bodies.get(index as usize) else {
                return Ok(None);
            };
            if *body.source.semantic_path != **path {
                return Ok(None);
            }
            visited.push((index, body));
        }
    }
    let (mut reused, mut scanned) = (0usize, 0usize);
    let mut placed = Vec::with_capacity(visited.len());
    for (index, body) in visited {
        let Some(text) = crate::body_digest::of_body(frontend, body) else {
            return Ok(None);
        };
        // Under the same declarations a held body's reads answer as they did.
        let capture = match last.bodies.get(&text) {
            Some(held) => {
                reused += 1;
                held.clone()
            }
            None => {
                let Ok(input) = frontend.body_input(body) else {
                    return Ok(None);
                };
                scanned += 1;
                let capture = scan(input.source(), tree, shared_field);
                for read in capture.reads.iter() {
                    if !last.answers.contains_key(read) {
                        let answer = match read {
                            DeclarationRead::SharedField(owner, field) => shared_field(owner, field),
                            DeclarationRead::KnownType(path) => crate::source_checks::known_type(tree, path),
                        };
                        last.answers.insert(read.clone(), answer);
                    }
                }
                last.bodies.insert(text, capture.clone());
                capture
            }
        };
        placed.push((index, locate(frontend, body, capture.findings.as_deref())?));
    }
    for (index, warnings) in placed {
        if warnings.is_empty() {
            last.found.remove(&index);
        } else {
            last.found.insert(index, warnings);
        }
    }
    last.revision = frontend.revision;
    let mut ranked: Vec<(u32, &Vec<InitializerWarning>)> =
        last.found.iter().map(|(&index, warnings)| (last.rank[index as usize], warnings)).collect();
    ranked.sort_unstable_by_key(|(rank, _)| *rank);
    let mut warnings = directives(frontend);
    warnings.extend(ranked.into_iter().flat_map(|(_, warnings)| warnings.iter().cloned()));
    crate::daemon_eprintln!(
        "native local warnings: delta {} -> {} names {} files; {} bodies found by digest, {} scanned; {} bodies with findings",
        delta.base,
        delta.revision,
        delta.files.len(),
        reused,
        scanned,
        last.found.len()
    );
    Ok(Some(warnings))
}

/// `#warn` directives in active code: they come first, as DreamMaker reports them while preprocessing.
fn directives(frontend: &ColdFrontend) -> Vec<InitializerWarning> {
    frontend
        .plan
        .warnings
        .iter()
        .map(|warning| {
            let semantic_path = frontend
                .plan
                .occurrences
                .iter()
                .find(|occurrence| *occurrence.path == warning.path)
                .map_or_else(
                    || std::sync::Arc::from(warning.path.to_string_lossy().as_ref()),
                    |occurrence| occurrence.semantic_path.clone(),
                );
            InitializerWarning {
                source_ordinal: 0,
                code: WarningCode::WarnDirective,
                name: Some(warning.message.clone()),
                location: WarningLocation {
                    semantic_path,
                    line: Some(warning.line),
                },
            }
        })
        .collect()
}

/// One body's findings as warnings at their current source locations.
fn locate(
    frontend: &ColdFrontend,
    body: &BodyOccurrence,
    findings: Option<&Vec<(WarningCode, Option<String>, usize)>>,
) -> Result<Vec<InitializerWarning>, InitializerLoweringError> {
    let mut warnings = Vec::new();
    for (code, name, offset) in findings.iter().flat_map(|found| found.iter()).cloned() {
        let location = frontend
            .location(body.expanded_span.start + offset)
            .ok_or_else(|| InitializerLoweringError::Invariant("local warning has no source origin".into()))?;
        warnings.push(InitializerWarning {
            source_ordinal: location.encounter_ordinal,
            code,
            name,
            location: WarningLocation::from(location),
        });
    }
    Ok(warnings)
}

/// The capture over every body (the last capture's findings reused by body text where its reads still answer the same).
fn capture_full(
    frontend: &ColdFrontend,
    declarations: u128,
    shared_field: &SharedField<'_>,
) -> Result<Vec<InitializerWarning>, InitializerLoweringError> {
    let tree = &frontend.snapshot.tree;
    let mut order: Vec<u32> = (0..frontend.bodies.len() as u32).collect();
    order.sort_by_key(|&index| {
        let body = &frontend.bodies[index as usize];
        (body.source.encounter_ordinal, body.expanded_span.start)
    });
    let bodies: Vec<&BodyOccurrence> = order.iter().map(|&index| &frontend.bodies[index as usize]).collect();
    // A body's findings are a function of its text and the declarations it asks (`shared_field`, `known_type`), offsets
    // relative to the body. The last capture's findings are reused for every body whose text is unchanged and whose reads
    // answer as they did: under another declaration identity (a structural edit) each distinct read of the last capture is
    // asked once, and only the bodies that asked a read now answered otherwise are scanned again.
    let answer = |read: &DeclarationRead| match read {
        DeclarationRead::SharedField(owner, field) => shared_field(owner, field),
        DeclarationRead::KnownType(path) => crate::source_checks::known_type(tree, path),
    };
    // `carried`: the last capture's answers when the declarations are the same (they still hold; the reads of bodies
    // scanned now are added), else None (the map is built again from this capture's bodies).
    let (previous, changed, carried) = {
        let mut held = LAST_CAPTURE.lock().unwrap_or_else(|error| error.into_inner());
        match held.take() {
            Some(last) if last.declarations == declarations => (last.bodies, Default::default(), Some(last.answers)),
            Some(last) => {
                let _timer = dm_profile::detail_timer("init.local_warnings.reads");
                let reads: Vec<(&DeclarationRead, &bool)> = last.answers.iter().collect();
                let changed: std::collections::HashSet<DeclarationRead> = reads
                    .par_iter()
                    .filter(|(read, before)| answer(read) != **before)
                    .map(|(read, _)| (*read).clone())
                    .collect();
                if dm_profile::detail_enabled() {
                    dm_profile::detail_note(format_args!(
                        "detail local warnings: {} declaration reads asked again, {} answer otherwise",
                        reads.len(),
                        changed.len()
                    ));
                }
                (last.bodies, changed, None)
            }
            None => Default::default(),
        }
    };
    let found: Vec<(u128, Option<BodyCapture>)> = bodies
        .par_iter()
        .map(|body| {
            // The body's digest is held on its code identity (`body_digest`): a carried body is not hashed again.
            let Some(text) = crate::body_digest::of_body(frontend, body) else {
                return (0, None);
            };
            if let Some(held) = previous.get(&text) {
                if !held.reads.iter().any(|read| changed.contains(read)) {
                    return (text, Some(held.clone()));
                }
            }
            let Ok(input) = frontend.body_input(body) else {
                return (0, None);
            };
            (text, Some(scan(input.source(), tree, shared_field)))
        })
        .collect();
    if crate::source_checks::source_checks_verify() {
        // Every reused body scanned again: its held findings must be what a scan finds now.
        let reused = std::sync::atomic::AtomicUsize::new(0);
        let differed = std::sync::atomic::AtomicUsize::new(0);
        bodies.par_iter().zip(found.par_iter()).for_each(|(body, (text, capture))| {
            let (Some(capture), Some(held)) = (capture, previous.get(text)) else { return };
            if !std::sync::Arc::ptr_eq(&capture.reads, &held.reads) {
                return;
            }
            reused.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Ok(input) = frontend.body_input(body) else { return };
            let fresh = scan(input.source(), tree, shared_field);
            if fresh.findings.as_deref() != capture.findings.as_deref() {
                differed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        });
        crate::daemon_eprintln!(
            "native local warnings verify: {} bodies reused, {} differ from a scan",
            reused.into_inner(),
            differed.into_inner()
        );
    }
    let rebuild = carried.is_none();
    let mut answers = carried.unwrap_or_default();
    let mut held = std::collections::HashMap::with_capacity(found.len());
    for (text, capture) in &found {
        if let (true, Some(capture)) = (*text != 0, capture) {
            // A carried body's reads are in the carried map already.
            let carried_body = !rebuild && previous.get(text).is_some_and(|last| std::sync::Arc::ptr_eq(&last.reads, &capture.reads));
            if !carried_body {
                for read in capture.reads.iter() {
                    if !answers.contains_key(read) {
                        answers.insert(read.clone(), answer(read));
                    }
                }
            }
            held.insert(*text, capture.clone());
        }
    }
    let mut warnings = directives(frontend);
    let mut found_by_body = std::collections::HashMap::new();
    for ((body, (_, capture)), &index) in bodies.iter().zip(found).zip(&order) {
        let placed = locate(frontend, body, capture.and_then(|capture| capture.findings).as_deref())?;
        if !placed.is_empty() {
            warnings.extend(placed.iter().cloned());
            found_by_body.insert(index, placed);
        }
    }
    let mut rank = vec![0u32; order.len()];
    for (at, &index) in order.iter().enumerate() {
        rank[index as usize] = at as u32;
    }
    let mut by_file: std::collections::HashMap<std::sync::Arc<str>, Vec<u32>> = Default::default();
    for (index, body) in frontend.bodies.iter().enumerate() {
        by_file.entry(std::sync::Arc::clone(&body.source.semantic_path)).or_default().push(index as u32);
    }
    *LAST_CAPTURE.lock().unwrap_or_else(|error| error.into_inner()) = Some(LastCapture {
        declarations,
        bodies: held,
        answers,
        revision: frontend.revision,
        roster: frontend.bodies.len(),
        by_file: std::sync::Arc::new(by_file),
        rank: rank.into(),
        found: found_by_body,
    });
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::unused_locals;
    fn names(source: &str) -> Vec<String> {
        let shared = |owner: &str, field: &str| owner == "/datum/svc" && field == "table";
        unused_locals(source, &shared).into_iter().map(|(name, _)| name).collect()
    }
    #[test]
    fn accidental_assignment_is_top_level_only() {
        let source = "/proc/a(x)
	while(x = 1)
		return
	if((x = 2))
		return
	if(x <= 7 || x != 7)
		return
	else if(x = 5)
		return
";
        assert_eq!(super::accidental_assignments(source).len(), 2);
    }
    #[test]
    fn shared_field_reads_and_ternaries_follow_dreammaker() {
        let source = "/proc/s()
	var/datum/svc/a = new
	world.log << a.table
	var/datum/svc/b = new
	world.log << b.other
	var/c = 1
	return 1 ? 2 : c
";
        assert_eq!(names(source), ["a"]);
    }
    #[test]
    fn reads_and_writes_follow_dreammaker() {
        // Pinned against DreamMaker 516.1687 (fixtures/diagnostics/cases).
        let source = "/proc/a()\n\tvar/x1 = 0\n\tx1 += 3\n\tvar/x2 = 0\n\tfor(x2 in list(1))\n\t\tworld.log << 1\n\tvar/x3 = \"a\"\n\tworld.log << \"v [x3]\"\n\tvar/list/x4 = list()\n\tx4[1] = 2\n\tvar/x5\n\tx5 = x5\n\tvar/x7\n\t--x7\n\tvar/x9 = 1\n\tvar/x10 = 2\n\tx10 = x9\n\tvar/x13\n\tfor(var/i in 1 to 3)\n\t\tx13 = i\n\tvar/w = 1\n\tw++\n\tvar/static/s\n\tvar/const/k = 3\n\tvar/list/m[5]\n\treturn\n";
        assert_eq!(names(source), ["x7", "x10", "x13", "w", "m"]);
        let source = "/proc/b()
	var/i = 3
	if(i-- > 0)
		return
	var/j = 1; world.log << j
	var/k = list(1
, 2)
	return k
";
        assert!(names(source).is_empty());
    }
    fn before_definition(source: &str) -> Vec<(String, usize, usize)> {
        super::uses_before_definition(&super::significant_lines(source))
    }
    #[test]
    fn use_before_definition_follows_dreammaker() {
        // Pinned against DreamMaker 516.1687 (fixtures/diagnostics/cases/var_before_def_*).
        let source = "/datum/e/proc/r(x)\n\tif(x)\n\t\tanswered = 1\n\t\treturn null\n\tvar/datum/answered = new\n\treturn answered\n";
        let found = before_definition(source);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "answered");
        assert_eq!(&source[found[0].1..found[0].1 + 8], "answered");
        assert!(source[..found[0].2].ends_with("var/datum/"));
        assert_eq!(before_definition("/proc/r()\n\tcount = 1\n\tvar/count = 2\n\treturn count\n").len(), 1);
        for clean in [
            "/datum/e/proc/inner(x)\n\tanswered = 1\n\tif(x)\n\t\tvar/answered = 2\n\t\treturn answered\n",
            "/datum/e/proc/dotted()\n\tsrc.answered = 1\n\tvar/answered = 2\n\treturn answered\n",
            "/datum/e/proc/looped(list/x)\n\tanswered = 1\n\tfor(var/answered in x)\n\t\treturn answered\n",
            "/datum/e/proc/called()\n\tfoo()\n\tvar/foo = 2\n\treturn foo\n",
            "/datum/e/proc/after_loop(list/x)\n\tfor(var/item in x)\n\t\treturn item\n\tvar/item = 1\n\treturn item\n",
            "/proc/named()\n\tworld.log << list(count = 1)\n\tvar/count = 2\n\treturn count\n",
            "/proc/param(count)\n\tcount = 1\n\tvar/count = 2\n\treturn count\n",
        ] {
            assert!(before_definition(clean).is_empty(), "{clean}");
        }
    }
    #[test]
    fn nested_scope_ends_at_dedent() {
        let source = "/proc/c()\n\tif(1)\n\t\tvar/inner = 1\n\tvar/outer = 2\n\treturn inner + outer\n";
        assert_eq!(names(source), ["inner"]);
    }
}
