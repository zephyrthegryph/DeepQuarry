//! Declarations that expand to nothing in DM, read from source text.
//!
//! `CAPABILITIES(...)`, `STAT(...)`, `SOURCE_DEF(...)`, `READS_AS(...)`, `READS_FROM(...)` and the
//! rest are generator markers (`code/__defines/engine/markers.dm`): the compiler discards their
//! arguments, so the analysis engine reads them here, from comment-stripped text with balanced
//! parentheses (a marker may span lines). Everything is per file and parallel; the merged
//! [`Decls`] is memoized on the tree.
//!
//! Also collected here, because they too leave no AST: relation declarations
//! (`REL/OWN/...(/type, var)`), tracked-var declarations (`TRACKED/SETTER`),
//! `#define` names (for id resolution) and `PUBLISH_CHANGE(E, KEY)` producers.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::tree::{SourceFile, Tree};
use crate::{pat, pat_match};

/// Marker names the engine reads at the start of a statement.
pub const MARKERS: &[&str] = &[
    "CAPABILITIES",
    "CAPABILITIES_PART",
    "CAPABILITY_DEF",
    "CAPABILITY_TYPE",
    "cap_keys",
    "ACTION",
    "STAT",
    "UI_SCHEMA",
    "SYSTEM_ACCESSOR",
    "sparse",
    "STAGE_DEF",
    "STATE_GRAPH",
    "RESOURCE_DEF",
    "SOURCE_DEF",
    "READS_AS",
    "READ_LOOKUP",
    "READS_FROM",
    "STATIC_ENTRY",
    "PROC_SUMMARY",
];

/// Markers whose entries may follow as an indented block (doc/rewrite/final_api.html section 1).
pub const BLOCK_MARKERS: &[&str] = &["CAPABILITIES", "CAPABILITIES_PART", "CAPABILITY_DEF", "STATE_GRAPH"];

/// The marker the scan makes for an entry proc: a global `/proc/name(...)` whose first statement is `return list(...)` of declaration
/// entries (`op(`, `extend(`, `interface(`, ...). It is the plain-proc form of reuse (doc section 11): a CAPABILITIES block that names
/// `name()` gets those entries, so what reads a block (op keys, handlers, UI types, op order) reads the proc's entries the same way.
/// `args[0]` is the proc's name, the rest are the list's entries; `body` is the text inside `list(...)`.
pub const ENTRY_PROC: &str = "ENTRY_PROC";
/// A capability datum's `entries()` whose first statement is `return list(...)`: the entries a capability gives its holder. Only handler
/// discovery reads it (`sem::hooks`), so a `TYPE_PROC_REF(/holder, x)` a capability names is analyzed like one a CAPABILITIES block names.
pub const CAP_ENTRIES: &str = "CAP_ENTRIES";
/// Runtime observe calls carry the same typed requirement parts as declarations.
pub const RUNTIME_OBSERVE: &str = "RUNTIME_OBSERVE";

/// Calls that make a returned list a list of declaration entries.
const ENTRY_CALLS: &[&str] = &["op(", "extend(", "interface(", "ui_shape(", "on_notice(", "on_change(", "without(", "configure("];

/// The end offset (exclusive, trailing blanks trimmed) of the indented block that follows the marker whose `)` is at `close`,
/// or None when no indented line follows it (the legacy single-macro form, or a header with no entries).
pub fn block_extent(text: &str, close: usize) -> Option<usize> {
    let rest = &text[close + 1..];
    let eol = rest.find('\n').unwrap_or(rest.len());
    if !rest[..eol].trim().is_empty() {
        return None;
    }
    let mut pos = close + 1 + eol;
    let mut end: Option<usize> = None;
    while pos < text.len() {
        // `pos` is at a newline; the next line starts after it.
        let ls = pos + 1;
        if ls > text.len() {
            break;
        }
        let le = text[ls..].find('\n').map(|i| ls + i).unwrap_or(text.len());
        let line = &text[ls..le];
        if line.trim().is_empty() {
            pos = le;
            continue;
        }
        if !line.starts_with(|c: char| c.is_whitespace()) {
            break;
        }
        end = Some(ls + line.trim_end().len());
        pos = le;
    }
    end
}

/// The marker body of a block: `text[from..end]` with the header's `)` and each top-level entry-ending newline replaced by a comma
/// (same length, so offsets and lines are unchanged). The engine then reads one argument list in either form.
pub fn block_body(text: &str, from: usize, close: usize, end: usize) -> String {
    let b = text.as_bytes();
    let mut out: Vec<u8> = b[from..end].to_vec();
    out[close - from] = b',';
    let mut depth = 0i32;
    let mut in_str = false;
    let mut pending: Option<usize> = None; // the last depth-0 newline since the previous entry's text
    let mut seen_entry = false;
    let mut i = close + 1;
    while i < end {
        let c = b[i];
        if in_str {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if depth == 0 && !c.is_ascii_whitespace() {
            // An entry starts here: the newline before it ended the previous one.
            if let Some(nl) = pending.take() {
                if seen_entry {
                    out[nl - from] = b',';
                }
            }
            seen_entry = true;
        }
        match c {
            b'"' => in_str = true,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'\n' if depth == 0 => pending = Some(i),
            _ => {}
        }
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// The body of a `CAPABILITIES_PART(T, feature, entries...)` marker as a block body of T: the feature's text is blanked in the body (offsets and
/// lines stay) and left out of the arguments. Returns (body, feature, args); a header without a feature gives an empty feature (the generator
/// reports it).
pub fn part_marker(body: &str) -> (String, String, Vec<String>) {
    let args = split_args(body);
    let feature = args.get(1).cloned().unwrap_or_default();
    let mut text = body.to_string();
    if !feature.is_empty() {
        let from = body.find(args[0].as_str()).map(|p| p + args[0].len()).unwrap_or(0);
        if let Some(p) = body[from..].find(feature.as_str()) {
            let at = from + p;
            text.replace_range(at..at + feature.len(), &" ".repeat(feature.len()));
        }
    }
    let mut rest = split_args(&text);
    if rest.len() > 1 && rest[1].is_empty() {
        rest.remove(1);
    }
    (text, feature, rest)
}

/// One marker call: its name, raw argument text and top-level arguments, and where it starts.
#[derive(Clone, Debug)]
pub struct Marker {
    pub name: String,
    pub rel: String,
    /// 1-based line of the marker name.
    pub line: u32,
    /// Text between the outer parentheses, comments stripped.
    pub body: String,
    /// `body` split at top-level commas, trimmed.
    pub args: Vec<String>,
    /// For a `CAPABILITIES_PART(T, feature)` block: the feature name. The marker is named `CAPABILITIES` like a root, with `args[0]` the
    /// type and the entries after it (the feature is not an argument), so everything that reads a type's blocks reads a part as one more block.
    pub part: Option<String>,
    /// Absolute byte offset of `body` in the stripped file text (for line arithmetic).
    pub body_offset: usize,
    /// Line of each `\n` start inside the file, shared: `line_of(offset)` gives a 1-based line.
    pub line_starts: Arc<Vec<u32>>,
}

impl Marker {
    /// The 1-based file line of a byte offset into `body`.
    pub fn line_at(&self, body_off: usize) -> u32 {
        let abs = (self.body_offset + body_off) as u32;
        match self.line_starts.binary_search(&abs) {
            Ok(i) => i as u32 + 1,
            Err(i) => i as u32,
        }
    }
}

#[derive(Default)]
pub struct Decls {
    pub markers: Vec<Marker>,
    /// type path -> relation vars declared with REL/OWN/... (and `relations()` bodies).
    pub relations: HashMap<String, HashSet<String>>,
    /// type path -> tracked vars (TRACKED / SETTER).
    pub tracked: HashMap<String, HashSet<String>>,
    /// `tracked` without what `analyze gen auto_tracked` itself declares (`gens::auto_tracked::AUTO_REL`): the declarations a person wrote.
    /// The inference reads this, so the file it writes is never an input of the next run.
    pub tracked_explicit: HashMap<String, HashSet<String>>,
    /// Every `#define NAME` in the tree.
    pub defines: HashSet<String>,
    /// KEY text -> producer sites of `PUBLISH_CHANGE(E, KEY)`.
    pub publishers: BTreeMap<String, Vec<(String, u32)>>,
    /// String-literal key references in `extend/without/configure/perform_op/...` calls.
    pub key_refs: Vec<KeyRef>,
    /// `source = "text"` / `source = null` arguments of hold/grant/release calls.
    pub bad_sources: Vec<(String, u32, String)>,
    /// The ops a capability datum declares in its own `entries()` (type path, op name): a CAPABILITY_TYPE marker carries no entries.
    pub entry_ops: Vec<(String, String)>,
    /// A digest of everything above as read from the files (the cache key of results derived from it).
    pub key: u128,
    /// [`Decls::markers_key`], once asked.
    markers_digest: std::sync::OnceLock<u128>,
}

/// What a key literal names, by the call it sits in (doc/rewrite/final_api.html section 4,
/// "Three kinds of key").
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeyKind {
    Op,
    Capability,
}

#[derive(Clone, Debug)]
pub struct KeyRef {
    pub kind: KeyKind,
    pub key: String,
    /// The call it sits in.
    pub call: String,
    pub rel: String,
    pub line: u32,
}

/// Calls whose string-literal arguments are op keys, and those whose first literal is a capability key.
pub const OP_KEY_CALLS: &[&str] = &["extend", "without", "on_op", "shares_effects", "above", "perform_op", "e0_perform_op"];
pub const CAP_KEY_CALLS: &[&str] = &["configure"];
/// Calls whose `source =` argument must be a datum or SRC_*, never text or null.
pub const SOURCE_CALLS: &[&str] = &["hold", "hold_until", "hold_override", "grant", "release", "status_end"];

/// The position of each `#include`d file of `fluffstation.dme` (repo-relative, forward slashes). A file the dme does not include (generated
/// output) has no entry and sorts after every included file.
/// The files whose declarations (TRACKED, SETTER, CAPABILITIES, ...) the generators read: every code/ file, and every other file of the
/// model scope (maps/, interface/) that `fluffstation.dme` itself includes. A declaration a person wrote in maps/common/common_things.dm
/// is as real as one in code/, so the generators must not write it a second time (2026-12-09: a duplicate TRACKED(/obj/sc_away_spawner,
/// spawning) broke the compile once maps/ was in the tree); a file only a map's own `#include` under `#if` reaches
/// (maps/southern_cross/southern_cross_overrides.dm) is not in every build, and a block generated from it names procs the unit-test build
/// does not have.
pub fn decl_files(tree: &Tree) -> Vec<&SourceFile> {
    let included = dme_include_order(&tree.root);
    tree.select(&crate::tree::MODEL_DM).into_iter().filter(|f| f.rel.starts_with("code/") || included.contains_key(&f.rel)).collect()
}

pub fn dme_include_order(root: &std::path::Path) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    let Ok(text) = std::fs::read_to_string(root.join("fluffstation.dme")) else { return out };
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("#include") else { continue };
        let rest = rest.trim();
        let Some(path) = rest.strip_prefix('"').and_then(|r| r.split('"').next()) else { continue };
        let rel = path.replace('\\', "/");
        let n = out.len();
        out.entry(rel).or_insert(n);
    }
    out
}

impl Decls {
    /// A digest of the markers alone (name, file, line, text, arguments, part and the line of every line of the text), in order: the
    /// input of a generator that reads only markers. Unlike [`Decls::key`] it ignores the key literals, defines and publishers a body
    /// edit can move.
    pub fn markers_key(&self) -> u128 {
        *self.markers_digest.get_or_init(|| {
            let mut h = blake3::Hasher::new();
            for m in &self.markers {
                for part in [m.name.as_str(), m.rel.as_str(), m.body.as_str(), m.part.as_deref().unwrap_or("\u{1}")] {
                    h.update(part.as_bytes());
                    h.update(&[0xff]);
                }
                h.update(&m.line.to_le_bytes());
                for a in &m.args {
                    h.update(a.as_bytes());
                    h.update(&[0xfe]);
                }
                h.update(&m.line_at(0).to_le_bytes());
                for (i, _) in m.body.match_indices('\n') {
                    h.update(&m.line_at(i + 1).to_le_bytes());
                }
                h.update(b"\n");
            }
            u128::from_le_bytes(h.finalize().as_bytes()[..16].try_into().unwrap())
        })
    }

    pub fn get(tree: &Tree) -> Arc<Decls> {
        tree.memo("sem/decls", || {
            let t_decls = std::time::Instant::now();
            let files = decl_files(tree);
            // Per file, cached on disk by content: a one-file edit rescans one file.
            let stored: Vec<Stored> = crate::incr::facts("sem-decls-2", &files, |f| Stored::from(scan_file(f)));
            let default = Stored::default();
            let nonempty: Vec<(&str, &Stored)> = files.iter().zip(stored.iter()).filter(|(_, s)| **s != default).map(|(f, s)| (f.rel.as_str(), s)).collect();
            // Generated declarations follow `fluffstation.dme` include order, not file path: moving a file leaves the include in its
            // place, so it must not move the types and procs generated from its markers (typesof() and proc-table order follow them).
            let include_order = dme_include_order(&tree.root);
            let key = crate::incr::mix(&[crate::incr::ctx_key(&nonempty), crate::incr::ctx_key(&include_order.iter().collect::<std::collections::BTreeMap<_, _>>())]);
            let parts: Vec<FileDecls> = stored.into_iter().map(FileDecls::from).collect();
            let mut d = Decls { key, ..Decls::default() };
            for (f, p) in files.iter().zip(parts) {
                d.markers.extend(p.markers);
                for (t, v) in p.relations {
                    d.relations.entry(t).or_default().insert(v);
                }
                for (t, v) in p.tracked {
                    if f.rel != crate::gens::auto_tracked::AUTO_REL {
                        d.tracked_explicit.entry(t.clone()).or_default().insert(v.clone());
                    }
                    d.tracked.entry(t).or_default().insert(v);
                }
                d.defines.extend(p.defines);
                d.key_refs.extend(p.key_refs);
                d.bad_sources.extend(p.bad_sources);
                d.entry_ops.extend(p.entry_ops);
                for (k, s) in p.publishers {
                    d.publishers.entry(k).or_default().push(s);
                }
            }
            let at = |rel: &str| include_order.get(rel).copied().unwrap_or(usize::MAX);
            d.markers.sort_by(|a, b| (at(&a.rel), a.rel.as_str(), a.line).cmp(&(at(&b.rel), b.rel.as_str(), b.line)));
            // The relation entries of CAPABILITIES(T, ...) blocks (E1's declaration forms) declare their vars relations of T; link(/A::a, /B::b)
            // declares `a` on /A and `b` on /B.
            let own = regex::Regex::new(r"\b(?:owns_one|owns_many|ref_one|ref_many|hud_element|profile)\(\s*nameof\((\w+)\)").expect("relation entry pattern");
            let link = regex::Regex::new(r"\blinks?\(\s*(/[\w/]+)::(\w+)\s*,\s*(/[\w/]+)::(\w+)").expect("link entry pattern");
            let mut found: Vec<(String, String)> = Vec::new();
            for m in d.markers.iter().filter(|m| m.name == "CAPABILITIES") {
                if let Some(ty) = m.args.first() {
                    for c in own.captures_iter(&m.body) {
                        found.push((ty.clone(), c[1].to_string()));
                    }
                }
                for c in link.captures_iter(&m.body) {
                    found.push((c[1].to_string(), c[2].to_string()));
                    found.push((c[3].to_string(), c[4].to_string()));
                }
            }
            for (t, v) in found {
                d.relations.entry(t).or_default().insert(v);
            }
            if hostio::var("ANALYZE_TRACE").is_ok() {
                eprintln!("analyze: Decls built in {:.0?} ({} markers, {} defines)", t_decls.elapsed(), d.markers.len(), d.defines.len());
            }
            d
        })
    }

    pub fn markers_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Marker> + 'a {
        self.markers.iter().filter(move |m| m.name == name)
    }

    pub fn is_relation(&self, ty: &str, var: &str) -> bool {
        self.relations.get(ty).map(|s| s.contains(var)).unwrap_or(false)
    }
}

/// The on-disk form of a [`FileDecls`] (a marker's shared line table is stored once per file).
#[derive(Clone, serde::Serialize, serde::Deserialize, Default, PartialEq)]
struct Stored {
    key_refs: Vec<(u8, String, String, String, u32)>,
    bad_sources: Vec<(String, u32, String)>,
    /// (name, rel, line, body, args, body_offset)
    markers: Vec<(String, String, u32, String, Vec<String>, usize, Option<String>)>,
    line_starts: Vec<u32>,
    relations: Vec<(String, String)>,
    tracked: Vec<(String, String)>,
    defines: Vec<String>,
    publishers: Vec<(String, (String, u32))>,
    entry_ops: Vec<(String, String)>,
}

impl From<FileDecls> for Stored {
    fn from(f: FileDecls) -> Stored {
        let line_starts = f.markers.first().map(|m| m.line_starts.as_ref().clone()).unwrap_or_default();
        Stored {
            key_refs: f.key_refs.into_iter().map(|k| (matches!(k.kind, KeyKind::Capability) as u8, k.key, k.call, k.rel, k.line)).collect(),
            bad_sources: f.bad_sources,
            markers: f.markers.into_iter().map(|m| (m.name, m.rel, m.line, m.body, m.args, m.body_offset, m.part)).collect(),
            line_starts,
            relations: f.relations,
            tracked: f.tracked,
            defines: f.defines,
            publishers: f.publishers,
            entry_ops: f.entry_ops,
        }
    }
}

impl From<Stored> for FileDecls {
    fn from(s: Stored) -> FileDecls {
        let starts = Arc::new(s.line_starts);
        FileDecls {
            key_refs: s.key_refs.into_iter().map(|(k, key, call, rel, line)| KeyRef { kind: if k == 1 { KeyKind::Capability } else { KeyKind::Op }, key, call, rel, line }).collect(),
            bad_sources: s.bad_sources,
            markers: s.markers.into_iter().map(|(name, rel, line, body, args, body_offset, part)| Marker { name, rel, line, body, args, part, body_offset, line_starts: starts.clone() }).collect(),
            relations: s.relations,
            tracked: s.tracked,
            defines: s.defines,
            publishers: s.publishers,
            entry_ops: s.entry_ops,
        }
    }
}

struct FileDecls {
    key_refs: Vec<KeyRef>,
    bad_sources: Vec<(String, u32, String)>,
    markers: Vec<Marker>,
    relations: Vec<(String, String)>,
    tracked: Vec<(String, String)>,
    defines: Vec<String>,
    publishers: Vec<(String, (String, u32))>,
    entry_ops: Vec<(String, String)>,
}

/// `text` with comments blanked (same length, newlines kept); strings are kept intact.
pub fn strip_comments_keep_strings(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = b.to_vec();
    let mut i = 0;
    let n = b.len();
    while i < n {
        match b[i] {
            b'"' => {
                // A string: skip to the closing quote ("\\" escapes; `[ ]` interpolation is left alone).
                i += 1;
                while i < n && b[i] != b'"' && b[i] != b'\n' {
                    if b[i] == b'\\' && i + 1 < n {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
            }
            b'\'' => {
                i += 1;
                while i < n && b[i] != b'\'' && b[i] != b'\n' {
                    i += 1;
                }
                i += 1;
            }
            b'/' if i + 1 < n && b[i + 1] == b'/' => {
                while i < n && b[i] != b'\n' {
                    out[i] = b' ';
                    i += 1;
                }
            }
            b'/' if i + 1 < n && b[i + 1] == b'*' => {
                let mut depth = 0;
                while i < n {
                    if i + 1 < n && b[i] == b'/' && b[i + 1] == b'*' {
                        depth += 1;
                        out[i] = b' ';
                        out[i + 1] = b' ';
                        i += 2;
                    } else if i + 1 < n && b[i] == b'*' && b[i + 1] == b'/' {
                        depth -= 1;
                        out[i] = b' ';
                        out[i + 1] = b' ';
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        if b[i] != b'\n' {
                            out[i] = b' ';
                        }
                        i += 1;
                    }
                }
            }
            _ => i += 1,
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// The ops a `stages(VAR, stage_step(from, to, parts..., key = "k"), ...)` call's arguments stand for (code/library/structures/stages.dm), as
/// `op(...)` argument lists: `"key", when(req_stage(VAR, from)), sets(VAR, to), parts...`. The key is `k`, else `<var>_<from>_<to>` with the var
/// the `nameof(...)` of VAR. Readers of op declarations (the op keys, op_order) treat a stages() call as these ops.
pub fn stages_op_args(stages_args: &str) -> Vec<String> {
    let args = split_args(stages_args);
    let Some(var) = args.first() else { return Vec::new() };
    let var = var.trim();
    let var_name = var.strip_prefix("nameof(").and_then(|v| v.strip_suffix(')')).unwrap_or(var).trim().trim_matches('"');
    let var_name = var_name.rsplit(|c| c == ':' || c == '.' || c == '/').next().unwrap_or(var_name).to_string();
    let mut out = Vec::new();
    for step in &args[1..] {
        let step = step.trim();
        let Some(inner) = step.strip_prefix("stage_step(").and_then(|s| s.strip_suffix(')')) else { continue };
        let parts = split_args(inner);
        if parts.len() < 2 {
            continue;
        }
        let (from, to) = (parts[0].trim(), parts[1].trim());
        let mut key = format!("\"{}_{}_{}\"", var_name, from.trim_matches('"'), to.trim_matches('"'));
        let mut rest = Vec::new();
        for p in &parts[2..] {
            let p = p.trim();
            match p.split_once('=') {
                Some((name, value)) if name.trim() == "key" && !p.contains('(') => key = value.trim().to_string(),
                _ => rest.push(p.to_string()),
            }
        }
        let mut op = vec![key, format!("when(req_stage({}, {}))", var, from), format!("sets({}, {})", var, to)];
        op.extend(rest);
        out.push(op.join(", "));
    }
    out
}

/// Splits `s` at top-level commas (not inside (), [], {} or strings), trimming each piece.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut in_str = false;
    let mut prev = '\0';
    for c in s.chars() {
        if in_str {
            cur.push(c);
            if c == '"' && prev != '\\' {
                in_str = false;
            }
            prev = c;
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                cur.push(c);
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(c);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                cur.push(c);
            }
            ',' if depth == 0 => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
        prev = c;
    }
    let last = cur.trim().to_string();
    if !last.is_empty() || !out.is_empty() {
        out.push(last);
    }
    out
}

/// Index of the `)` matching the `(` at `open` in `s`, or None.
pub fn matching_paren(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut i = open;
    while i < b.len() {
        let c = b[i];
        if in_str {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                in_str = false;
            }
        } else {
            match c {
                b'"' => in_str = true,
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// The ENTRY_PROC marker of a global proc whose first statement (`t`, on `line`) is `return list(...)` holding declaration entries.
#[allow(clippy::too_many_arguments)]
fn entry_proc(stripped: &str, starts: &Arc<Vec<u32>>, ln0: usize, line: &str, t: &str, name: String, head_line: u32, rel: &str, out: &mut Vec<Marker>) {
    let Some(rest) = t.strip_prefix("return") else { return };
    let rest = rest.trim_start();
    let Some(after) = rest.strip_prefix("list") else { return };
    if !after.trim_start().starts_with('(') {
        return;
    }
    let open = starts[ln0] as usize + (line.len() - rest.len()) + rest.find('(').unwrap();
    let Some(close) = matching_paren(stripped, open) else { return };
    let body = stripped[open + 1..close].to_string();
    if !ENTRY_CALLS.iter().any(|c| body.contains(c)) {
        return;
    }
    let mut args = vec![name];
    args.extend(split_args(&body));
    out.push(Marker { name: ENTRY_PROC.to_string(), rel: rel.to_string(), line: head_line, args, part: None, body, body_offset: open + 1, line_starts: starts.clone() });
}

/// The CAP_ENTRIES marker of a capability datum's `entries()` whose first statement is `return list(...)`.
#[allow(clippy::too_many_arguments)]
fn cap_entries(stripped: &str, starts: &Arc<Vec<u32>>, ln0: usize, line: &str, t: &str, ty: String, head_line: u32, rel: &str, out: &mut Vec<Marker>) {
    let Some(rest) = t.strip_prefix("return") else { return };
    let rest = rest.trim_start();
    let Some(after) = rest.strip_prefix("list") else { return };
    if !after.trim_start().starts_with('(') {
        return;
    }
    let open = starts[ln0] as usize + (line.len() - rest.len()) + rest.find('(').unwrap();
    let Some(close) = matching_paren(stripped, open) else { return };
    let body = stripped[open + 1..close].to_string();
    let mut args = vec![ty];
    args.extend(split_args(&body));
    out.push(Marker { name: CAP_ENTRIES.to_string(), rel: rel.to_string(), line: head_line, args, part: None, body, body_offset: open + 1, line_starts: starts.clone() });
}

fn scan_file(f: &SourceFile) -> FileDecls {
    let text = f.text();
    let stripped = strip_comments_keep_strings(text);
    let mut starts: Vec<u32> = vec![0];
    for (i, b) in stripped.bytes().enumerate() {
        if b == b'\n' {
            starts.push((i + 1) as u32);
        }
    }
    let starts = Arc::new(starts);
    let mut fd = FileDecls { key_refs: Vec::new(), bad_sources: Vec::new(), markers: Vec::new(), relations: Vec::new(), tracked: Vec::new(), defines: Vec::new(), publishers: Vec::new(), entry_ops: Vec::new() };
    // The datum whose `entries()` body the scan is inside (the proc is declared at column 0 as `/datum/x/entries()`).
    let mut entries_of: Option<String> = None;
    // A global proc (name, header line) whose first statement has not been seen yet: an entry proc when it is `return list(entries)`.
    let mut proc_head: Option<(String, u32)> = None;
    // A capability datum's entries() (type, header line) whose first statement has not been seen yet.
    let mut cap_head: Option<(String, u32)> = None;
    for (ln0, line) in stripped.split('\n').enumerate() {
        let ln = ln0 as u32 + 1;
        let t = line.trim_start();
        if !line.is_empty() && !line.starts_with(|c: char| c.is_whitespace()) {
            // Return annotations do not change the entry list. Match the
            // outer ')' so defaults with nested calls are supported as well.
            proc_head = pat_match!(r"^/proc/(\w+)\(").captures(line).and_then(|m| {
                let close = matching_paren(line, line.find('(')?)?;
                let tail = line[close + 1..].trim();
                (tail.is_empty() || tail == "as /list" || tail == "as list").then(|| (m.s(1).to_string(), ln))
            });
            cap_head = pat_match!(r"^(/datum/capability/[\w/]+?)/(?:proc/)?entries\(\)(?:\s+as\s+/?list)?\s*$").captures(line).map(|m| (m.s(1).to_string(), ln));
        } else if !t.is_empty() && !t.starts_with('#') {
            if let Some((name, head_line)) = proc_head.take() {
                entry_proc(&stripped, &starts, ln0, line, t, name, head_line, &f.rel, &mut fd.markers);
            }
            if let Some((ty, head_line)) = cap_head.take() {
                cap_entries(&stripped, &starts, ln0, line, t, ty, head_line, &f.rel, &mut fd.markers);
            }
        }
        if !line.is_empty() && !line.starts_with(|c: char| c.is_whitespace()) {
            entries_of = pat_match!(r"^(/datum/[\w/]+)/entries\(\)").captures(line).map(|m| m.s(1).to_string());
        } else if let Some(ty) = &entries_of {
            for m in pat!(r#"(?<![\w./])op\(\s*"([^"]+)""#).captures_iter(line) {
                fd.entry_ops.push((ty.clone(), m.s(1).to_string()));
            }
        }
        if let Some(rest) = t.strip_prefix('#') {
            if let Some(m) = pat_match!(r"\s*define\s+(\w+)").captures(rest) {
                fd.defines.push(m.s(1).to_string());
            }
            continue;
        }
        if t.is_empty() {
            continue;
        }
        // Marker at statement start.
        let name_end = t.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(t.len());
        let name = &t[..name_end];
        if MARKERS.contains(&name) && t[name_end..].trim_start().starts_with('(') {
            let line_off = starts[ln0] as usize;
            let col = line.len() - t.len() + name_end;
            let open = line_off + col + t[name_end..].find('(').unwrap();
            if let Some(close) = matching_paren(&stripped, open) {
                // Block form (`CAPABILITIES(T)` followed by indented entry statements): the body is the header's arguments and
                // the entries, joined with commas in place of the entry-ending newlines, so every byte keeps its offset.
                let at_col0 = line.len() == t.len();
                let block_end = if at_col0 && BLOCK_MARKERS.contains(&name) { block_extent(&stripped, close) } else { None };
                let body = match block_end {
                    Some(end) => block_body(&stripped, open + 1, close, end),
                    None => stripped[open + 1..close].to_string(),
                };
                // CAPABILITIES_PART(T, feature): a part of T's block, read as a CAPABILITIES block of T that carries its feature name.
                let (name, body, part, args) = if name == "CAPABILITIES_PART" {
                    let (body, part, args) = part_marker(&body);
                    ("CAPABILITIES", body, Some(part), args)
                } else {
                    let args = split_args(&body);
                    (name, body, None, args)
                };
                fd.markers.push(Marker {
                    name: name.to_string(),
                    rel: f.rel.clone(),
                    line: ln,
                    args,
                    part,
                    body,
                    body_offset: open + 1,
                    line_starts: starts.clone(),
                });
            }
        }
        if let Some(m) = pat_match!(r"(?:TRACKED|TRACKED_DATA|TRACKED_STATE|TRACKED_CHECKED|SETTER)(?:_TYPED)?\(\s*(/[\w/]+)\s*,\s*(\w+)").captures(t) {
            fd.tracked.push((m.s(1).to_string(), m.s(2).to_string()));
        }
        if let Some(m) = pat_match!(r"(?:OWN|OWN_POLICY|OWN_IF|REL|REL_LIST|REL_PAIR|REL_PAIR_LIST|REL_SET|REL_KEYED|REL_KEYED_LIST)\(\s*(/[\w/]+)\s*,\s*(\w+)").captures(t) {
            fd.relations.push((m.s(1).to_string(), m.s(2).to_string()));
        }
        if t.contains("PUBLISH_CHANGE(") {
            for m in pat!(r"PUBLISH_CHANGE\(\s*[^,()]+,\s*([\w#]+)\s*\)").captures_iter(t) {
                fd.publishers.push((m.s(1).trim_start_matches('#').to_string(), (f.rel.clone(), ln)));
            }
        }
    }
    scan_runtime_observers(f, &stripped, &starts, &mut fd);
    scan_calls(f, &stripped, &starts, &mut fd);
    fd
}

/// Records runtime observation parts without guessing the listener's type. Typed proc
/// references in those parts are genuine callback roots for generated read metadata.
fn scan_runtime_observers(f: &SourceFile, text: &str, starts: &Arc<Vec<u32>>, fd: &mut FileDecls) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' { i += 2; continue; }
                if bytes[i] == b'"' { i += 1; break; }
                i += 1;
            }
            continue;
        }
        let start = i;
        if !bytes[i].is_ascii_alphabetic() && bytes[i] != b'_' { i += 1; continue; }
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') { i += 1; }
        if &text[start..i] != "observe" || (start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || matches!(bytes[start - 1], b'_' | b'.' | b'/' | b':'))) { continue; }
        let mut open = i;
        while open < bytes.len() && bytes[open].is_ascii_whitespace() { open += 1; }
        if bytes.get(open) != Some(&b'(') { continue; }
        let Some(close) = matching_paren(text, open) else { continue };
        let body = text[open + 1..close].to_string();
        let args = split_args(&body);
        if args.len() < 4 { continue; }
        let line = match starts.binary_search(&(start as u32)) { Ok(n) => n as u32 + 1, Err(n) => n as u32 };
        fd.markers.push(Marker { name: RUNTIME_OBSERVE.to_string(), rel: f.rel.clone(), line,
            args, part: None, body, body_offset: open + 1, line_starts: starts.clone() });
    }
}

/// Finds `name(...)` calls of the key/source families in comment-stripped text.
fn scan_calls(f: &SourceFile, stripped: &str, starts: &[u32], fd: &mut FileDecls) {
    static RE: std::sync::LazyLock<crate::pat::Pat> =
        std::sync::LazyLock::new(|| crate::pat::Pat::new(r"(?<![\w./])(extend|without|on_op|shares_effects|above|perform_op|e0_perform_op|configure|hold|hold_until|hold_override|grant|release|status_end)\s*\("));
    let line_of = |off: usize| -> u32 {
        match starts.binary_search(&(off as u32)) {
            Ok(i) => i as u32 + 1,
            Err(i) => i as u32,
        }
    };
    for m in RE.captures_iter(stripped) {
        let name = m.s(1);
        let open = m.end(0) - 1;
        let Some(close) = matching_paren(stripped, open) else { continue };
        let body = &stripped[open + 1..close];
        let line = line_of(m.start(1));
        let args = split_args(body);
        if OP_KEY_CALLS.contains(&name) {
            for a in &args {
                if let Some(s) = a.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                    // `[x]` interpolation makes it a runtime value, not a key.
                    if !s.is_empty() && !s.contains('[') && !s.contains(' ') {
                        fd.key_refs.push(KeyRef { kind: KeyKind::Op, key: s.to_string(), call: name.to_string(), rel: f.rel.clone(), line });
                    }
                }
            }
        }
        if CAP_KEY_CALLS.contains(&name) {
            if let Some(s) = args.first().and_then(|a| a.strip_prefix('"')).and_then(|s| s.strip_suffix('"')) {
                if !s.is_empty() && !s.contains('[') {
                    fd.key_refs.push(KeyRef { kind: KeyKind::Capability, key: s.to_string(), call: name.to_string(), rel: f.rel.clone(), line });
                }
            }
        }
        if SOURCE_CALLS.contains(&name) {
            for a in &args {
                let compact = a.replace(' ', "");
                if let Some(v) = compact.strip_prefix("source=") {
                    if v == "null" || v.starts_with('"') {
                        fd.bad_sources.push((f.rel.clone(), line, v.to_string()));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_desugar_to_ops() {
        let ops = stages_op_args("nameof(state), stage_step(0, 1, tool(TOOL_WRENCH), wait(0)), stage_step(1, 0, tool(TOOL_WRENCH), key = \"unanchor\")");
        assert_eq!(ops.len(), 2);
        assert_eq!(ops[0], "\"state_0_1\", when(req_stage(nameof(state), 0)), sets(nameof(state), 1), tool(TOOL_WRENCH), wait(0)");
        assert_eq!(ops[1], "\"unanchor\", when(req_stage(nameof(state), 1)), sets(nameof(state), 0), tool(TOOL_WRENCH)");
    }

    /// A TRACKED written by hand in a maps/ file the .dme includes counts as explicit: the generators (auto_tracked) must not declare
    /// the var a second time (2026-12-09: auto_tracked.dm wrote TRACKED(/obj/sc_away_spawner, spawning) beside
    /// maps/common/common_things.dm's, a duplicate set_spawning, once maps/ was always in the tree).
    #[test]
    fn a_tracked_declaration_in_maps_is_explicit() {
        let mut tree = Tree::from_files(vec![
            SourceFile::from_text("code/a.dm", "TRACKED(/obj/a, x)\n"),
            SourceFile::from_text("maps/common/m.dm", "/obj/m\n\tvar/spawning = FALSE\nTRACKED(/obj/m, spawning)\n"),
            SourceFile::from_text("maps/station/only_under_if.dm", "/obj/s\n\tvar/y = 1\nTRACKED(/obj/s, y)\n"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("fluffstation.dme"), "#include \"code\\a.dm\"\n#include \"maps\\common\\m.dm\"\n").unwrap();
        tree.root = dir.path().to_path_buf();
        let d = Decls::get(&tree);
        assert!(d.tracked_explicit.get("/obj/m").is_some_and(|v| v.contains("spawning")), "maps/ TRACKED missing: {:?}", d.tracked_explicit);
        assert!(d.tracked_explicit.get("/obj/a").is_some_and(|v| v.contains("x")));
        assert!(!d.tracked_explicit.contains_key("/obj/s"), "a maps/ file the .dme does not include is not read: {:?}", d.tracked_explicit);
    }

    #[test]
    fn splits_top_level_commas_only() {
        assert_eq!(split_args("a, f(b, c), \"x,y\", [1,2]"), vec!["a", "f(b, c)", "\"x,y\"", "[1,2]"]);
    }

    #[test]
    fn strips_comments_but_keeps_strings_and_newlines() {
        let s = strip_comments_keep_strings("a // x\nb \"//keep\" /* c\n d */ e\n");
        assert_eq!(s.matches('\n').count(), 3);
        assert!(s.contains("\"//keep\""));
        assert!(!s.contains(" x"));
    }

    #[test]
    fn a_marker_can_span_lines() {
        let f = SourceFile::from_text("code/a.dm", "STAT(/obj, foo,\n\tALL,\n\tbase = 1)\n");
        let d = scan_file(&f);
        assert_eq!(d.markers.len(), 1);
        assert_eq!(d.markers[0].args, vec!["/obj", "foo", "ALL", "base = 1"]);
        assert_eq!(d.markers[0].line, 1);
    }

    #[test]
    fn typed_entry_procs_are_still_declarations() {
        let f = SourceFile::from_text("code/a.dm", "/proc/doors(opts = list()) as /list\n\treturn list(op(\"door\"))\n");
        let scan = scan_file(&f);
        assert!(scan.markers.iter().any(|m| m.name == ENTRY_PROC && m.args[0] == "doors"));
    }

    #[test]
    fn a_global_proc_returning_entries_is_an_entry_proc() {
        let f = SourceFile::from_text(
            "code/a.dm",
            "/proc/door_controls()\n\t// the buttons\n\treturn list(op(\"bolt\", ui_act()),\n\t\textend(\"open\", needs(x())))\n/proc/parts()\n\treturn list(tool(TOOL_CROWBAR))\n/proc/later()\n\tvar/x = 1\n\treturn list(op(\"y\"))\n",
        );
        let d = scan_file(&f);
        let procs: Vec<&Marker> = d.markers.iter().filter(|m| m.name == ENTRY_PROC).collect();
        assert_eq!(procs.len(), 1, "only a first-statement list of entries: {:?}", procs.iter().map(|m| &m.args).collect::<Vec<_>>());
        assert_eq!(procs[0].args, vec!["door_controls", "op(\"bolt\", ui_act())", "extend(\"open\", needs(x()))"]);
        assert_eq!(procs[0].line, 1);
        assert_eq!(procs[0].line_at(procs[0].body.find("extend").unwrap()), 4);
    }
}

#[cfg(test)]
mod block_tests {
    use super::*;

    fn legacy_text() -> String {
        let bs = char::from(92u8);
        format!("CAPABILITIES(/obj/thing, {bs}\n\ta(1, 2), {bs}\n\tb(\"x,y\",\n\t\tc()))\n/obj/thing/proc/x()\n\treturn 1\n")
    }

    #[test]
    fn a_block_marker_reads_like_the_legacy_list() {
        let legacy = SourceFile::from_text("code/a.dm", &legacy_text());
        let block = SourceFile::from_text("code/a.dm", "CAPABILITIES(/obj/thing)\n\ta(1, 2)\n\tb(\"x,y\",\n\t\tc())\n\n/obj/thing/proc/x()\n\treturn 1\n");
        let (l, b) = (scan_file(&legacy), scan_file(&block));
        assert_eq!(l.markers.len(), 1);
        assert_eq!(b.markers.len(), 1);
        assert_eq!(b.markers[0].line, 1);
        let strip = |a: &[String]| -> Vec<String> { a.iter().map(|s| s.trim_start_matches(|c: char| c == char::from(92u8) || c.is_whitespace()).to_string()).collect() };
        assert_eq!(strip(&l.markers[0].args), strip(&b.markers[0].args));
        assert_eq!(b.markers[0].args.len(), 3, "{:?}", b.markers[0].args);
        // Offsets still map to the real lines: the third entry starts on line 3.
        let body = &b.markers[0].body;
        let off = body.find("b(").unwrap();
        assert_eq!(b.markers[0].line_at(off), 3);
    }

    #[test]
    fn no_indented_line_is_no_block() {
        let f = SourceFile::from_text("code/a.dm", "CAPABILITY_DEF(x, CAP_X, key = NONE)\n\n/datum/capability/def/x/entries()\n\treturn list()\n");
        let d = scan_file(&f);
        // The CAPABILITY_DEF line keeps its own three arguments (no block swallows the lines below it); the second marker is the
        // CAP_ENTRIES one the capability's `entries()` body (`return list()`) reads as.
        assert_eq!(d.markers.len(), 2);
        assert_eq!(d.markers[0].args, vec!["x", "CAP_X", "key = NONE"]);
        assert_eq!(d.markers[1].name, CAP_ENTRIES);
    }

    #[test]
    fn a_block_ends_at_the_next_column_zero_line() {
        let f = SourceFile::from_text("code/a.dm", "STATE_GRAPH(GRAPH_X)\n\tstart(STAGE_A)\n\n\tstage(STAGE_B, then(PROC_REF(y)))\n/obj/thing/proc/x()\n\treturn 1\n");
        let d = scan_file(&f);
        assert_eq!(d.markers[0].args, vec!["GRAPH_X", "start(STAGE_A)", "stage(STAGE_B, then(PROC_REF(y)))"]);
    }
}

#[cfg(test)]
mod include_order_tests {
    use super::dme_include_order;

    /// The generated declarations follow the dme, so a file moved to a path that sorts elsewhere keeps its position.
    #[test]
    fn include_order_is_the_dme_line_order_not_the_path_order() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("fluffstation.dme"),
            r#"// comment
#include "code\zeta\late.dm"
#include "code\alpha\early.dm"
#include "code\alpha\early.dm"
#define X 1
"#,
        )
        .unwrap();
        let order = dme_include_order(dir.path());
        assert_eq!(order.get("code/zeta/late.dm"), Some(&0));
        assert_eq!(order.get("code/alpha/early.dm"), Some(&1));
        assert_eq!(order.len(), 2);
        assert_eq!(dme_include_order(&dir.path().join("missing")).len(), 0);
    }
}
