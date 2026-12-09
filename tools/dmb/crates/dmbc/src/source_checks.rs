//! DreamMaker compile errors the native pipeline would otherwise accept.
//!
//! A lexical pass over the current macro-expanded source, run after the
//! frontend and before lowering. It reports only constructs DreamMaker 516
//! rejects (pinned in `fixtures/diagnostics`), never changes lowering or
//! output bytes, and a clean FluffStation tree must produce nothing here.
use crate::local_warnings::{significant_lines, Line};
use dm_ir::SymbolId;
use dm_syntax::TokenKind;
use dm_tree::frontend::{
    BodyOccurrence, ColdFrontend, Diagnostic, DiagnosticKind, DiagnosticStage, SourceLocation,
};
use dm_tree::MemberKind;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};

/// All source errors, in authored order.
pub fn check(frontend: &ColdFrontend) -> Vec<Diagnostic> {
    check_with_store(frontend, None)
}
/// What one body's checks read of the tree: member names asked through an owner's ancestry (`constant_member`) or by name
/// alone (`var_names`), the owners those were asked through, type paths looked up, and types whose own members were listed
/// (`typesof(/T/verb)`). A declaration change that names none of them leaves the body's result as it was.
#[derive(Default)]
struct BodyReads {
    names: HashSet<SymbolId>,
    owners: HashSet<SymbolId>,
    paths: HashSet<SymbolId>,
    members_of: HashSet<SymbolId>,
}
impl BodyReads {
    fn owner(&mut self, tree: &dm_tree::SemanticTree, owner: dm_ir::TypeId) {
        if let Some(node) = tree.type_node(owner) {
            self.owners.insert(node.path);
        }
    }
}
/// The bodies found clean, keyed by (owner path, body digest), each entered under what its checks read (`BodyReads`), so a
/// classified declaration change reaches exactly the bodies that read something it changed and every other one stays clean
/// unvisited (incremental_core.md section 23). Bodies seeded from a stored record carry no reads (`unread`): any change drops
/// them.
#[derive(Default)]
struct CleanBodies {
    identity: u128,
    slots: std::collections::HashMap<(SymbolId, u128), u32>,
    keys: Vec<Option<(SymbolId, u128)>>,
    by_name: std::collections::HashMap<SymbolId, Vec<u32>>,
    by_owner: std::collections::HashMap<SymbolId, Vec<u32>>,
    by_path: std::collections::HashMap<SymbolId, Vec<u32>>,
    by_members: std::collections::HashMap<SymbolId, Vec<u32>>,
    unread: Vec<u32>,
}
impl CleanBodies {
    fn new(identity: u128) -> Self {
        Self { identity, ..Self::default() }
    }
    fn len(&self) -> usize {
        self.slots.len()
    }
    fn contains(&self, key: &(SymbolId, u128)) -> bool {
        self.slots.contains_key(key)
    }
    fn keys(&self) -> impl Iterator<Item = (SymbolId, u128)> + '_ {
        self.slots.keys().copied()
    }
    fn insert(&mut self, key: (SymbolId, u128), reads: Option<BodyReads>) {
        if self.slots.contains_key(&key) {
            return;
        }
        let slot = self.keys.len() as u32;
        self.keys.push(Some(key));
        self.slots.insert(key, slot);
        let Some(reads) = reads else {
            self.unread.push(slot);
            return;
        };
        for name in reads.names {
            self.by_name.entry(name).or_default().push(slot);
        }
        for owner in reads.owners {
            self.by_owner.entry(owner).or_default().push(slot);
        }
        for path in reads.paths {
            self.by_path.entry(path).or_default().push(slot);
        }
        for owner in reads.members_of {
            self.by_members.entry(owner).or_default().push(slot);
        }
    }
    /// Move the memo to `tree`: through `change` (the classified change from the held tree) only the bodies that read
    /// something it changed are dropped; without one, all of them.
    fn carry(&mut self, tree: &dm_tree::SemanticTree, change: Option<&dm_tree::change_set::ChangeSince>) {
        let identity = tree.declaration_identity();
        if self.identity == identity {
            return;
        }
        let held = self.len();
        let Some(change) = change.filter(|change| change.from_identity == self.identity && change.set.unclassified.is_none())
        else {
            crate::daemon_eprintln!(
                "native source checks: no classified change from the checked declarations, {held} clean bodies checked again"
            );
            *self = Self::new(identity);
            return;
        };
        let mut reached: Vec<u32> = std::mem::take(&mut self.unread);
        let unread = reached.len();
        for name in &change.set.names {
            reached.extend(self.by_name.get(name).into_iter().flatten());
        }
        for path in &change.set.hierarchy {
            reached.extend(self.by_path.get(path).into_iter().flatten());
        }
        for owner in change.set.member_owners.iter().chain(&change.set.hierarchy) {
            reached.extend(self.by_members.get(owner).into_iter().flatten());
        }
        let mut owners = 0usize;
        if !change.set.hierarchy.is_empty() {
            for (owner, slots) in &self.by_owner {
                owners += 1;
                if change.owner_dirty(tree, *owner) {
                    reached.extend(slots);
                }
            }
        }
        let mut dropped = 0usize;
        for slot in reached {
            if let Some(key) = self.keys[slot as usize].take() {
                self.slots.remove(&key);
                dropped += 1;
            }
        }
        self.identity = identity;
        crate::daemon_eprintln!(
            "native source checks: {dropped} of {held} clean bodies reached by the declaration change ({} names, {} types, {unread} unread, {owners} owners asked); the rest stay clean unvisited",
            change.set.names.len(),
            change.set.hierarchy.len()
        );
        if self.keys.len() > 2 * self.slots.len() + 1024 {
            self.compact();
        }
    }
    /// Drop the dead slots from every index.
    fn compact(&mut self) {
        let mut renumber = vec![u32::MAX; self.keys.len()];
        let mut keys = Vec::with_capacity(self.slots.len());
        for (old, key) in self.keys.iter().enumerate() {
            if let Some(key) = key {
                renumber[old] = keys.len() as u32;
                keys.push(Some(*key));
            }
        }
        let remap = |index: &mut std::collections::HashMap<SymbolId, Vec<u32>>| {
            index.retain(|_, slots| {
                slots.retain_mut(|slot| {
                    *slot = renumber[*slot as usize];
                    *slot != u32::MAX
                });
                !slots.is_empty()
            });
        };
        remap(&mut self.by_name);
        remap(&mut self.by_owner);
        remap(&mut self.by_path);
        remap(&mut self.by_members);
        self.unread.retain_mut(|slot| {
            *slot = renumber[*slot as usize];
            *slot != u32::MAX
        });
        for slot in self.slots.values_mut() {
            *slot = renumber[*slot as usize];
        }
        self.keys = keys;
    }
}
fn clean_bodies() -> &'static std::sync::Mutex<Option<CleanBodies>> {
    static CLEAN: std::sync::Mutex<Option<CleanBodies>> = std::sync::Mutex::new(None);
    &CLEAN
}
/// As `check`; a process that holds no memo for this tree (a one-shot compile) first seeds every memo from the record an
/// earlier build of the same tree stored (`stored`), and stores them again if this request added to them.
pub fn check_with_store(frontend: &ColdFrontend, store: Option<&crate::stored_records::StoredRecords>) -> Vec<Diagnostic> {
    let tree = &frontend.snapshot.tree;
    let identity = tree.declaration_identity();
    let fresh = clean_bodies()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .as_ref()
        .is_none_or(|held| held.identity != identity);
    let seeded = match store.filter(|_| fresh) {
        Some(store) => {
            let _timer = dm_profile::detail_timer("source_checks.stored_load");
            store.get(stored::key(identity), |bytes| stored::decode(bytes).ok()).map(|memo| stored::seed(identity, memo))
        }
        None => None,
    };
    let before = stored::sizes();
    let errors = check_all(frontend);
    if let Some(store) = store.filter(|_| fresh) {
        if seeded.is_none() || stored::sizes() != before {
            let _timer = dm_profile::detail_timer("source_checks.stored_save");
            if let Some(bytes) = stored::encode(identity) {
                store.put(stored::key(identity), bytes);
            }
        }
    }
    errors
}
fn check_all(frontend: &ColdFrontend) -> Vec<Diagnostic> {
    let tree = &frontend.snapshot.tree;
    // Every var name of the tree, gathered only when a body is checked.
    let var_names: std::sync::OnceLock<HashSet<SymbolId>> = std::sync::OnceLock::new();
    let var_names = || {
        var_names.get_or_init(|| {
            tree.members_in_order().map(|(_, member)| member).filter(|member| member.kind == MemberKind::Var).map(|member| member.name).collect()
        })
    };
    let mut bodies: Vec<&BodyOccurrence> = frontend.bodies.iter().collect();
    bodies.sort_by_key(|body| (body.source.encounter_ordinal, body.expanded_span.start));
    // A body's checks read only the body's own text and what `BodyReads` records of the tree, so a body found clean is clean
    // again with the same text and owner until a declaration change reaches one of its reads (`CleanBodies::carry`): a body
    // edit re-checks the bodies it changed, a declaration change also the bodies that read what it changed, not all of them.
    // Only clean results are remembered; a body with errors is checked (and reported) every time.
    let identity = tree.declaration_identity();
    let clean = {
        let mut held = clean_bodies().lock().unwrap_or_else(|error| error.into_inner());
        let mut clean = held.take().unwrap_or_else(|| CleanBodies::new(identity));
        clean.carry(tree, tree.change_since().map(|change| &**change));
        clean
    };
    let verify = source_checks_verify();
    let kept_with_errors = std::sync::atomic::AtomicUsize::new(0);
    type Checked = (Vec<(usize, String, Option<SourceLocation>)>, Option<((SymbolId, u128), Option<BodyReads>)>);
    let checked: Vec<Checked> = bodies
        .par_iter()
        .map(|body| {
            // The body's digest is held on its code identity (`body_digest`): a carried body is not hashed again.
            let Some(digest) = crate::body_digest::of_body(frontend, body) else {
                return (Vec::new(), None);
            };
            let owner = tree
                .member(body.member)
                .and_then(|member| tree.type_node(member.owner))
                .map(|owner| owner.path);
            let key = owner.map(|owner| (owner, digest));
            if key.is_some_and(|key| clean.contains(&key)) {
                // `DMB_SOURCE_CHECKS_VERIFY=1`: a body kept clean is checked anyway and must still be clean.
                if verify {
                    if let Ok(input) = frontend.body_input(body) {
                        let mut reads = BodyReads::default();
                        if !body_errors(frontend, body, input.source(), &var_names, &mut reads).is_empty() {
                            kept_with_errors.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }
                return (Vec::new(), None);
            }
            let Ok(input) = frontend.body_input(body) else {
                return (Vec::new(), None);
            };
            let mut reads = BodyReads::default();
            let errors = body_errors(frontend, body, input.source(), &var_names, &mut reads);
            let key = if errors.is_empty() { key.map(|key| (key, Some(reads))) } else { None };
            (errors, key)
        })
        .collect();
    let mut clean = clean;
    let mut found = Vec::with_capacity(checked.len());
    let mut entered = 0usize;
    for (errors, key) in checked {
        if let Some((key, reads)) = key {
            clean.insert(key, reads);
            entered += 1;
        }
        found.push(errors);
    }
    crate::daemon_eprintln!("native source checks: {entered} bodies checked and found clean, {} clean held", clean.len());
    if verify {
        let wrong = kept_with_errors.load(std::sync::atomic::Ordering::Relaxed);
        crate::daemon_eprintln!(
            "native source checks verify: {wrong} bodies kept clean have errors{}",
            if wrong > 0 { " MISMATCH" } else { "" }
        );
    }
    // Bounded like the other process-wide memos: a long session of distinct texts starts over.
    if clean.len() > 1 << 20 {
        clean = CleanBodies::new(identity);
    }
    *clean_bodies().lock().unwrap_or_else(|error| error.into_inner()) = Some(clean);
    dm_profile::request_mark("source_checks.bodies");
    let mut errors = Vec::new();
    for (body, found) in bodies.iter().zip(found) {
        for (offset, message, location) in found {
            let location = if offset == NO_LOCATION {
                None
            } else {
                location.or_else(|| frontend.location(body.expanded_span.start + offset))
            };
            errors.push(source_error(message, location));
        }
    }
    errors.extend(text_errors(frontend));
    errors.extend(raw_text_errors(frontend));
    dm_profile::request_mark("source_checks.text");
    errors.extend(unclosed_braces(frontend));
    dm_profile::request_mark("source_checks.braces");
    errors
}

/// A source file whose `{` blocks are still open at its end: DreamMaker
/// reports the line after the including directive. Directive lines (macro
/// bodies included) are not code and are skipped.
fn unclosed_braces(frontend: &ColdFrontend) -> Vec<Diagnostic> {
    // First occurrence of each DM file, in include order.
    let mut seen = HashSet::new();
    let candidates: Vec<(usize, usize, &std::path::PathBuf, &dm_preprocess::SourceText)> = frontend
        .plan
        .occurrences
        .iter()
        .enumerate()
        .filter_map(|(index, occurrence)| {
            let parent = occurrence.parent?;
            let extension = occurrence.path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
            if !extension.eq_ignore_ascii_case("dm") || !seen.insert(occurrence.path.as_ref()) {
                return None;
            }
            let text = frontend.plan.source_texts.get(occurrence.path.as_ref())?;
            Some((index, parent, occurrence.path.as_ref(), text))
        })
        .collect();
    // Open-brace state per file: kept by the file's text receipt (`FileReceipts`), else cached by text digest, so an edit
    // relexes only the files it changed and hashes no other.
    let open = BRACES.findings(
        "braces",
        candidates.iter().map(|(_, _, path, text)| (path.as_path(), *text)).collect(),
        |text| braces_open_cached(text),
    );
    let mut errors = Vec::new();
    for ((index, parent, _, _), open) in candidates.into_iter().zip(open) {
        if open {
            let occurrence = &frontend.plan.occurrences[index];
            let mut location = frontend.bodies.first().map(|body| body.source.clone());
            if let Some(location) = location.as_mut() {
                location.semantic_path = frontend.plan.occurrences[parent].semantic_path.clone();
                location.line = occurrence.directive_line + 1;
            }
            errors.push(source_error("inconsistent indentation or missing '}'".into(), location));
        }
    }
    errors
}

/// Findings of a per-file check by the file's text receipt: the text view (`SourceText::same_view`, the same immutable
/// allocation, which a file carries between requests while its text is unchanged) each finding was computed from, by path.
/// A file whose view is the held one keeps its finding without hashing or reading its text. `DMB_SOURCE_CHECKS_VERIFY=1`
/// computes every file's finding as well and reports any held one that differs.
struct FileReceipts<T> {
    held: std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, (dm_preprocess::SourceText, T)>>,
}
static BRACES: std::sync::LazyLock<FileReceipts<bool>> = std::sync::LazyLock::new(FileReceipts::new);
static RAW_TEXT: std::sync::LazyLock<FileReceipts<Vec<usize>>> = std::sync::LazyLock::new(FileReceipts::new);
pub(crate) fn source_checks_verify() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_SOURCE_CHECKS_VERIFY").is_some_and(|value| value == "1"))
}
impl<T: Clone + PartialEq + Send + Sync> FileReceipts<T> {
    fn new() -> Self {
        Self { held: std::sync::Mutex::new(std::collections::HashMap::new()) }
    }
    fn findings(
        &self,
        name: &str,
        files: Vec<(&std::path::Path, &dm_preprocess::SourceText)>,
        compute: impl Fn(&str) -> T + Sync,
    ) -> Vec<T> {
        let verify = source_checks_verify();
        let mut held = self.held.lock().unwrap_or_else(|error| error.into_inner());
        let differed = std::sync::atomic::AtomicUsize::new(0);
        let found: Vec<(T, bool)> = files
            .par_iter()
            .map(|(path, text)| {
                if let Some((view, value)) = held.get(*path).filter(|(view, _)| view.same_view(text)) {
                    if verify && compute(text.as_str()) != *value {
                        differed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    return (value.clone(), true);
                }
                (compute(text.as_str()), false)
            })
            .collect();
        let kept = found.iter().filter(|(_, kept)| *kept).count();
        for ((path, text), (value, kept)) in files.iter().zip(&found) {
            if !kept {
                held.insert(path.to_path_buf(), ((*text).clone(), value.clone()));
            }
        }
        if held.len() > files.len() {
            // A file left the build: hold only the current ones.
            let current: HashSet<&std::path::Path> = files.iter().map(|(path, _)| *path).collect();
            held.retain(|path, _| current.contains(path.as_path()));
        }
        drop(held);
        let differed = differed.into_inner();
        if verify || std::env::var_os("DMB_TIMINGS_DETAIL").is_some() {
            crate::daemon_eprintln!(
                "detail source_checks.{name} receipts: files={} kept={kept}{}",
                files.len(),
                if !verify {
                    String::new()
                } else if differed == 0 {
                    " verify: equal".to_owned()
                } else {
                    format!(" verify: {differed} DIFFER")
                }
            );
        }
        found.into_iter().map(|(value, _)| value).collect()
    }
}

/// Whether a file's `{` blocks are still open at its end, cached by text digest.
fn braces_open_cached(text: &str) -> bool {
    let cache = braces_cache();
    let digest = xxhash_rust::xxh3::xxh3_128(text.as_bytes());
    if let Some(&open) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&digest) {
        return open;
    }
    let open = braces_open(text);
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() > 1 << 18 {
        cache.clear();
    }
    cache.insert(digest, open);
    open
}

/// Whether a file's `{` blocks are still open at its end.
fn braces_open(text: &str) -> bool {
    {
        let lexed = dm_syntax::lex_spans(text);
        let mut depth = 0isize;
        let mut line_start = true;
        let mut directive = false;
        let mut continued = false;
        for token in &lexed.tokens {
            let piece = token.text(text);
            match token.kind {
                TokenKind::Newline => {
                    if !continued {
                        directive = false;
                    }
                    line_start = true;
                    continue;
                }
                TokenKind::Whitespace | TokenKind::Comment => continue,
                _ => {}
            }
            if line_start {
                directive = directive || piece == "#";
                line_start = false;
            }
            continued = piece == "\\";
            if directive || token.kind != TokenKind::Punctuation {
                continue;
            }
            match piece {
                "{" => depth += 1,
                "}" => depth -= 1,
                _ => {}
            }
        }
        depth > 0
    }
}

fn source_error(message: String, location: Option<SourceLocation>) -> Diagnostic {
    Diagnostic {
        kind: DiagnosticKind::SourceError,
        stage: DiagnosticStage::Syntax,
        message,
        location,
    }
}

type Token<'a> = (TokenKind, &'a str, usize);

/// A body error DreamMaker prints with no file or line (`error: invalid variable`).
const NO_LOCATION: usize = usize::MAX;

fn line_text<'a>(source: &'a str, line: &Line<'a>) -> &'a str {
    let Some(first) = line.tokens.first() else {
        return "";
    };
    let end = source[first.2..].find('\n').map_or(source.len(), |at| first.2 + at);
    source[first.2..end].trim_end()
}

/// Declared locals: name -> (declared type path, const).
fn locals<'a>(lines: &[Line<'a>]) -> BTreeMap<&'a str, (Option<String>, bool)> {
    let mut locals = BTreeMap::new();
    for line in lines.iter().skip(1) {
        let tokens = &line.tokens;
        if tokens.first().map(|token| token.1) != Some("var")
            || tokens.get(1).map(|token| token.1) != Some("/")
        {
            continue;
        }
        let mut parts = Vec::new();
        let mut index = 2;
        while let Some((TokenKind::Ident, text, _)) = tokens.get(index) {
            parts.push(*text);
            if tokens.get(index + 1).is_some_and(|token| token.1 == "/") {
                index += 2;
            } else {
                break;
            }
        }
        let Some(name) = parts.pop() else {
            continue;
        };
        let constant = parts.contains(&"const");
        let path: Vec<&str> = parts
            .into_iter()
            .filter(|part| !matches!(*part, "static" | "global" | "const" | "tmp"))
            .collect();
        locals
            .entry(name)
            .or_insert(((!path.is_empty()).then(|| format!("/{}", path.join("/"))), constant));
    }
    locals
}

fn parameters<'a>(header: &Line<'a>) -> HashSet<&'a str> {
    let open = header.tokens.iter().position(|token| token.1 == "(");
    header
        .tokens
        .iter()
        .skip(open.map_or(header.tokens.len(), |at| at + 1))
        .filter(|token| token.0 == TokenKind::Ident)
        .map(|token| token.1)
        .collect()
}

fn adjacent(left: &Token<'_>, right: &Token<'_>) -> bool {
    left.2 + left.1.len() == right.2
}

/// `target =`, `target op=`, `target++`, `++target` from token `at`.
fn writes(tokens: &[Token<'_>], start: usize, end: usize) -> bool {
    let text = |at: usize| tokens.get(at).map(|token| token.1);
    let after = end + 1;
    let plain = text(after) == Some("=") && text(after + 1) != Some("=");
    let compound = tokens.get(after).is_some_and(|op| op.0 == TokenKind::Operator)
        && tokens
            .get(after + 1)
            .is_some_and(|eq| eq.1 == "=" && adjacent(&tokens[after], eq))
        && text(after + 2) != Some("=")
        && !matches!(text(after), Some("=" | "!" | "<" | ">"));
    let postfix = matches!((text(after), text(after + 1)), (Some("+"), Some("+")) | (Some("-"), Some("-")));
    let prefix = start >= 2
        && matches!((text(start - 2), text(start - 1)), (Some("+"), Some("+")) | (Some("-"), Some("-")));
    plain || compound || postfix || prefix
}

fn type_path(tree: &dm_tree::SemanticTree, owner: dm_ir::TypeId) -> Option<&str> {
    tree.type_node(owner).and_then(|node| tree.symbols().text(node.path))
}

fn constant_member(tree: &dm_tree::SemanticTree, owner: Option<dm_ir::TypeId>, name: &str, reads: &mut BodyReads) -> bool {
    if let Some(owner) = owner {
        reads.owner(tree, owner);
        reads.names.insert(SymbolId::of(name));
    }
    owner
        .and_then(|owner| tree.resolve(owner, SymbolId::of(name), MemberKind::Var))
        .and_then(|member| tree.member(member))
        .is_some_and(|member| member.metadata.flags & 2 != 0)
}

const BUILTIN_TYPE_ROOTS: &[&str] = &[
    "alist", "appearance", "area", "atom", "callee", "client", "database", "datum", "exception",
    "filters", "generator", "icon", "image", "list", "matrix", "mob", "movable", "mutable_appearance",
    "obj", "particles", "pixloc", "regex", "savefile", "sound", "turf", "vector", "world",
];

pub(crate) fn known_type(tree: &dm_tree::SemanticTree, path: &str) -> bool {
    let root = path.trim_start_matches('/').split('/').next().unwrap_or("");
    tree.lookup_type(SymbolId::of(path)).is_some()
        || (BUILTIN_TYPE_ROOTS.contains(&root) && !path.trim_start_matches('/').contains('/'))
}

/// Words DreamMaker will not take as a formal's name (`if = null`, `set = null`).
const RESERVED_FORMAL_NAMES: &[&str] = &[
    "if", "else", "while", "var", "set", "for", "do", "switch", "spawn",
];

/// Operator words that cannot be the left side of `=`: `f(to = 1)` and `proc/f(to = null)` are
/// `missing left-hand argument to to.` and `... to =.` in DreamMaker, which reads them as the
/// operator. Reserved statement words are rejected as formal names only (pinned 516.1687,
/// fixtures/diagnostics/cases/keyword_*).
fn keyword_argument_errors(lines: &[Line<'_>], errors: &mut Vec<(usize, String, Option<SourceLocation>)>) {
    for (line_index, line) in lines.iter().enumerate() {
        let tokens = &line.tokens;
        let mut depth = 0usize;
        for (index, token) in tokens.iter().enumerate() {
            if token.0 == TokenKind::Punctuation {
                match token.1 {
                    "(" => depth += 1,
                    ")" => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
            if token.0 != TokenKind::Ident || depth == 0 {
                continue;
            }
            let opens = index
                .checked_sub(1)
                .map(|at| tokens[at].1)
                .is_some_and(|previous| matches!(previous, "(" | ","));
            if !opens {
                continue;
            }
            let next = tokens.get(index + 1).map(|next| next.1);
            let assigned = next == Some("=") && tokens.get(index + 2).map(|n| n.1) != Some("=");
            if assigned && matches!(token.1, "to" | "in") {
                errors.push((token.2, format!("missing left-hand argument to {}.", token.1), None));
                errors.push((token.2, "missing left-hand argument to =.".to_owned(), None));
            } else if line_index == 0
                && RESERVED_FORMAL_NAMES.contains(&token.1)
                && matches!(next, Some("=" | "," | ")"))
            {
                errors.push((token.2, format!("{}: invalid variable name: reserved word", token.1), None));
            }
        }
    }
}

/// `var/to`, `var/to = 1` and `var/obj/to = x`: the operator words cannot name a local. DreamMaker reports the bare form on the
/// word (`missing left-hand argument to to.`) and the typed form on the assignment (`... to =.`); pinned 516.1687.
fn keyword_local_errors(lines: &[Line<'_>], errors: &mut Vec<(usize, String, Option<SourceLocation>)>) {
    for line in lines.iter().skip(1) {
        let tokens = &line.tokens;
        if tokens.first().map(|token| token.1) != Some("var") || tokens.get(1).map(|token| token.1) != Some("/") {
            continue;
        }
        let mut index = 2;
        let mut parts = Vec::new();
        while let Some((TokenKind::Ident, text, _)) = tokens.get(index) {
            parts.push((*text, tokens[index].2));
            if tokens.get(index + 1).is_some_and(|token| token.1 == "/") {
                index += 2;
            } else {
                break;
            }
        }
        let Some(&(name, offset)) = parts.last() else {
            continue;
        };
        if !matches!(name, "to" | "in") {
            continue;
        }
        let assigned = tokens.get(index + 1).is_some_and(|token| token.1 == "=");
        if parts.len() == 1 {
            errors.push((offset, format!("missing left-hand argument to {name}."), None));
        } else if assigned {
            errors.push((offset, "missing left-hand argument to =.".to_owned(), None));
        }
    }
}

/// `typesof(/T/verb)` and `typesof(/T/proc)` name a path that exists only when `/T` itself declares such a member (inherited ones do
/// not count), and `typesof(/world)` is not a prototype. DreamMaker: `<path>: undefined type path`, `/world: not a prototype`; pinned
/// 516.1687 (fixtures/diagnostics/cases/typesof_*). Only `verb` is checked here: the engine's own procs are not in the tree.
fn typesof_errors(
    tree: &dm_tree::SemanticTree,
    lines: &[Line<'_>],
    errors: &mut Vec<(usize, String, Option<SourceLocation>)>,
    reads: &mut BodyReads,
) {
    for line in lines {
        let tokens = &line.tokens;
        for (index, token) in tokens.iter().enumerate() {
            if token.1 != "typesof" || tokens.get(index + 1).map(|next| next.1) != Some("(") {
                continue;
            }
            let mut at = index + 2;
            let start = at;
            let mut path = String::new();
            while tokens.get(at).map(|token| token.1) == Some("/") {
                match tokens.get(at + 1) {
                    Some((TokenKind::Ident, name, _)) => {
                        path.push('/');
                        path.push_str(name);
                        at += 2;
                    }
                    _ => break,
                }
            }
            if path.is_empty() || !matches!(tokens.get(at).map(|token| token.1), Some(")" | ",")) {
                continue;
            }
            let offset = tokens[start].2;
            if path == "/world" {
                errors.push((offset, "/world: not a prototype".to_owned(), None));
            } else if let Some(owner) = path.strip_suffix("/verb") {
                reads.paths.insert(SymbolId::of(owner));
                reads.members_of.insert(SymbolId::of(owner));
                let declares = tree
                    .lookup_type(SymbolId::of(owner))
                    .is_some_and(|owner| tree.members_in_order().any(|(_, member)| member.owner == owner && member.kind == MemberKind::Verb));
                if !declares {
                    errors.push((offset, format!("{path}: undefined type path"), None));
                }
            }
        }
    }
}

fn body_errors<'v>(
    frontend: &ColdFrontend,
    body: &BodyOccurrence,
    source: &str,
    var_names: &dyn Fn() -> &'v HashSet<SymbolId>,
    reads: &mut BodyReads,
) -> Vec<(usize, String, Option<SourceLocation>)> {
    let tree = &frontend.snapshot.tree;
    let owner = tree.member(body.member).map(|member| member.owner);
    let lines = significant_lines(source);
    let Some(header) = lines.first() else {
        return Vec::new();
    };
    let locals = locals(&lines);
    let parameters = parameters(header);
    let mut errors = Vec::new();
    // A local used before its `var/` line in an enclosing block: DreamMaker warns (local_warnings) and
    // code generation then fails with no location (fixtures/diagnostics/cases/var_before_def_*).
    for _ in crate::local_warnings::uses_before_definition(&lines) {
        errors.push((NO_LOCATION, "invalid variable".to_string(), None));
    }
    keyword_argument_errors(&lines, &mut errors);
    keyword_local_errors(&lines, &mut errors);
    typesof_errors(tree, &lines, &mut errors, reads);
    let mut braces = 0isize;
    let mut reported_types = HashSet::new();
    for line in lines.iter().skip(1) {
        let tokens = &line.tokens;
        for (index, token) in tokens.iter().enumerate() {
            if token.0 == TokenKind::Punctuation {
                match token.1 {
                    "{" => braces += 1,
                    "}" => braces -= 1,
                    _ => {}
                }
            }
            if token.0 != TokenKind::Ident {
                continue;
            }
            let previous = index.checked_sub(1).map(|at| tokens[at].1);
            let declaration = tokens.first().map(|first| first.1) == Some("var");
            // Constant assignment: `C`, `src.C`, `typed.C`.
            if !declaration && !matches!(previous, Some("." | ":" | "/")) {
                let member = tokens.get(index + 1).is_some_and(|dot| dot.1 == ".")
                    && tokens.get(index + 2).is_some_and(|name| name.0 == TokenKind::Ident);
                let (end, field_owner, field, subject) = if member {
                    let receiver = token.1;
                    let owner_type = if receiver == "src" {
                        owner
                    } else {
                        locals.get(receiver).and_then(|(path, _)| path.as_deref()).and_then(|path| {
                            reads.paths.insert(SymbolId::of(path));
                            tree.lookup_type(SymbolId::of(path))
                        })
                    };
                    let field = tokens[index + 2].1;
                    (index + 2, owner_type, field, format!("{receiver}.{field}"))
                } else {
                    (index, owner, token.1, token.1.to_owned())
                };
                let local = locals.get(token.1);
                let constant = if member {
                    constant_member(tree, field_owner, field, reads)
                } else if let Some((_, constant)) = local {
                    *constant
                } else {
                    !parameters.contains(token.1) && constant_member(tree, owner, field, reads)
                };
                if constant && writes(tokens, index, end) {
                    errors.push((token.2, format!("{subject}: cannot change constant value"), None));
                }
            }
            // `X:name` with no type anywhere declaring `name`.
            if previous == Some(":")
                && index >= 2
                && adjacent(&tokens[index - 2], &tokens[index - 1])
                && adjacent(&tokens[index - 1], token)
                && (tokens[index - 2].0 == TokenKind::Ident || matches!(tokens[index - 2].1, ")" | "]"))
                && tokens.get(index + 1).is_none_or(|next| next.1 != "(")
                && !tokens[..index].iter().any(|earlier| earlier.1 == "?")
                && {
                    reads.names.insert(SymbolId::of(token.1));
                    !var_names().contains(&SymbolId::of(token.1))
                }
                && !dm_ir::builtin_names::is_builtin_var(token.1)
            {
                errors.push((
                    token.2,
                    dm_codegen_byond::undefined_member_message(line_text(source, line), token.1),
                    None,
                ));
            }
            // A read of a local whose declared type does not exist.
            if !declaration && !matches!(previous, Some("." | ":" | "/")) {
                if let Some((Some(path), _)) = locals.get(token.1) {
                    if !parameters.contains(token.1)
                        && !path.starts_with("/list")
                        && {
                            reads.paths.insert(SymbolId::of(path));
                            !known_type(tree, path)
                        }
                        && reported_types.insert(token.1)
                    {
                        let statement = line_text(source, line);
                        let subject = match statement.strip_prefix("return") {
                            Some(rest) if rest.trim() == token.1 => format!("return{}", token.1),
                            _ => token.1.to_owned(),
                        };
                        errors.push((token.2, format!("{subject}: undefined type: {path}"), None));
                    }
                }
            }
        }
    }
    let _ = braces;
    indentation_errors(&lines, &mut errors);
    errors
}

/// DreamMaker takes the length of the first indented line (tabs and spaces count one each) as the indent unit; a later
/// line must be a whole number of units and at most one unit deeper than the previous code line. A rejected line does
/// not become the previous line, so each line of a bad run is reported (pinned 516.1681,
/// fixtures/diagnostics/cases/tab_space_mix).
fn indentation_errors(lines: &[Line<'_>], errors: &mut Vec<(usize, String, Option<SourceLocation>)>) {
    let mut unit = 0usize;
    let mut previous_depth = 0usize;
    for line in lines.iter().skip(1) {
        if line.tokens.is_empty() || line.continuation {
            continue;
        }
        let width = line.indent_text.chars().count();
        if width == 0 {
            // A new top-level definition starts its own unit.
            unit = 0;
            previous_depth = 0;
            continue;
        }
        if unit == 0 {
            unit = width;
        }
        let depth = width / unit;
        if width % unit != 0 || depth > previous_depth + 1 {
            errors.push((line.tokens[0].2, "inconsistent indentation".into(), None));
            continue;
        }
        previous_depth = depth;
    }
}

/// DreamMaker's text macros and escapes that a word after `\` may name.
const TEXT_MACROS: &[&str] = &[
    "A", "An", "His", "Hers", "He", "Roman", "She", "The", "a", "an", "b", "black", "blue", "bold",
    "c", "cyan", "f", "font", "green", "he", "hers", "herself", "him", "himself", "his", "i",
    "icon", "improper", "italic", "l", "o", "proper", "red", "ref", "roman", "s", "she", "th",
    "the", "u", "white", "yellow",
];

fn valid_escape(after: &str) -> bool {
    let mut chars = after.chars();
    let Some(first) = chars.next() else {
        return true;
    };
    match first {
        '"' | '\\' | '[' | ']' | '<' | '>' | '\'' | '&' | ' ' | '\t' | '\r' | '\n' | 'n' | 't' => true,
        'x' if after.len() >= 3 && after[1..3].chars().all(|ch| ch.is_ascii_hexdigit()) => true,
        'u' if after.len() >= 5 && after[1..5].chars().all(|ch| ch.is_ascii_hexdigit()) => true,
        ch if ch.is_ascii_alphanumeric() => {
            let word: String = after
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                .collect();
            TEXT_MACROS.contains(&word.as_str())
        }
        _ => false,
    }
}

/// Text with embedded expressions collapsed to `[]`, as DreamMaker quotes it.
fn collapsed(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '[' => {
                if depth == 0 {
                    out.push('[');
                }
                depth += 1;
            }
            ']' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    out.push(']');
                }
            }
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Undefined text escapes and constant division by zero, over all code.
/// Per-piece screen for `text_errors`, cached by the piece's text digest.
/// Pieces are the expanded text cut at body boundaries (a body is a complete
/// statement block, so no token crosses a cut). A piece with any possible
/// error, or a boundary that could complete one, sends the request to the
/// exact whole-text pass; a clean tree never does.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PieceScreen {
    candidate: bool,
    /// First two and last two significant tokens, for cross-cut lookbehind.
    head: Vec<(TokenKind, String)>,
    tail: Vec<(TokenKind, String)>,
}

/// A plain `"text"` literal that runs over a line break. DreamMaker ends the literal at the newline (`unterminated text
/// (expecting ")`); only `{"..."}` is multi-line, and a backslash before the break continues the literal. Pinned 516.1687.
fn unterminated_plain_text(token: &str) -> bool {
    unterminated_break(token).is_some()
}

/// The byte offset (in the token) of the first line break DreamMaker ends the literal at. A backslash before a break continues the
/// literal and also skips the whitespace that follows, blank lines included (pinned 516.1687).
fn unterminated_break(token: &str) -> Option<usize> {
    if !token.starts_with('"') {
        return None;
    }
    scan_text(token.as_bytes(), 0).1
}

/// Scans the literal opening at `bytes[start]`: the index after it, and the first bare break inside the text itself. Breaks inside
/// an embedded `[expression]` are code, and its own literals are scanned the same way.
fn scan_text(bytes: &[u8], start: usize) -> (usize, Option<usize>) {
    let mut at = start + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => {
                // A backslash directly before LF or CR LF continues the literal (pinned 516.1687; the corpus case
                // string_backslash_crlf has real CR LF bytes). A backslash before the letter `r` is an escape and the break ends it.
                let next = at + 1;
                let line_end = match (bytes.get(next), bytes.get(next + 1)) {
                    (Some(b'\n'), _) => Some(next),
                    (Some(b'\r'), Some(b'\n')) => Some(next + 1),
                    _ => None,
                };
                if let Some(line_end) = line_end {
                    at = line_end + 1;
                    while bytes.get(at).is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n')) {
                        at += 1;
                    }
                } else {
                    at += 2;
                }
            }
            b'\n' => return (at, Some(at)),
            b'[' => {
                let mut depth = 1;
                at += 1;
                while at < bytes.len() && depth > 0 {
                    match bytes[at] {
                        b'"' => {
                            let (end, bad) = scan_text(bytes, at);
                            if bad.is_some() {
                                return (end, bad);
                            }
                            at = end;
                            continue;
                        }
                        b'[' => depth += 1,
                        b']' => depth -= 1,
                        _ => {}
                    }
                    at += 1;
                }
            }
            b'"' => return (at + 1, None),
            _ => at += 1,
        }
    }
    (at, None)
}

/// Offsets of every unterminated literal one lexer token causes. DreamMaker ends the literal at the break and lexes the next line
/// afresh, so a leftover `"` on a following line (the old literal's closing quote) opens a literal of its own that the line never
/// closes: one more error at that quote (pinned 516.1681, fixtures/diagnostics/cases/string_backslash_r_escape).
fn literal_break_errors(text: &str, start: usize, end: usize, token: &str) -> Vec<usize> {
    let Some(at) = unterminated_break(token) else {
        return Vec::new();
    };
    let mut found = vec![start + at];
    let mut line = start + at + 1;
    while line < text.len() && line <= end {
        let line_end = text[line..].find('\n').map_or(text.len(), |next| line + next);
        let bytes = text[line..line_end].as_bytes();
        let mut open = None;
        let mut index = 0;
        while index < bytes.len() {
            match bytes[index] {
                b'\\' => index += 1,
                b'/' if bytes.get(index + 1) == Some(&b'/') => break,
                b'"' => open = if open.is_some() { None } else { Some(line + index) },
                _ => {}
            }
            index += 1;
        }
        if let Some(quote) = open {
            found.push(quote);
        }
        line = line_end + 1;
    }
    found
}

/// Offsets of plain `"text"` literals that run over a line break in one source file, cached by content.
fn braces_cache() -> &'static std::sync::Mutex<std::collections::HashMap<u128, bool>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<u128, bool>>> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}
fn unterminated_cache() -> &'static std::sync::Mutex<std::collections::HashMap<u128, Vec<usize>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<u128, Vec<usize>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}
fn unterminated_text_offsets(text: &str) -> Vec<usize> {
    let cache = unterminated_cache();
    let digest = xxhash_rust::xxh3::xxh3_128(text.as_bytes());
    if let Some(found) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&digest) {
        return found.clone();
    }
    let found: Vec<usize> = if text.contains('"') {
        dm_syntax::lex_spans(text)
            .tokens
            .iter()
            .filter(|token| matches!(token.kind, TokenKind::String | TokenKind::Interpolation))
            .flat_map(|token| literal_break_errors(text, token.span.start, token.span.end, token.text(text)))
            .collect()
    } else {
        Vec::new()
    };
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() > 1 << 16 {
        cache.clear();
    }
    cache.insert(digest, found.clone());
    found
}

/// `"text"` over a line break, read from the source files themselves: in expanded text a backslash continuation has already become
/// a break, so only the original bytes tell the two apart. DreamMaker: `unterminated text (expecting ")` at the opening line.
fn raw_text_errors(frontend: &ColdFrontend) -> Vec<Diagnostic> {
    let _timer = dm_profile::detail_timer("source_checks.raw_text");
    // Per file by its text receipt (`FileReceipts`): an unchanged file is neither hashed nor lexed.
    let files: Vec<(usize, &dm_tree::frontend::SourceFile)> = frontend
        .files
        .iter()
        .enumerate()
        .filter(|(_, file)| file.captured && file.path.extension().is_some_and(|extension| extension == "dm"))
        .collect();
    let offsets = RAW_TEXT.findings(
        "raw_text",
        files.iter().map(|(_, file)| (file.path.as_path(), &file.text)).collect(),
        unterminated_text_offsets,
    );
    let found: Vec<(usize, Vec<usize>)> = files
        .iter()
        .zip(offsets)
        .map(|((index, _), offsets)| (*index, offsets))
        .filter(|(_, offsets)| !offsets.is_empty())
        .collect();
    let mut errors = Vec::new();
    for (index, offsets) in found {
        let file = &frontend.files[index];
        let Some(occurrence) = frontend
            .plan
            .occurrences
            .iter()
            .position(|include| !include.suppressed && include.path == file.path)
        else {
            continue;
        };
        let include = &frontend.plan.occurrences[occurrence];
        let mut chain = vec![occurrence];
        let mut parent = include.parent;
        while let Some(next) = parent {
            chain.push(next);
            parent = frontend.plan.occurrences[next].parent;
        }
        chain.reverse();
        let encounter_ordinal = frontend
            .plan
            .regions
            .iter()
            .find(|region| region.occurrence == occurrence)
            .map_or(0, |region| region.encounter_ordinal);
        for offset in offsets {
            let line = file.line_starts.partition_point(|start| *start <= offset);
            errors.push(source_error(
                "unterminated text (expecting \")".to_owned(),
                Some(SourceLocation {
                    span: dm_ir::Span {
                        file: file.id,
                        start: offset as u32,
                        end: offset as u32,
                    },
                    path: std::sync::Arc::clone(&include.path),
                    semantic_path: std::sync::Arc::clone(&include.semantic_path),
                    line,
                    encounter_ordinal,
                    include_occurrence: occurrence,
                    include_chain: chain.clone().into(),
                    macro_expansions: std::sync::Arc::new(Vec::new()),
                }),
            ));
        }
    }
    errors
}

fn screen_piece(text: &str) -> PieceScreen {
    let lexed = dm_syntax::lex_spans(text);
    let tokens: Vec<Token<'_>> = lexed
        .tokens
        .iter()
        .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Newline | TokenKind::Comment))
        .map(|token| (token.kind, token.text(text), token.span.start))
        .collect();
    let mut candidate = false;
    for (index, token) in tokens.iter().enumerate() {
        match token.0 {
            TokenKind::String | TokenKind::Interpolation if token.1.starts_with('"') || token.1.starts_with("{\"") => {
                if unterminated_plain_text(token.1) {
                    // DreamMaker reports the unterminated literal and never reads its escapes.
                    continue;
                }
                let quote = if token.1.starts_with('{') { 2 } else { 1 };
                let body = &token.1[quote..token.1.len().saturating_sub(quote).max(quote)];
                let mut at = 0;
                while let Some(found) = body[at..].find('\\') {
                    let position = at + found;
                    let after = &body[position + 1..];
                    if after.starts_with('\\') {
                        at = position + 2;
                        continue;
                    }
                    if !valid_escape(after) {
                        candidate = true;
                        break;
                    }
                    at = position + 1;
                }
            }
            TokenKind::Number if index >= 2 => {
                let operator = tokens[index - 1].1;
                let left = tokens[index - 2];
                candidate |= zero_divisor(token.1, operator, left.1)
                    && (operator == "%" || left.0 == TokenKind::Number);
            }
            _ => {}
        }
        if candidate {
            break;
        }
    }
    let owned = |token: &Token<'_>| (token.0, token.1.to_owned());
    PieceScreen {
        candidate,
        head: tokens.iter().take(2).map(owned).collect(),
        tail: tokens.iter().rev().take(2).rev().map(owned).collect(),
    }
}

fn piece_cache() -> &'static std::sync::Mutex<std::collections::HashMap<u128, PieceScreen>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<u128, PieceScreen>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Whether the exact text pass could report anything.
fn text_may_error(frontend: &ColdFrontend) -> bool {
    let text = frontend.expanded.text.as_str();
    let mut spans: Vec<_> = frontend.bodies.iter().map(|body| body.expanded_span.range()).collect();
    spans.sort_by_key(|span| (span.start, span.end));
    let mut cuts = vec![0];
    for span in spans {
        let (start, end) = (span.start.min(text.len()), span.end.min(text.len()));
        if start >= *cuts.last().unwrap() && end >= start {
            cuts.push(start);
            cuts.push(end);
        }
    }
    cuts.push(text.len());
    cuts.dedup();
    let pieces: Vec<&str> = cuts
        .windows(2)
        .filter_map(|pair| text.get(pair[0]..pair[1]))
        .collect();
    let digests: Vec<u128> = pieces
        .par_iter()
        .map(|piece| xxhash_rust::xxh3::xxh3_128(piece.as_bytes()))
        .collect();
    // Screens are read from the cache in place: cloning each piece's screen (its head and tail token strings) out of the
    // cache and back cost an allocation per token of 120k pieces on every request.
    let missing: Vec<usize> = {
        let cache = piece_cache().lock().unwrap_or_else(|e| e.into_inner());
        digests.iter().enumerate().filter(|(_, digest)| !cache.contains_key(digest)).map(|(index, _)| index).collect()
    };
    let screened: Vec<PieceScreen> = missing.par_iter().map(|&index| screen_piece(pieces[index])).collect();
    let cache = {
        let mut cache = piece_cache().lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() + screened.len() > 1 << 20 {
            // Only the current pieces are kept: the ones already held are screened again below.
            let current: HashSet<u128> = digests.iter().copied().collect();
            cache.retain(|digest, _| current.contains(digest));
        }
        for (&index, screen) in missing.iter().zip(screened) {
            cache.entry(digests[index]).or_insert(screen);
        }
        cache
    };
    let screens = digests.iter().map(|digest| cache.get(digest).expect("every current piece was screened"));
    let mut previous: Vec<&(TokenKind, String)> = Vec::new();
    for screen in screens {
        if screen.candidate {
            return true;
        }
        // A zero among a piece's first two tokens may complete `% 0` or
        // `number / 0` with tokens of the preceding pieces.
        let mut window = previous.clone();
        window.extend(screen.head.iter());
        let base = previous.len();
        for index in base..window.len() {
            if index >= 2 && window[index].0 == TokenKind::Number {
                let operator = window[index - 1].1.as_str();
                if zero_divisor(&window[index].1, operator, &window[index - 2].1)
                    && (operator == "%" || window[index - 2].0 == TokenKind::Number)
                {
                    return true;
                }
            }
        }
        if !screen.tail.is_empty() {
            let mut last = previous;
            last.extend(screen.tail.iter());
            let keep = last.len().saturating_sub(2);
            previous = last.split_off(keep);
        }
    }
    false
}

fn text_errors(frontend: &ColdFrontend) -> Vec<Diagnostic> {
    let screen_timer = dm_profile::detail_timer("source_checks.text_screen");
    let may_error = text_may_error(frontend);
    drop(screen_timer);
    if !may_error {
        return Vec::new();
    }
    let text = frontend.expanded.text.as_str();
    let lexed = dm_syntax::lex_spans(text);
    let tokens: Vec<Token<'_>> = lexed
        .tokens
        .iter()
        .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Newline | TokenKind::Comment))
        .map(|token| (token.kind, token.text(text), token.span.start))
        .collect();
    let mut errors = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match token.0 {
            TokenKind::String | TokenKind::Interpolation if token.1.starts_with('"') || token.1.starts_with("{\"") => {
                let quote = if token.1.starts_with('{') { 2 } else { 1 };
                let body = &token.1[quote..token.1.len().saturating_sub(quote).max(quote)];
                let mut at = 0;
                while let Some(found) = body[at..].find('\\') {
                    let position = at + found;
                    let after = &body[position + 1..];
                    if after.starts_with('\\') {
                        at = position + 2;
                        continue;
                    }
                    if !valid_escape(after) {
                        let line_start = text[..token.2].rfind('\n').map_or(0, |at| at + 1);
                        let line_end = text[token.2..].find('\n').map_or(text.len(), |at| token.2 + at);
                        let statement: String = dm_syntax::lex_spans(&text[line_start..line_end])
                            .tokens
                            .iter()
                            .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Comment))
                            .map(|token| token.text(&text[line_start..line_end]))
                            .collect();
                        let subject = if body.contains('[') {
                            format!("text\"{}\"", collapsed(body))
                        } else {
                            statement
                        };
                        errors.push(source_error(
                            format!(
                                "{subject}: undefined text macro or escape sequence: \\{}",
                                collapsed(after)
                            ),
                            frontend.location(token.2),
                        ));
                        break;
                    }
                    at = position + 1;
                }
            }
            TokenKind::Number if index >= 2 => {
                let operator = tokens[index - 1].1;
                let left = tokens[index - 2];
                if zero_divisor(token.1, operator, left.1)
                    && (operator == "%" || left.0 == TokenKind::Number)
                {
                    errors.push(source_error(
                        format!("{}: attempted division by zero", token.1),
                        frontend.location(token.2),
                    ));
                }
            }
            _ => {}
        }
    }
    errors
}

/// A literal divisor DreamMaker rejects: `/ 0`, and `% n` where n truncates to 0 (`% 0.5` is `attempted division by zero`).
/// `%%` is the real-valued modulo, which accepts a fraction. Pinned 516.1687 (fixtures/diagnostics/cases/mod_fractional_divisor).
fn zero_divisor(number: &str, operator: &str, before_operator: &str) -> bool {
    let Ok(value) = number.parse::<f64>() else {
        return false;
    };
    match operator {
        "/" => value == 0.0,
        "%" => before_operator != "%" && value.trunc() == 0.0,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{collapsed, keyword_argument_errors, unterminated_plain_text, valid_escape, RESERVED_FORMAL_NAMES};
    use crate::local_warnings::significant_lines;
    fn keyword_errors(source: &str) -> Vec<String> {
        let lines = significant_lines(source);
        let mut errors = Vec::new();
        keyword_argument_errors(&lines, &mut errors);
        errors.into_iter().map(|error| error.1).collect()
    }

    fn indentation(source: &str) -> usize {
        let lines = significant_lines(source);
        let mut errors = Vec::new();
        super::indentation_errors(&lines, &mut errors);
        errors.len()
    }

    struct Text(String);
    impl dm_preprocess::SourceProvider for Text {
        fn read(&self, _: &std::path::Path) -> Result<String, String> {
            Ok(self.0.clone())
        }
    }
    fn checked(source: &str) -> Vec<String> {
        let front = dm_tree::frontend::build(
            std::path::Path::new("source-check-memo.dme"),
            &Text(source.into()),
            &Default::default(),
            1,
        )
        .unwrap();
        super::check(&front).into_iter().map(|error| error.message).collect()
    }
    /// The clean-body memo (`check`) never hides an error: a body with errors is reported on every check, an edit that breaks a
    /// clean body is reported, and a declaration change that breaks an unchanged body (another tree) is reported.
    #[test]
    fn remembered_clean_bodies_never_hide_an_error() {
        let clean = "/datum/probe\n    var/const/limit = 1\n/datum/probe/proc/use()\n    return limit\n";
        assert!(checked(clean).is_empty());
        assert!(checked(clean).is_empty());
        let broken = "/datum/probe\n    var/const/limit = 1\n/datum/probe/proc/use()\n    limit = 2\n    return limit\n";
        for _ in 0..2 {
            assert!(checked(broken).iter().any(|message| message.contains("cannot change constant value")), "{:?}", checked(broken));
        }
        assert!(checked(clean).is_empty());
        // The same body text, now writing a var that became const: only the declaration changed.
        let writes = "/datum/probe/proc/use()\n    limit = 2\n    return limit\n";
        assert!(checked(&format!("/datum/probe\n    var/limit = 1\n{writes}")).is_empty());
        assert!(checked(&format!("/datum/probe\n    var/const/limit = 1\n{writes}"))
            .iter()
            .any(|message| message.contains("cannot change constant value")));
    }
    fn tree_of(source: &str) -> std::sync::Arc<dm_tree::SemanticTree> {
        let front =
            dm_tree::frontend::build(std::path::Path::new("source-check-carry.dme"), &Text(source.into()), &Default::default(), 1)
                .unwrap();
        std::sync::Arc::clone(&front.snapshot.tree)
    }
    /// A classified declaration change drops exactly the clean bodies that read something it changed (a name, a type path, a
    /// type under a changed ancestry, a type whose own members were listed) and every unread (seeded) body; a change the
    /// memo cannot place (another starting tree, none at all) drops them all.
    #[test]
    fn a_declaration_change_reaches_only_the_clean_bodies_that_read_it() {
        use super::{BodyReads, CleanBodies};
        use dm_ir::SymbolId;
        use dm_tree::change_set::{ChangeSince, StructuralChangeSet};
        let key = |n: u128| (SymbolId::of("/datum/a"), n);
        let reads = |names: &[&str], owners: &[&str], paths: &[&str], members_of: &[&str]| {
            let set = |items: &[&str]| items.iter().map(|item| SymbolId::of(item)).collect();
            BodyReads { names: set(names), owners: set(owners), paths: set(paths), members_of: set(members_of) }
        };
        let first = tree_of("/datum/a\n    var/x = 1\n/datum/b\n/datum/b/c\n");
        let second = tree_of("/datum/a\n    var/x = 2\n/datum/b\n/datum/b/c\n/datum/d\n");
        let third = tree_of("/datum/a\n    var/x = 3\n/datum/b\n/datum/d\n");
        let mut memo = CleanBodies::new(7);
        memo.insert(key(1), Some(reads(&["x"], &["/datum/a"], &[], &[])));
        memo.insert(key(2), Some(reads(&["y"], &["/datum/b/c"], &[], &[])));
        memo.insert(key(3), Some(reads(&[], &[], &["/datum/d"], &[])));
        memo.insert(key(4), Some(reads(&[], &[], &[], &["/datum/a"])));
        memo.insert(key(5), Some(BodyReads::default()));
        memo.insert(key(6), None);
        let names = ChangeSince {
            from_identity: 7,
            set: StructuralChangeSet {
                member_owners: [SymbolId::of("/datum/a")].into(),
                names: [SymbolId::of("x")].into(),
                rows_changed: 1,
                ..Default::default()
            },
        };
        memo.carry(&first, Some(&names));
        let held = |memo: &CleanBodies| (1..=6).filter(|n| memo.contains(&key(*n))).collect::<Vec<_>>();
        assert_eq!(held(&memo), vec![2, 3, 5], "a changed name and owner reach bodies 1 and 4; the unread body 6 drops");
        let hierarchy = ChangeSince {
            from_identity: first.declaration_identity(),
            set: StructuralChangeSet { hierarchy: [SymbolId::of("/datum/b")].into(), ..Default::default() },
        };
        memo.carry(&second, Some(&hierarchy));
        assert_eq!(held(&memo), vec![3, 5], "a reparented ancestor reaches body 2, read through /datum/b/c");
        memo.insert(key(1), Some(reads(&["x"], &[], &[], &[])));
        let added = ChangeSince {
            from_identity: second.declaration_identity(),
            set: StructuralChangeSet { hierarchy: [SymbolId::of("/datum/d")].into(), ..Default::default() },
        };
        memo.carry(&second, Some(&added));
        assert_eq!(held(&memo), vec![1, 3, 5], "the same tree carries nothing away");
        let removed = ChangeSince {
            from_identity: second.declaration_identity(),
            set: StructuralChangeSet { hierarchy: [SymbolId::of("/datum/b/c")].into(), ..Default::default() },
        };
        let mut other = CleanBodies::new(second.declaration_identity());
        other.insert(key(3), Some(reads(&[], &[], &["/datum/b/c"], &[])));
        other.insert(key(5), Some(BodyReads::default()));
        other.carry(&third, Some(&removed));
        assert_eq!(held(&other), vec![5], "a removed type reaches the body that looked its path up");
        let stale = ChangeSince { from_identity: 1, set: Default::default() };
        memo.carry(&third, Some(&stale));
        assert_eq!(held(&memo), Vec::<u128>::new(), "a change from another tree drops every body");
    }
    #[test]
    fn indent_unit_is_the_first_indented_line() {
        // Pinned 516.1681: fixtures/diagnostics/cases/tab_space_mix.
        assert_eq!(indentation("/proc/t()
	if(1)
	  return 1
	return 2
"), 1);
        assert_eq!(indentation("/proc/t()
	if(1)
	  return 1
	  return 3
	return 2
"), 2);
        assert_eq!(indentation("/proc/t()
  if(1)
	return 1
  return 2
"), 1);
        assert_eq!(indentation("/proc/t()
  if(1)
    if(1)
          return 1
"), 1);
        // Mixed tabs and spaces count one column each: these are accepted.
        assert_eq!(indentation("/proc/t()
	if(1)
  return 1
	return 2
"), 0);
        assert_eq!(indentation("/proc/t()
	if(1)
	 return 1
	return 2
"), 0);
        assert_eq!(indentation("/proc/t()
	if(1)
		return 1
	return 2
"), 0);
        assert_eq!(indentation("/proc/a()
	return 1
/proc/b()
    return 1
"), 0);
    }

    #[test]
    fn operator_words_are_not_argument_names() {
        // Pinned 516.1687: fixtures/diagnostics/cases/keyword_named_arg_to, keyword_formal_to.
        for word in ["to", "in"] {
            let expected = vec![
                format!("missing left-hand argument to {word}."),
                "missing left-hand argument to =.".to_owned(),
            ];
            assert_eq!(keyword_errors(&format!("/proc/f(a = 1, {word} = null)
    return a
")), expected);
            assert_eq!(keyword_errors(&format!("/proc/g()
    return f(1, {word} = 2)
")), expected);
        }
        for fine in [
            "/proc/f(a = 1, step = 2)
    return f(a, step = 3)
",
            "/proc/f(a)
    for(var/x in a)
        return x
",
            "/proc/f(list/a)
    return f(a, a == 2)
",
            "/proc/f(mob/M in view())
    return M
",
            "/proc/f(a = 1)
    var/to = 3
    return to
",
        ] {
            assert!(keyword_errors(fine).is_empty(), "{fine}");
        }
    }

    #[test]
    fn reserved_words_are_rejected_as_formal_names_only() {
        // Pinned 516.1687: fixtures/diagnostics/cases/keyword_formal_if, keyword_formal_set, keyword_arg_if_ok.
        for word in RESERVED_FORMAL_NAMES {
            assert_eq!(
                keyword_errors(&format!("/proc/f(a = 1, {word} = null)
    return a
")),
                vec![format!("{word}: invalid variable name: reserved word")]
            );
            assert!(keyword_errors(&format!("/proc/g()
    return f(1, {word} = 2)
")).is_empty());
        }
    }

    #[test]
    fn operator_words_cannot_name_a_local() {
        // Pinned 516.1687: fixtures/diagnostics/cases/keyword_local_*.
        let local_errors = |source: &str| {
            let lines = significant_lines(source);
            let mut errors = Vec::new();
            super::keyword_local_errors(&lines, &mut errors);
            errors.into_iter().map(|error| error.1).collect::<Vec<_>>()
        };
        assert_eq!(local_errors("/proc/f()\n    var/to = 1\n    return 1\n"), vec!["missing left-hand argument to to."]);
        assert_eq!(local_errors("/proc/f()\n    var/in\n    return 1\n"), vec!["missing left-hand argument to in."]);
        assert_eq!(local_errors("/proc/f()\n    var/obj/to = null\n    return 1\n"), vec!["missing left-hand argument to =."]);
        assert!(local_errors("/proc/f()\n    var/obj/tool = null\n    var/to_chat = 1\n    return 1\n").is_empty());
    }

    #[test]
    fn literal_divisors_follow_dreammaker() {
        use super::zero_divisor;
        // Pinned 516.1687: `% 0.5` truncates the divisor to 0; `/ 0.5` and `%% 0.5` are fine.
        assert!(zero_divisor("0", "/", "5") && zero_divisor("0", "%", "5") && zero_divisor("0.5", "%", "5"));
        assert!(!zero_divisor("0.5", "/", "5") && !zero_divisor("1", "%", "5") && !zero_divisor("2.5", "%", "5"));
        assert!(!zero_divisor("0.5", "%%", "5"));
    }

    #[test]
    fn plain_text_cannot_span_a_line_break() {
        // Pinned 516.1687: a break inside "..." is `unterminated text (expecting ")`; {"..."} and a backslash continuation are fine.
        assert!(unterminated_plain_text("\"one\ntwo\""));
        assert!(!unterminated_plain_text("\"one two\""));
        assert!(!unterminated_plain_text("\"one\\\ntwo\""));
        assert!(!unterminated_plain_text("{\"one\ntwo\"}"));
        // The continuation skips the whitespace after it, blank lines included; a later bare break still ends the literal.
        assert!(!unterminated_plain_text("\"one\\\n\n   two\""));
        assert!(!unterminated_plain_text("\"one\\\r\n  two\""));
        assert!(unterminated_plain_text("\"one\\r\n  two\""));
        assert_eq!(super::unterminated_break("\"ab\\r\ncd\""), Some(5));
        assert!(unterminated_plain_text("\"one\\\n   two\n  three\""));
        assert_eq!(super::unterminated_break("\"ab\ncd\""), Some(3));
        // Breaks inside an embedded [expression] are code, nested literals included.
        assert!(!unterminated_plain_text("\"x [pick(\n\"a\",\n\"b\")] y\""));
        assert!(unterminated_plain_text("\"x [pick(\"a\nb\")] y\""));
        assert!(unterminated_plain_text("\"x [1]\ny\""));
    }

    #[test]
    fn backslash_before_cr_lf_continues_a_literal() {
        // Pinned 516.1687: fixtures/diagnostics/cases/string_backslash_crlf (real CR LF bytes) and string_backslash_r_escape.
        let crlf = "\"ab\\\r\n\t\tcd\"";
        let lf = "\"ab\\\n\t\tcd\"";
        let escape_r = "\"ab\\r\n\t\tcd\"";
        assert!(!unterminated_plain_text(crlf));
        assert!(!unterminated_plain_text(lf));
        assert!(unterminated_plain_text(escape_r));
    }

    #[test]
    fn leftover_quote_after_a_break_opens_another_unterminated_literal() {
        // Pinned 516.1681: errors at lines 2 and 3 for `"ab\r<LF>\t\tcd"` (escape letter r), and for a bare break.
        for text in ["x\n\"ab\\r\n\t\tcd\"\n", "x\n\"ab\n\t\tcd\"\n"] {
            let start = text.find('"').unwrap();
            let end = text.rfind('"').unwrap() + 1;
            let found = super::literal_break_errors(text, start, end, &text[start..end]);
            assert_eq!(found.len(), 2, "{text:?}");
            assert_eq!(found[1], end - 1);
        }
        assert_eq!(super::literal_break_errors("\"a\\\nb\"\n", 0, 6, "\"a\\\nb\"").len(), 0);
    }

    #[test]
    fn escapes_follow_dreammaker() {
        for valid in ["n", "nabc", "the", "theabc", "x41", "u0041", "\"", " ", "proper[x]", "s"] {
            assert!(valid_escape(valid), "{valid}");
        }
        for invalid in ["qdef", "abc", "x4", "1", ".", "Ref", "its"] {
            assert!(!valid_escape(invalid), "{invalid}");
        }
        assert_eq!(collapsed("a\\q[src.name] b"), "a\\q[] b");
    }
}

/// The memos of this module in the disk cache (stage 16), one record per tree declaration identity: the clean bodies of that
/// tree and the text memos (pure functions of their text, valid under any tree).
mod stored {
    use super::*;
    use dm_ir::exact_codec::{token_kind, token_kind_byte, CodecError, CodecResult, Reader, Writer};
    const STAGE: u32 = 16;
    const VERSION: u32 = 1;
    pub(super) fn key(identity: u128) -> dm_cache::RecordKey {
        dm_cache::RecordKey { stage: STAGE, version: VERSION, content: identity }
    }
    #[derive(Debug, PartialEq, Eq)]
    pub(super) struct Memo {
        identity: u128,
        clean: Vec<(SymbolId, u128)>,
        braces: Vec<(u128, bool)>,
        unterminated: Vec<(u128, Vec<usize>)>,
        pieces: Vec<(u128, PieceScreen)>,
    }
    /// Entry counts of every memo (a request that changed none stores nothing).
    pub(super) fn sizes() -> [usize; 4] {
        let lock = |count: usize| count;
        [
            lock(clean_bodies().lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |held| held.len())),
            lock(braces_cache().lock().unwrap_or_else(|e| e.into_inner()).len()),
            lock(unterminated_cache().lock().unwrap_or_else(|e| e.into_inner()).len()),
            lock(piece_cache().lock().unwrap_or_else(|e| e.into_inner()).len()),
        ]
    }
    fn write_tokens(out: &mut Writer, tokens: &[(TokenKind, String)]) {
        out.usize(tokens.len());
        for (kind, text) in tokens {
            out.u8(token_kind_byte(*kind));
            out.str(text);
        }
    }
    fn read_tokens(input: &mut Reader<'_>) -> CodecResult<Vec<(TokenKind, String)>> {
        let count = input.count()?;
        let mut tokens = Vec::with_capacity(count);
        for _ in 0..count {
            tokens.push((token_kind(input.u8()?)?, input.str()?.to_owned()));
        }
        Ok(tokens)
    }
    /// The memos as they stand, for `identity`'s record (`None` when this process holds no clean set of that tree).
    pub(super) fn encode(identity: u128) -> Option<Vec<u8>> {
        Some(encode_memo(&snapshot(identity)?))
    }
    fn snapshot(identity: u128) -> Option<Memo> {
        let clean = {
            let held = clean_bodies().lock().unwrap_or_else(|e| e.into_inner());
            let held = held.as_ref()?;
            if held.identity != identity {
                return None;
            }
            let mut clean: Vec<_> = held.keys().collect();
            clean.sort_unstable();
            clean
        };
        let mut braces: Vec<_> =
            braces_cache().lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(k, v)| (*k, *v)).collect();
        braces.sort_unstable();
        let mut unterminated: Vec<_> =
            unterminated_cache().lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(k, v)| (*k, v.clone())).collect();
        unterminated.sort_unstable();
        let mut pieces: Vec<_> =
            piece_cache().lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(k, v)| (*k, v.clone())).collect();
        pieces.sort_unstable_by_key(|(digest, _)| *digest);
        Some(Memo { identity, clean, braces, unterminated, pieces })
    }
    pub(super) fn encode_memo(memo: &Memo) -> Vec<u8> {
        let mut out = Writer::default();
        out.bytes.extend_from_slice(b"dmbc-source-checks-v1\0");
        out.u128(memo.identity);
        out.usize(memo.clean.len());
        for (owner, digest) in &memo.clean {
            out.symbol(*owner);
            out.u128(*digest);
        }
        out.usize(memo.braces.len());
        for (digest, open) in &memo.braces {
            out.u128(*digest);
            out.bool(*open);
        }
        out.usize(memo.unterminated.len());
        for (digest, offsets) in &memo.unterminated {
            out.u128(*digest);
            out.usize(offsets.len());
            for &offset in offsets {
                out.usize(offset);
            }
        }
        out.usize(memo.pieces.len());
        for (digest, screen) in &memo.pieces {
            out.u128(*digest);
            out.bool(screen.candidate);
            write_tokens(&mut out, &screen.head);
            write_tokens(&mut out, &screen.tail);
        }
        out.bytes
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn a_stored_source_check_memo_round_trips_and_another_tree_is_not_seeded() {
            let memo = Memo {
                identity: 41,
                clean: vec![(SymbolId::of("/datum/a"), 7), (SymbolId::of("/obj"), u128::MAX)],
                braces: vec![(1, true), (2, false)],
                unterminated: vec![(3, vec![]), (4, vec![0, 17, 1 << 40])],
                pieces: vec![(
                    5,
                    PieceScreen {
                        candidate: true,
                        head: vec![(TokenKind::Number, "0".into()), (TokenKind::Operator, "%".into())],
                        tail: vec![(TokenKind::String, "\"x\"".into())],
                    },
                )],
            };
            let bytes = encode_memo(&memo);
            assert_eq!(decode(&bytes).unwrap(), memo);
            for length in 0..bytes.len() {
                assert!(decode(&bytes[..length]).is_err(), "a memo cut at {length} bytes decoded");
            }
            // A record of another tree seeds nothing.
            assert_eq!(seed(42, decode(&bytes).unwrap()), 0);
        }
    }
    pub(super) fn decode(bytes: &[u8]) -> CodecResult<Memo> {
        let mut input = Reader::new(bytes);
        if input.bytes_exact(b"dmbc-source-checks-v1\0".len())? != b"dmbc-source-checks-v1\0" {
            return Err(CodecError("not a stored source-check memo".into()));
        }
        let identity = input.u128()?;
        let count = input.count()?;
        let mut clean = Vec::with_capacity(count);
        for _ in 0..count {
            clean.push((input.symbol()?, input.u128()?));
        }
        let count = input.count()?;
        let mut braces = Vec::with_capacity(count);
        for _ in 0..count {
            braces.push((input.u128()?, input.bool()?));
        }
        let count = input.count()?;
        let mut unterminated = Vec::with_capacity(count);
        for _ in 0..count {
            let digest = input.u128()?;
            let offsets = input.count()?;
            let mut list = Vec::with_capacity(offsets);
            for _ in 0..offsets {
                list.push(input.usize()?);
            }
            unterminated.push((digest, list));
        }
        let count = input.count()?;
        let mut pieces = Vec::with_capacity(count);
        for _ in 0..count {
            let digest = input.u128()?;
            let candidate = input.bool()?;
            let head = read_tokens(&mut input)?;
            let tail = read_tokens(&mut input)?;
            pieces.push((digest, PieceScreen { candidate, head, tail }));
        }
        if !input.is_empty() {
            return Err(CodecError("trailing bytes after a stored source-check memo".into()));
        }
        Ok(Memo { identity, clean, braces, unterminated, pieces })
    }
    /// Install a stored memo of `identity` (a record of another tree is ignored). Returns the entries taken.
    pub(super) fn seed(identity: u128, memo: Memo) -> usize {
        if memo.identity != identity {
            return 0;
        }
        let taken = memo.clean.len() + memo.braces.len() + memo.unterminated.len() + memo.pieces.len();
        {
            let mut held = clean_bodies().lock().unwrap_or_else(|e| e.into_inner());
            let clean = match held.as_mut() {
                Some(clean) if clean.identity == identity => clean,
                _ => held.insert(CleanBodies::new(identity)),
            };
            for key in memo.clean {
                clean.insert(key, None);
            }
        }
        braces_cache().lock().unwrap_or_else(|e| e.into_inner()).extend(memo.braces);
        unterminated_cache().lock().unwrap_or_else(|e| e.into_inner()).extend(memo.unterminated);
        piece_cache().lock().unwrap_or_else(|e| e.into_inner()).extend(memo.pieces);
        taken
    }
}
