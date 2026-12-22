//! `analyze gen declare_ids` and `analyze gen declare` (E1, declarations): what the DM compiler cannot do with a marker.
//!
//! Every declaration marker (`CAPABILITIES`, `CAPABILITY_TYPE`, `CAPABILITY_DEF`, `cap_keys`, `STAGE_DEF`, `SOURCE_DEF`,
//! `STATE_GRAPH`, `STAT`) expands to nothing in DM, so an author gives it no id and no constructor of its own (a marker that spans lines
//! ends each line but the last with DM's backslash, which the generator drops). These two generators read the markers from source and
//! write the DM the engine runs:
//!
//! * `declare_ids` -> `code/engine/_generated/ids.dm`: the ids a marker declares (`STAT_X`, `CAP_X`, `SRC_X`, `STAGE_G_N`, `GRAPH_X`) and
//!   the capability-state ids `cap_keys` declares (`COVER_OPEN`). An id that a hand-written `#define` already gives is left alone. The file
//!   is included early in `fluffstation.dme`, before anything that uses an id.
//! * `declare` -> `code/engine/_generated/declare.dm`: the constructor of each capability (`name(params)`, with the params the marker lists,
//!   so DM checks a call's named arguments), the capability datum's param vars with their defaults, the registration rows the engine reads
//!   at boot (capabilities, state keys, stages, sources, state graphs), the `accessor(holder)` of each state key, and each type's
//!   `declared_entries()`: the entries of its `CAPABILITIES(T, ...)` list, copied as written. The proc is defined on `T`, so `nameof(var)`
//!   and `PROC_REF(x)` resolve against the type, and each entry carries its own line for the explain tools.
//!
//! The entry text is copied except for these rewrites (E4 adds `on_change(nameof(a.b), ...)`, whose path becomes text): `link(A::a, B::b)` (DM's `link` is a keyword) becomes `entry_link("A::a", "B::b")`,
//! and `configure(CAP_X, "selector", param = value)` becomes `configure(<constructor of CAP_X>("selector", param = value))`.

use std::collections::{BTreeMap, BTreeSet};

use crate::sem::decls::{matching_paren, split_args, Marker};
use crate::sem::gen::{GenCx, GenOut, Generator};

/// Generated capability ids start here, above the ids a hand-written define gives and below the tag ids.
const CAP_BASE: u32 = 300;
/// Stat ids start here: far above any number a contribution's constant value will be.
const STAT_BASE: u32 = 100_000;

fn up(s: &str) -> String {
    s.to_uppercase()
}

/// `name = value` at the top level of an argument (an identifier, then `=` that is not `==`).
fn split_opt(arg: &str) -> Option<(String, String)> {
    let b = arg.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    let rest = arg[i..].trim_start();
    let rest = rest.strip_prefix('=')?;
    if rest.starts_with('=') {
        return None;
    }
    Some((arg[..i].to_string(), rest.trim().to_string()))
}

/// Collapses a multi-line expression onto one line (comments are already blanked in marker text).
fn one_line(s: &str) -> String {
    // A marker the preprocessor sees continues its lines with a trailing backslash: that is not part of the expression.
    s.replace("\\\r\n", " ").replace("\\\n", " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The ids a `#define` outside the generated file already gives.
fn defined_elsewhere(cx: &GenCx, out_rel: &str) -> BTreeSet<String> {
    // Per file, cached by content: an edit reads one file.
    let files = cx.tree.select(&crate::tree::CODE_DM);
    let per: Vec<Vec<String>> = crate::incr::facts("gen-defines-per-file", &files, |f| {
        let text = f.text();
        let mut names = Vec::new();
        if !text.contains("#define") {
            return names;
        }
        for line in text.lines() {
            let t = line.trim_start();
            if let Some(rest) = t.strip_prefix('#') {
                let rest = rest.trim_start();
                if let Some(rest) = rest.strip_prefix("define") {
                    let name: String = rest.trim_start().chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    if !name.is_empty() {
                        names.push(name);
                    }
                }
            }
        }
        names
    });
    let mut set = BTreeSet::new();
    for (f, names) in files.iter().zip(per) {
        if f.rel != out_rel {
            set.extend(names);
        }
    }
    set
}

struct Cap {
    name: String,
    id: String,
    ty: String,
    key: Option<String>,
    stacks: Option<String>,
    params: Vec<(String, Option<String>)>,
    /// prefix = "name": the op key prefix, when it is not the constructor's name (a library constructor that cannot take the final name yet).
    prefix: Option<String>,
    rel: String,
    line: u32,
    is_def: bool,
    options: BTreeMap<String, String>,
}

fn capabilities(cx: &GenCx, out: &mut GenOut) -> Vec<Cap> {
    let mut caps = Vec::new();
    for m in cx.decls().markers.iter().filter(|m| m.name == "CAPABILITY_TYPE" || m.name == "CAPABILITY_DEF") {
        let is_def = m.name == "CAPABILITY_DEF";
        let need = if is_def { 2 } else { 3 };
        if m.args.len() < need {
            out.diag(&m.rel, m.line, format!("{} needs (name, CAP_X{}, ...)", m.name, if is_def { "" } else { ", /datum/capability/x" }));
            continue;
        }
        let name = m.args[0].clone();
        let id = m.args[1].clone();
        let ty = if is_def { format!("/datum/capability/def/{}", name) } else { m.args[2].clone() };
        let mut cap = Cap { name, id, ty, key: None, stacks: None, params: Vec::new(), prefix: None, rel: m.rel.clone(), line: m.line, is_def, options: BTreeMap::new() };
        for a in &m.args[need..] {
            match split_opt(a) {
                Some((k, v)) if k == "key" => cap.key = Some(v),
                Some((k, v)) if k == "stacks" => cap.stacks = Some(v),
                Some((k, v)) if k == "prefix" => cap.prefix = Some(v.trim().trim_matches('"').to_string()),
                Some((k, v)) if matches!(k.as_str(), "state_type" | "requires_caps" | "conflicts_caps") => {
                    let valid = if k == "state_type" {
                        v.starts_with("/datum/cap_data/") && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'/')
                    } else {
                        v.strip_prefix("list(").and_then(|x| x.strip_suffix(')')).is_some_and(|ids|
                            ids.split(',').map(str::trim).all(|id| id.starts_with("CAP_") && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')))
                    };
                    if !valid || cap.options.insert(k.clone(), v).is_some() {
                        out.diag(&m.rel, m.line, format!("invalid or duplicate {k} for {}", cap.name));
                    }
                }
                Some((k, v)) => cap.params.push((k, Some(v))),
                None => {
                    if a.chars().all(|c| c.is_alphanumeric() || c == '_') && !a.is_empty() {
                        cap.params.push((a.clone(), None));
                    } else {
                        out.diag(&m.rel, m.line, format!("capability {}: `{}` is neither key =, stacks = nor param = default", cap.name, a));
                    }
                }
            }
        }
        let mut seen = BTreeSet::new();
        for (name, _) in &cap.params {
            if !seen.insert(name) {
                out.diag(&m.rel, m.line, format!("duplicate parameter {name} for {}", cap.name));
            }
        }
        caps.push(cap);
    }
    caps.sort_by(|a, b| a.name.cmp(&b.name));
    caps
}

/// The key option as a DM expression: a bare identifier names a param (a text), NONE stays NONE.
fn key_expr(key: &Option<String>) -> String {
    match key {
        None => "NONE".to_string(),
        Some(k) if k == "NONE" => "NONE".to_string(),
        Some(k) if k.starts_with('"') => k.clone(),
        Some(k) if k.chars().all(|c| c.is_alphanumeric() || c == '_') => quote(k),
        Some(k) => k.clone(),
    }
}

// ---- ids ----

struct Ids;

impl Generator for Ids {
    fn name(&self) -> &'static str {
        "declare_ids"
    }

    fn output(&self) -> &'static str {
        "ids.dm"
    }

    /// The markers and the ids defined by hand.
    fn fold_inputs(&self, cx: &GenCx) -> Option<crate::incr::FoldInputs> {
        Some(crate::incr::FoldInputs::new().key("markers", cx.decls().markers_key()).value("defined", &defined_elsewhere(cx, "code/engine/_generated/ids.dm")))
    }

    fn generate(&self, cx: &GenCx, out: &mut GenOut) {
        let defined = defined_elsewhere(cx, "code/engine/_generated/ids.dm");
        let caps = capabilities(cx, out);
        let mut stats: BTreeMap<String, bool> = BTreeMap::new(); // NAME -> is a status
        for m in cx.markers("STAT") {
            if let Some(n) = m.args.get(1) {
                let is_status = m.args.iter().skip(3).any(|a| split_opt(a).map(|(k, _)| k == "units").unwrap_or(false));
                *stats.entry(up(n)).or_insert(false) |= is_status;
            }
        }
        let sources: BTreeSet<String> = cx.markers("SOURCE_DEF").filter_map(|m| m.args.first().map(|n| up(n))).collect();
        let stages: BTreeSet<String> = cx.markers("STAGE_DEF").filter_map(|m| match (m.args.first(), m.args.get(1)) {
            (Some(g), Some(n)) => Some(format!("{}_{}", up(g), up(n))),
            _ => None,
        }).collect();
        let graphs: BTreeSet<String> = cx.markers("STATE_GRAPH").filter_map(|m| m.args.first().cloned()).collect();

        out.doc("Stat ids: STAT_<NAME> for each STAT(T, name, ...), from 100001. A status (units =) also has STATUS_<NAME> and STAT_<NAME>_IMMUNE.");
        for (i, (name, status)) in stats.iter().enumerate() {
            let id = format!("STAT_{}", name);
            if !defined.contains(&id) {
                out.line(format!("#define {} {}", id, STAT_BASE + 1 + i as u32));
            }
            if *status {
                out.line(format!("#define STATUS_{} STAT_{}", name, name));
                out.line(format!("#define STAT_{}_IMMUNE STAT_IMMUNE(STAT_{})", name, name));
            }
        }
        out.blank();
        out.doc("Capability ids: the CAP_X of each CAPABILITY_TYPE/DEF whose id no hand-written define gives, from 300.");
        let mut next = CAP_BASE;
        let mut seen = BTreeSet::new();
        let mut ids: Vec<&String> = caps.iter().map(|c| &c.id).collect();
        ids.sort();
        for id in ids {
            if !seen.insert(id.clone()) {
                continue;
            }
            if !defined.contains(id) {
                out.line(format!("#define {} {}", id, next));
                next += 1;
            }
        }
        out.blank();
        out.doc("Source ids: SRC_<NAME> for each SOURCE_DEF(name).");
        for (i, name) in sources.iter().enumerate() {
            let id = format!("SRC_{}", name);
            if !defined.contains(&id) {
                out.line(format!("#define {} {}", id, i + 1));
            }
        }
        out.blank();
        out.doc("Build stage ids: STAGE_<GROUP>_<NAME> for each STAGE_DEF(group, name).");
        for (i, name) in stages.iter().enumerate() {
            let id = format!("STAGE_{}", name);
            if !defined.contains(&id) {
                out.line(format!("#define {} {}", id, i + 1));
            }
        }
        out.blank();
        out.doc("State graph ids: the GRAPH_X of each STATE_GRAPH(GRAPH_X, ...).");
        for (i, name) in graphs.iter().enumerate() {
            if !defined.contains(name) {
                out.line(format!("#define {} {}", name, i + 1));
            }
        }
        out.blank();
        out.doc("Capability state ids: <CAPNAME>_<KEY> for each key of a cap_keys(CAP_X, KEY = ..., ...), bit 1 first.");
        let by_id: BTreeMap<&String, &String> = caps.iter().map(|c| (&c.id, &c.name)).collect();
        let mut keys: Vec<(String, String, usize)> = Vec::new();
        for m in cx.markers("cap_keys") {
            let Some(cap_id) = m.args.first() else { continue };
            let cap_name = by_id.get(cap_id).map(|n| up(n)).unwrap_or_else(|| cap_id.trim_start_matches("CAP_").to_string());
            let mut bit = 0;
            for a in m.args.iter().skip(1) {
                if let Some((k, _)) = split_opt(a) {
                    bit += 1;
                    if bit > 24 {
                        out.diag(&m.rel, m.line, format!("cap_keys({}): more than 24 keys; a state word holds at most 24", cap_id));
                        break;
                    }
                    keys.push((format!("{}_{}", cap_name, up(&k)), cap_id.clone(), bit));
                }
            }
        }
        keys.sort();
        for (id, cap_id, bit) in keys {
            if !defined.contains(&id) {
                out.line(format!("#define {} CAPKEY_ID({}, {})", id, cap_id, bit));
            }
        }
    }
}

// ---- declare ----

/// Replaces every call `name(...)` (not a member or a longer name) in `text` by `f(args)`.
fn rewrite_calls(text: &str, name: &str, f: &dyn Fn(&[String]) -> String) -> String {
    let mut out = String::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if rest.starts_with(name) && rest[name.len()..].trim_start().starts_with('(') {
            let before_ok = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'.' || b[i - 1] == b'/');
            if before_ok {
                let open = i + name.len() + rest[name.len()..].find('(').unwrap();
                if let Some(close) = matching_paren(text, open) {
                    let args = split_args(&text[open + 1..close]);
                    out.push_str(&f(&args));
                    i = close + 1;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}


/// Names of the global procs the declaration forms are: every `/proc/name(` of the engine (code/engine/), with the capability constructors
/// the markers declare. A declaration is written in a type's own `declared_entries()`, where an unqualified `cooldown(...)` would resolve to
/// the type's own `cooldown` proc (an `/obj/item/telecube/proc/cooldown()` captures the part constructor): the generator therefore writes
/// each call as `global.name(...)`, which only the global proc can answer.
fn global_constructors(cx: &GenCx, caps: &[Cap]) -> BTreeSet<String> {
    let mut set: BTreeSet<String> = caps.iter().map(|c| c.name.clone()).collect();
    set.extend(static_kinds(cx));
    // `every` keeps its legacy body in code/library/reactions (the system form) and dispatches a capability's every(interval, then(...)) to the engine.
    set.insert("every".to_string());
    set.extend(engine_procs(cx).iter().cloned());
    set
}

/// Every `/proc/name(` of the engine (code/engine/): per file, kept by content.
fn engine_procs(cx: &GenCx) -> std::sync::Arc<BTreeSet<String>> {
    cx.tree.memo("declare/engine-procs", || {
        let files: Vec<&crate::tree::SourceFile> = cx.tree.select(&crate::tree::CODE_DM).into_iter().filter(|f| f.rel.starts_with("code/engine/")).collect();
        let per: Vec<Vec<String>> = crate::incr::facts("declare-engine-procs", &files, |f| {
            let mut names = Vec::new();
            for line in f.text().lines() {
                if let Some(rest) = line.strip_prefix("/proc/") {
                    let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    if !name.is_empty() && rest[name.len()..].trim_start().starts_with('(') {
                        names.push(name);
                    }
                }
            }
            names
        });
        per.into_iter().flatten().collect()
    })
}

/// The entry kinds that are read without an instance: `STATIC_ENTRY(loot)` in DM names a constructor `loot(...)` whose entries a
/// CAPABILITIES block may carry, but which are not part of the type's instance table (the library reads them through
/// `declared_static_block_procs()` the first time a type's static table is asked for).
fn static_kinds(cx: &GenCx) -> BTreeSet<String> {
    cx.markers("STATIC_ENTRY").filter_map(|m| m.args.first().map(|a| a.trim().to_string())).filter(|a| !a.is_empty()).collect()
}

/// The name of the call a text opens with (`loot(...)` is `loot`), or None.
fn leading_call(t: &str) -> Option<&str> {
    let t = t.trim_start();
    let end = t.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
    if end == 0 || !t[end..].trim_start().starts_with('(') {
        return None;
    }
    Some(&t[..end])
}

/// Whether a CAPABILITIES entry is of a static kind: `loot(...)`, or `configure(loot(...))` changing what a supertype declared.
fn is_static_entry(raw: &str, kinds: &BTreeSet<String>) -> bool {
    if kinds.is_empty() {
        return false;
    }
    let t = one_line(raw);
    match leading_call(&t) {
        Some("configure") => {
            let open = t.find('(').unwrap_or(0);
            leading_call(&t[open + 1..]).map(|n| kinds.contains(n)).unwrap_or(false)
        }
        Some(name) => kinds.contains(name),
        None => false,
    }
}

/// Writes every call of a global constructor in `text` as `global.name(...)` (not a member call, not a longer name, not inside a string).
fn qualify_globals(text: &str, names: &BTreeSet<String>) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len() + 16);
    let mut i = 0;
    while i < text.len() {
        let c = b[i];
        if c == b'"' {
            // a string literal: copied whole, escapes included
            let mut j = i + 1;
            while j < text.len() && b[j] != b'"' {
                if b[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            let end = (j + 1).min(text.len());
            out.push_str(&text[i..end]);
            i = end;
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let mut j = i;
            while j < text.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                j += 1;
            }
            let ident = &text[i..j];
            let prev_ok = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'.' || b[i - 1] == b'/');
            let called = text[j..].trim_start().starts_with('(');
            if prev_ok && called && names.contains(ident) {
                out.push_str("global.");
            }
            out.push_str(ident);
            i = j;
            continue;
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// One entry of a CAPABILITIES list, as DM.
fn entry_text(raw: &str, caps: &[Cap], globals: &BTreeSet<String>) -> String {
    let mut t = one_line(raw);
    // `link` (the legacy spelling) and `links` (the block form: `link` is a BYOND reserved word): both become entry_link() with the ends as text.
    for call in ["link", "links"] {
        t = rewrite_calls(&t, call, &|a| {
            // An end is the text of `/type::var`. A sparse end names no var (links(LINK_END(/mob/living, LK_X), ..., sparse = TRUE)): it is already an
            // expression that gives that text, so it is copied as it is.
            let end = |i: usize| {
                let s = a.get(i).map(|s| s.as_str()).unwrap_or("");
                if s.is_empty() || s.contains("::") { quote(s) } else { s.to_string() }
            };
            let mut parts = vec![end(0), end(1)];
            parts.extend(a.iter().skip(2).cloned());
            format!("entry_link({})", parts.join(", "))
        });
    }
    // on_change(nameof(terminal.charge), ANY, ...): nameof() of a path gives only the last name, so the whole path is text.
    t = rewrite_calls(&t, "on_change", &|a| {
        let Some(first) = a.first() else { return "on_change()".to_string() };
        let mut parts: Vec<String> = a.to_vec();
        if let Some(inner) = first.strip_prefix("nameof(").and_then(|s| s.strip_suffix(')')) {
            if inner.contains('.') {
                parts[0] = quote(inner.trim());
            }
        }
        format!("on_change({})", parts.join(", "))
    });
    t = rewrite_calls(&t, "configure", &|a| {
        let Some(first) = a.first() else { return "configure()".to_string() };
        match caps.iter().find(|c| &c.id == first) {
            Some(cap) => format!("configure({}({}))", cap.name, a[1..].join(", ")),
            None => format!("configure({})", a.join(", ")),
        }
    });
    qualify_globals(&t, globals)
}

/// Byte offset of each top-level argument of a marker body, in order (the args are `split_args(body)`).
pub(crate) fn arg_offsets(body: &str, args: &[String]) -> Vec<usize> {
    let mut at = 0;
    let mut out = Vec::new();
    for a in args {
        let mut pos = body[at..].find(a.as_str()).map(|p| at + p).unwrap_or(at);
        at = pos + a.len();
        // The text of an argument may open with the backslash that continued the previous line.
        let bytes = body.as_bytes();
        while pos < at && (bytes[pos].is_ascii_whitespace() || bytes[pos] == b'\\') {
            pos += 1;
        }
        out.push(pos);
    }
    out
}

/// Absolute capability overrides are a generator input even when no marker changed.
/// Keep explicit legacy masks intact. Inherited hook bits survive subtype additions.
fn capability_hooks(cx: &GenCx) -> std::sync::Arc<BTreeMap<String, BTreeSet<String>>> {
    cx.tree.memo("declare/capability-hooks", || {
        let files: Vec<_> = cx.tree.select(&crate::tree::CODE_DM).into_iter()
            .filter(|f| !f.rel.contains("/_generated/")).collect();
        let per: Vec<Vec<(String,String)>> = crate::incr::facts("capability-hooks-v1", &files, |f| {
            let mut rows = Vec::new();
            let mut owner = "";
            for line in f.text().lines() {
                if line.starts_with('/') && !line.starts_with("//") {
                    owner = line.split_whitespace().next().unwrap_or("");
                    if !owner.starts_with("/datum/capability/") {owner = "";continue}
                    if let Some((path,_)) = owner.split_once('(') {
                        if let Some((ty,method)) = path.rsplit_once('/') {
                            let ty = ty.trim_end_matches("/proc");
                            if ty != "/datum/capability" && matches!(method,"on_holder_init"|"on_holder_destroy"|"on_holder_preinit") {
                                rows.push((ty.to_owned(),method[3..].to_ascii_uppercase().replacen("HOLDER_", "HOLDER_HOOK_", 1)));
                            }
                        }
                        owner = "";
                    }
                } else if !owner.is_empty() && line.trim_start().starts_with("holder_hooks =") {
                    rows.push((owner.to_owned(),"explicit".to_string()));
                }
            }
            rows
        });
        let mut hooks = BTreeMap::<String,BTreeSet<String>>::new();
        for (ty,method) in per.into_iter().flatten() {hooks.entry(ty).or_default().insert(method);}
        hooks
    })
}

/// Inline contracts on capability parameters are stripped by marker parsing.
/// Use the original byte offsets and include just these annotations in the fold
/// inputs so changing a type alone always rebuilds the generated declaration.
fn capability_param_types(cx: &GenCx) -> std::sync::Arc<BTreeMap<(String, String), String>> {
    cx.tree.memo("declare/capability-param-types", || {
        let mut types = BTreeMap::new();
        for m in cx.decls().markers.iter().filter(|m| matches!(m.name.as_str(), "CAPABILITY_TYPE" | "CAPABILITY_DEF")) {
            let Some(cap) = m.args.first() else { continue };
            let Some(file) = cx.tree.get(&m.rel) else { continue };
            let offsets = arg_offsets(&m.body, &m.args);
            for (arg, offset) in m.args.iter().zip(offsets) {
                let name = arg.trim_start_matches(['\\', ' ', '\r', '\n', '\t']).split([' ', '\t', '=']).next().unwrap_or("");
                let Some(rest) = file.text().get(m.body_offset + offset + name.len()..) else { continue };
                if let Some((ty, _)) = rest.trim_start().strip_prefix("/*:").and_then(|s| s.split_once("*/")) {
                    types.insert((cap.clone(), name.to_owned()), ty.trim().to_owned());
                }
            }
        }
        types
    })
}

struct Declare;

impl Generator for Declare {
    fn name(&self) -> &'static str {
        "declare"
    }

    fn output(&self) -> &'static str {
        "declare.dm"
    }

    /// The markers (`Decls::key`), the engine's global procs and each file's op tags; the model answers the relation var types
    /// ([`Generator::lookup`]). Nothing else is read.
    fn fold_inputs(&self, cx: &GenCx) -> Option<crate::incr::FoldInputs> {
        let tags = op_tag_facts(cx);
        Some(crate::incr::FoldInputs::new().key("markers", cx.decls().markers_key()).value("engine-procs", &*engine_procs(cx)).value("op-tags", &*tags).value("capability-hooks", &*capability_hooks(cx)).value("capability-param-types", &*capability_param_types(cx)))
    }

    fn lookup(&self, cx: &GenCx, q: &[String]) -> Vec<u8> {
        match q {
            [kind] if kind == "model" => crate::incr::ser(&cx.sem().is_some()).unwrap_or_default(),
            [kind, owner, var] if kind == "field_contract" => {
                let ty = cx.sem().and_then(|sem| {
                    if let Some(sig) = sem.var_decl(owner, var) {
                        if !sem.ty(owner)?.get_var_declaration(var)?.location.is_builtins() {
                            return field_contract(cx, &sig);
                        }
                    }
                    // Native /atom vars have no source declaration for the generated constructor.
                    if !sem.is_subtype(owner, "/atom") { return None; }
                    match var.as_str() {
                        "dir" | "invisibility" | "pixel_x" | "pixel_y" => Some("num".into()),
                        "icon_state" | "name" | "render_source" => Some("text".into()),
                        "color" => Some("text|list(num)".into()),
                        "icon" => Some("/file|/icon".into()),
                        _ => None,
                    }
                });
                crate::incr::ser(&ty).unwrap_or_default()
            }
            [kind, owner, var] if kind == "rel_var_type" => crate::incr::ser(&rel_var_type(cx, owner, var)).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn generate(&self, cx: &GenCx, out: &mut GenOut) {
        let t0 = std::time::Instant::now();
        let tr = hostio::var_os("UI_TRACE").is_some();
        let lap = |what: &str| {
            if tr {
                eprintln!("declare: {} at {:.1?}", what, t0.elapsed());
            }
        };
        let caps = capabilities(cx, out);
        let globals = global_constructors(cx, &caps);
        let statics = static_kinds(cx);
        lap("caps+globals+statics");
        section(cx, out, &caps, &globals, &statics, false);
        lap("section");
        // What the test fixtures declare (files under code/tests/ and code/tests/unit_tests/, see `test_only`) is compiled in test builds only.
        let mut tests = GenOut::default();
        section(cx, &mut tests, &caps, &globals, &statics, true);
        lap("test section");
        if !tests.text().trim().is_empty() {
            out.line(crate::sem::gen::TEST_GUARD);
            out.blank();
            out.line(tests.text().trim_end());
            out.blank();
            out.line("#endif");
        }
        keyed_targets(cx, out);
        lap("keyed_targets");
        rel_var_types(cx, out);
        lap("rel_var_types (model)");
        weak_accessors(cx, out);
        lap("weak_accessors");
        lazy_accessors(cx, out);
        lap("lazy_accessors");
        static_blocks(cx, out, &caps, &globals, &statics);
        lap("static_blocks");
        block_types(cx, out);
        lap("block_types");
        op_tags(cx, out);
        lap("op_tags");
        make_procs(cx, out);
        lap("make_procs");
        for d in std::mem::take(&mut tests.diags) {
            out.diag(&d.rel, d.line, d.msg);
        }
    }
}


/// The entries of the static kinds (`STATIC_ENTRY`), by type: the library reads them without making an instance of the type (a map-time
/// resolver and a loot table belong to a type that is never made), one block the first time the type's static table is asked for. Each
/// declaring type gets a typed proc that returns its block: the block's file, the line of the block, and its static entries with their own
/// lines, in order. `declared_static_block_procs()` maps each declaring type to its proc; a type that declares none has no row.
fn static_blocks(cx: &GenCx, out: &mut GenOut, caps: &[Cap], globals: &BTreeSet<String>, statics: &BTreeSet<String>) {
    // Index rows go into numbered part procs of at most 500 rows (DM's proc size limit); each block is a proc of its own.
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut procs: Vec<Vec<String>> = Vec::new();
    if !statics.is_empty() {
        let all: Vec<&Marker> = cx.markers("CAPABILITIES").collect();
        let (groups, _) = type_blocks(&all);
        for (ty, blocks) in groups {
            let Some(m) = blocks.first().filter(|m| m.part.is_none()).copied() else { continue };
            let mut parts: Vec<String> = Vec::new();
            for b in &blocks {
                let offsets = arg_offsets(&b.body, &b.args);
                for (i, a) in b.args.iter().enumerate().skip(1) {
                    if a.is_empty() || !is_static_entry(a, statics) {
                        continue;
                    }
                    let line = b.line_at(offsets[i]);
                    parts.push(if b.part.is_some() { format!("entry_line({}, null, {})", line, quote(&b.rel)) } else { format!("entry_line({})", line) });
                    parts.push(entry_text(a, caps, globals));
                }
            }
            if parts.is_empty() {
                continue;
            }
            let test_only = crate::sem::gen::test_only(&m.rel);
            let name = static_block_proc_name(ty.trim());
            let mut row: Vec<String> = Vec::new();
            let mut body: Vec<String> = Vec::new();
            if test_only {
                row.push(crate::sem::gen::TEST_GUARD.to_string());
                body.push(crate::sem::gen::TEST_GUARD.to_string());
            }
            row.push(format!("\tprocs[{0}] = {0}/proc/{1}", ty.trim(), name));
            body.push(format!("// CAPABILITIES({}) at {}:{}", ty, m.rel, m.line));
            body.push(format!("{}/proc/{}()", ty.trim(), name));
            body.push(format!("\treturn list({}, {}, list({}))", quote(&m.rel), m.line, parts.join(", ")));
            if test_only {
                row.push("#endif".to_string());
                body.push("#endif".to_string());
            }
            rows.push(row);
            procs.push(body);
        }
    }
    let chunks: Vec<&[Vec<String>]> = rows.chunks(500).collect();
    out.doc("declared_static_block_procs(): declaring type -> the typed proc that returns its static block, list(file, line, entries), for the entries of the static kinds (STATIC_ENTRY), read without an instance.");
    out.line("/proc/declared_static_block_procs()");
    out.line("\tvar/static/list/procs");
    out.line("\tif(!procs)");
    out.line("\t\tprocs = list()");
    for i in 0..chunks.len() {
        out.line(format!("\t\tdeclared_static_block_procs_part{}(procs)", i + 1));
    }
    out.line("\treturn procs");
    out.blank();
    for (i, chunk) in chunks.iter().enumerate() {
        out.line(format!("/proc/declared_static_block_procs_part{}(list/procs /*: list(path = path) */)", i + 1));
        for row in chunk.iter() {
            for l in row {
                out.line(l.clone());
            }
        }
        out.blank();
    }
    for body in &procs {
        for l in body {
            out.line(l.clone());
        }
        out.blank();
    }
}

fn static_block_proc_name(ty: &str) -> String {
    format!("declared_static{}", ty.trim().replace('/', "_"))
}

/// Every type that declares a CAPABILITIES block, so a test can compile every block's table without waiting for an instance of the type
/// to be made (declare_every_block_compiles). Rows go into numbered part procs of at most 500 rows (DM's proc size limit).
/// The op tags (TAG_X) some declaration gives an op with `tag(TAG_X)`, plus the ones the engine gives (TAG_UI, TAG_TOPIC). An `extend(TAG_X,
/// ...)` of a tag no op carries reaches nothing: it is a generation error here, and table_resolves() (code/engine/declare/table.dm) reports it
/// from `declared_op_tags()` when a table is built.
fn op_tags(cx: &GenCx, out: &mut GenOut) {
    const IMPLICIT: &[&str] = &["TAG_UI", "TAG_TOPIC"];
    let mut prod: BTreeSet<String> = IMPLICIT.iter().map(|s| s.to_string()).collect();
    let mut test: BTreeSet<String> = BTreeSet::new();
    let mut extends: Vec<(String, u32, String, bool)> = Vec::new();
    for (rel, (tags, ext)) in op_tag_facts(cx).iter() {
        let test_only = crate::sem::gen::test_only(rel);
        for name in tags {
            if test_only {
                test.insert(name.clone());
            } else {
                prod.insert(name.clone());
            }
        }
        for (line, name) in ext {
            extends.push((rel.clone(), *line, name.clone(), test_only));
        }
    }
    for (rel, line, name, test_only) in &extends {
        if !prod.contains(name) && !(*test_only && test.contains(name)) {
            out.diag(rel, *line, format!("extend({}, ...) names a tag no op carries: give the ops it means tag({}), or extend them by key", name, name));
        }
    }
    let test: Vec<&String> = test.iter().filter(|t| !prod.contains(*t)).collect();
    out.doc("declared_op_tags(): the TAG_X some op carries (tag(TAG_X) in a declaration, or TAG_UI/TAG_TOPIC from the engine) -> TRUE.");
    out.line("/proc/declared_op_tags()");
    out.line("\tvar/static/list/tags");
    out.line("\tif(!tags)");
    out.line("\t\ttags = list()");
    for t in &prod {
        out.line(format!("\t\ttags[\"[{}]\"] = TRUE", t));
    }
    if !test.is_empty() {
        out.line(crate::sem::gen::TEST_GUARD);
        for t in &test {
            out.line(format!("\t\ttags[\"[{}]\"] = TRUE", t));
        }
        out.line("#endif");
    }
    out.line("\treturn tags");
    out.blank();
}

/// Each file's op tags and `extend(TAG_X, ...)` lines (file, (tags, (line, tag) extends)), in file order, files with neither left out: a
/// function of its text, kept per file (`crate::incr`).
fn op_tag_facts(cx: &GenCx) -> std::sync::Arc<Vec<(String, (Vec<String>, Vec<(u32, String)>))>> {
    cx.tree.memo("declare/op-tags", || {
        let tag_re = crate::pat!(r"\btag\(\s*(TAG_[A-Z0-9_]+)\s*\)");
        let extend_re = crate::pat!(r"\bextend\(\s*(TAG_[A-Z0-9_]+)\s*,");
        let files: Vec<&crate::tree::SourceFile> = cx.tree.select(&crate::tree::CODE_DM).into_iter().filter(|f| !f.rel.starts_with("code/engine/_generated/")).collect();
        let per_file: Vec<(Vec<String>, Vec<(u32, String)>)> = crate::incr::facts("declare-op-tags", &files, |f| {
            let mut tags = Vec::new();
            let mut ext = Vec::new();
            let text = &f.code().text;
            if !text.contains("TAG_") {
                return (tags, ext);
            }
            for (n, line) in text.lines().enumerate() {
                if line.trim_start().starts_with("#define") {
                    continue;
                }
                for c in tag_re.captures_iter(line) {
                    tags.push(c.s(1).to_string());
                }
                for c in extend_re.captures_iter(line) {
                    ext.push((n as u32 + 1, c.s(1).to_string()));
                }
            }
            (tags, ext)
        });
        files.iter().zip(per_file).filter(|(_, (t, e))| !t.is_empty() || !e.is_empty()).map(|(f, p)| (f.rel.clone(), p)).collect()
    })
}

/// The proc a type's CAPABILITIES block is generated into: a definition unique to the type (`declared_block_obj_item`), called by its
/// declared_entries() override and, with no instance, by table_of_type().
fn block_proc_name(ty: &str) -> String {
    format!("declared_block{}", ty.trim().replace('/', "_"))
}

fn block_types(cx: &GenCx, out: &mut GenOut) {
    out.doc("declared_block_types(): every type with a CAPABILITIES block, sorted.");
    let all: Vec<&Marker> = cx.markers("CAPABILITIES").collect();
    let (groups, _) = type_blocks(&all);
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (ty, blocks) in groups {
        let Some(m) = blocks.first().filter(|m| m.part.is_none()).copied() else { continue };
        let test_only = crate::sem::gen::test_only(&m.rel);
        let mut row: Vec<String> = Vec::new();
        if test_only {
            row.push(crate::sem::gen::TEST_GUARD.to_string());
        }
        row.push(format!("\tinto += {}", ty.trim()));
        // The type's own block proc by a typed proc path (a definition, not the declared_entries() override: text2path() of an override's
        // text finds only the base definition), so table_of_type() can call each block without an instance.
        row.push(format!("\tprocs?[{0}] = {0}/proc/{1}", ty.trim(), block_proc_name(ty.trim())));
        if test_only {
            row.push("#endif".to_string());
        }
        rows.push(row);
    }
    let chunks: Vec<&[Vec<String>]> = rows.chunks(500).collect();
    out.line("/proc/declared_block_types()");
    out.line("\t. = list()");
    for i in 0..chunks.len() {
        out.line(format!("\tdeclared_block_types_part{}(.)", i + 1));
    }
    out.blank();
    out.doc("declared_entries_procs(): block type -> its declared_entries() override (a typed proc path), for table_of_type().");
    out.line("/proc/declared_entries_procs(rebuild = FALSE as num) as /list /*returns: list(path = path)*/");
    out.line("\tvar/static/list/procs");
    out.line("\tif(rebuild || !procs)");
    out.line("\t\tprocs = list()");
    out.line("\t\tvar/list/types = list()");
    for i in 0..chunks.len() {
        out.line(format!("\t\tdeclared_block_types_part{}(types, procs)", i + 1));
    }
    out.line("\treturn procs");
    out.blank();
    for (i, chunk) in chunks.iter().enumerate() {
        out.line(format!("/proc/declared_block_types_part{}(list/into /*: list(path) */, list/procs /*: list(path = path) */)", i + 1));
        for row in chunk.iter() {
            for l in row {
                out.line(l.clone());
            }
        }
        out.blank();
    }
}

/// The accessors of the lazy owned state (`owns_one(nameof(v), /datum/state, lazy = TRUE)`, the storage contract): `v_of(holder)` returns the holder's state
/// datum, making it on the first call (lazy_state_make(): owned by the holder, so it dies with it). A read is `holder.v?.field` and needs no accessor. The
/// name is global, so two holders may share it only when they name the same state type; a holder that is not one of the declaring types gets null.
/// The state types of the lazy owned states (`owns_one(nameof(v), /datum/state, lazy = TRUE)`): their tracked vars get `TRACKED_STATE` setters, which
/// publish the write on the holder's relation var too (lazy_state_changed()).
pub fn lazy_state_types(cx: &GenCx) -> BTreeSet<String> {
    lazy_types_of(cx.markers("CAPABILITIES"))
}

/// The same, from any iterator of CAPABILITIES markers.
pub fn lazy_types_of<'a>(markers: impl IntoIterator<Item = &'a Marker>) -> BTreeSet<String> {
    let types: std::cell::RefCell<BTreeSet<String>> = std::cell::RefCell::new(BTreeSet::new());
    for m in markers {
        for a in m.args.iter().skip(1) {
            rewrite_calls(a, "owns_one", &|args| {
                if args.iter().filter_map(|x| split_opt(x)).any(|(k, v)| k == "lazy" && v.trim() == "TRUE") {
                    let ty = args.get(1).and_then(|t| if let Some((k, v)) = split_opt(t) { (k == "type").then_some(v) } else { Some(t.trim().to_string()) });
                    if let Some(ty) = ty.filter(|t| t.starts_with('/')) {
                        types.borrow_mut().insert(ty);
                    }
                }
                String::new()
            });
            rewrite_calls(a, "lazy_state", &|args| {
                if let Some(ty) = args.get(1).map(|t| t.trim().to_string()).filter(|t| t.starts_with('/')) {
                    types.borrow_mut().insert(ty);
                }
                String::new()
            });
        }
    }
    types.into_inner()
}

fn lazy_accessors(cx: &GenCx, out: &mut GenOut) {
    use std::cell::RefCell;
    // accessor name -> (state type, holders (type, var), test only)
    let rows: RefCell<BTreeMap<String, (String, Vec<(String, String)>, bool)>> = RefCell::new(BTreeMap::new());
    let bad: RefCell<Vec<(String, u32, String)>> = RefCell::new(Vec::new());
    // feature -> (state type, test only): the table-form states
    let tables: RefCell<BTreeMap<String, (String, bool)>> = RefCell::new(BTreeMap::new());
    // feature -> holder types, for the registry View Variables, the serializer and SDQL read (lazy_feature_rows())
    let table_holders: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    for m in cx.markers("CAPABILITIES") {
        let Some(holder) = m.args.first().map(|t| t.trim().to_string()) else { continue };
        let test_only = crate::sem::gen::test_only(&m.rel);
        for a in m.args.iter().skip(1) {
            rewrite_calls(a, "owns_one", &|args| {
                let lazy =args.iter().filter_map(|x| split_opt(x)).any(|(k, v)| k == "lazy" && v.trim() == "TRUE");
                if !lazy {
                    return String::new();
                }
                let Some(var) = args.first().and_then(|v| nameof_inner(v.trim())) else { return String::new() };
                let ty = args
                    .get(1)
                    .and_then(|t| if let Some((k, v)) = split_opt(t) { (k == "type").then_some(v) } else { Some(t.trim().to_string()) })
                    .filter(|t| t.starts_with('/'));
                let Some(ty) = ty else {
                    bad.borrow_mut().push((m.rel.clone(), m.line, format!("owns_one(nameof({}), lazy = TRUE) on {}: name the state type as the second argument", var, holder)));
                    return String::new();
                };
                // STATE_GET() names the state type from the var (`A.omen` -> /datum/omen_state), so the declaration keeps that name.
                if !ty.starts_with("/datum/") || ty.rsplit('/').next() != Some(&format!("{}_state", var)) {
                    bad.borrow_mut().push((m.rel.clone(), m.line, format!("owns_one(nameof({}), lazy = TRUE) on {}: the state type is /datum/{}_state, not {}", var, holder, var, ty)));
                    return String::new();
                }
                let name = format!("{}_of", var);
                let mut rows = rows.borrow_mut();
                let row = rows.entry(name.clone()).or_insert_with(|| (ty.clone(), Vec::new(), test_only));
                if row.0 != ty {
                    bad.borrow_mut().push((m.rel.clone(), m.line, format!("lazy state `{}`: {} names {}, another holder names {}; the accessor {}() is global, so name the vars apart", var, holder, ty, row.0, name)));
                } else if row.2 != test_only {
                    bad.borrow_mut().push((m.rel.clone(), m.line, format!("lazy state `{}`: declared by both test and game types; name the test var apart", var)));
                } else if !row.1.iter().any(|(h, _)| *h == holder) {
                    row.1.push((holder.clone(), var.clone()));
                }
                String::new()
            });
            // lazy_state(feature, /datum/feature_state): the table form, no var on the holder.
            rewrite_calls(a, "lazy_state", &|args| {
                let (Some(feature), Some(ty)) = (args.first().map(|v| v.trim().to_string()), args.get(1).map(|t| t.trim().to_string())) else {
                    bad.borrow_mut().push((m.rel.clone(), m.line, format!("lazy_state() on {} needs (feature, /datum/feature_state)", holder)));
                    return String::new();
                };
                if ty != format!("/datum/{}_state", feature) {
                    bad.borrow_mut().push((m.rel.clone(), m.line, format!("lazy_state({}, ..) on {}: the state type is /datum/{}_state, not {}", feature, holder, feature, ty)));
                    return String::new();
                }
                if !test_only {
                    table_holders.borrow_mut().push((holder.clone(), feature.clone()));
                }
                let mut tables = tables.borrow_mut();
                let row = tables.entry(feature.clone()).or_insert_with(|| (ty.clone(), test_only));
                if row.1 != test_only {
                    bad.borrow_mut().push((m.rel.clone(), m.line, format!("lazy state `{}`: declared by both test and game types; name the test feature apart", feature)));
                }
                String::new()
            });
        }
    }
    for (rel, line, msg) in bad.into_inner() {
        out.diag(&rel, line, msg);
    }
    let rows = rows.into_inner();
    let tables = tables.into_inner();
    let table_holders = table_holders.into_inner();
    if rows.is_empty() && tables.is_empty() {
        return;
    }
    out.doc("Every lazy state declaration: list(holder type, feature, state type, \"table\" or \"var\"). Read by code/engine/declare/lazy_state.dm (View Variables, SDQL, the state serializer).");
    out.line("/proc/lazy_feature_rows() as /list /*returns: list(tuple(path, text, path, text))*/");
    out.line("\tvar/static/list/rows = list(");
    let mut entries: Vec<String> = Vec::new();
    // The features (and var-held states) a row names, each once: lazy_state_write_named() switches on them. (name, test only)
    let mut named: BTreeMap<String, bool> = BTreeMap::new();
    for (holder, feature) in &table_holders {
        if let Some((ty, test_only)) = tables.get(feature) {
            entries.push(format!("\t\tlist({}, {}, {}, \"table\")", holder, quote(feature), ty));
            named.insert(feature.clone(), *test_only);
        }
    }
    for (name, (ty, holders, test_only)) in &rows {
        if *test_only {
            continue;
        }
        let var = name.trim_end_matches("_of");
        for (holder, _) in holders {
            entries.push(format!("\t\tlist({}, {}, {}, \"var\")", holder, quote(var), ty));
            named.insert(var.to_string(), false);
        }
    }
    out.line(entries.join(",\n"));
    out.line("\t)");
    out.line("\treturn rows");
    // lazy_state_write_named(): a write by field name (the state serializer's lazy_field_write()), each feature's own writer called directly.
    out.doc("lazy_state_write_named(feature, holder, field, value, default, weak): x_write(holder, value, default, field), or x_ref_write(holder, field, value) for a");
    out.doc("weak reference field, of the feature a lazy_feature_rows() row names. Read by lazy_field_write() (code/engine/declare/lazy_state.dm).");
    out.line("/proc/lazy_state_write_named(feature as text, datum/H, field as text, value /*: json|path|/datum|/file|/icon|/proc|/client */, default /*: json|path|/datum|/file|/icon|/proc */, weak as num) as null");
    out.line("\tswitch(feature)");
    for (name, test_only) in &named {
        if *test_only {
            out.line(crate::sem::gen::TEST_GUARD);
        }
        out.line(format!("\t\tif({})", quote(name)));
        out.line("\t\t\tif(weak)");
        out.line(format!("\t\t\t\t{}_ref_write(H, field, value)", name));
        out.line("\t\t\telse");
        out.line(format!("\t\t\t\t{}_write(H, value, default, field)", name));
        if *test_only {
            out.line("#endif");
        }
    }
    out.line("\t\telse");
    out.line("\t\t\tCRASH(\"no lazy state [feature]\")");
    out.doc("The lazy states' accessors (owns_one(lazy = TRUE) and lazy_state()): x_of(holder) is the holder's state datum, made on the first call; x_peek() is the state or null;");
    out.doc("x_clear() ends it; x_write() is STATE_SET(): no state for a default value, a state dropped when every field is default again.");
    for (feature, (ty, test_only)) in &tables {
        if *test_only {
            out.line(crate::sem::gen::TEST_GUARD);
        }
        out.line(format!("/proc/{}_peek(datum/H) as {}", feature, ty));
        out.line(format!("\treturn lazy_state_peek(H, {})", quote(feature)));
        out.line(format!("/proc/{}_of(datum/H) as {}", feature, ty));
        out.line(format!("\treturn lazy_state_peek(H, {}) || lazy_table_make(H, {}, {})", quote(feature), quote(feature), ty));
        // x_view(holder): the state, or the type's shared default row while there is none, so a read macro that wants a datum (COOLDOWN_FINISHED) allocates nothing.
        out.line(format!("/proc/{}_view(datum/H) as {}", feature, ty));
        out.line(format!("\treturn {}_peek(H) || lazy_state_default_row({}, {})", feature, quote(feature), ty));
        out.line(format!("/proc/{}_clear(datum/H)", feature));
        out.line(format!("\tlazy_table_clear(H, {})", quote(feature)));
        lazy_write_proc(out, feature, ty);
        if *test_only {
            out.line("#endif");
        }
    }
    for (name, (ty, holders, test_only)) in &rows {
        if *test_only {
            out.line(crate::sem::gen::TEST_GUARD);
        }
        out.line(format!("/proc/{}(datum/H) as {}", name, ty));
        out.line(format!("\tvar/{}/S", ty.trim_start_matches('/')));
        let var = name.trim_end_matches("_of");
        for (i, (holder, v)) in holders.iter().enumerate() {
            out.line(format!("\t{}if(istype(H, {}))", if i == 0 { "" } else { "else " }, holder));
            out.line(format!("\t\tvar/{}/X{} = H", holder.trim_start_matches('/'), i));
            out.line(format!("\t\tS = X{}.{}", i, v));
        }
        out.line(format!("\treturn S || lazy_state_make(H, {}, {})", quote(var), ty));
        // x_peek(holder): the state, or null (the same lookup without the make).
        out.line(format!("/proc/{}_peek(datum/H) as {}", var, ty));
        out.line(format!("\tvar/{}/S", ty.trim_start_matches('/')));
        for (i, (holder, v)) in holders.iter().enumerate() {
            out.line(format!("\t{}if(istype(H, {}))", if i == 0 { "" } else { "else " }, holder));
            out.line(format!("\t\tvar/{}/X{} = H", holder.trim_start_matches('/'), i));
            out.line(format!("\t\tS = X{}.{}", i, v));
        }
        out.line("\treturn S");
        // x_clear(holder): the explicit end of a feature (an omen expires). The state is otherwise kept until the holder dies.
        out.line(format!("/proc/{}_view(datum/H) as {}", var, ty));
        out.line(format!("\treturn {}_peek(H) || lazy_state_default_row({}, {})", var, quote(var), ty));
        out.line(format!("/proc/{}_clear(datum/H)", var));
        out.line(format!("\tlazy_state_clear(H, {})", quote(var)));
        lazy_write_proc(out, var, ty);
        if *test_only {
            out.line("#endif");
        }
    }
    out.blank();
}

/// `x_write(H, value, default, field)`: STATE_SET(). No state and a default value: nothing. Otherwise the field's setter writes (the state type's
/// generated `state_set_field()`, gens/auto_tracked.rs), and a state whose fields are all default again goes.
fn lazy_write_proc(out: &mut GenOut, feature: &str, ty: &str) {
    out.line(format!("/proc/{}_write(datum/H, value /*: field({ty},field) */, default /*: field({ty},field) */, field as text)", feature));
    // A null write is a write of the default, as a null write cleared an old sparse slot.
    out.line("\tif(isnull(value))");
    out.line("\t\tvalue = default");
    out.line("\tvar/is_default = value == default && isnull(value) == isnull(default)");
    out.line(format!("\tvar/{}/S = {}_peek(H)", ty.trim_start_matches('/'), feature));
    out.line("\tif(!S)");
    out.line("\t\tif(is_default)");
    out.line("\t\t\treturn");
    out.line(format!("\t\tS = {}_of(H)", feature));
    out.line("\tS.state_set_field(field, value)");
    out.line("\tif(is_default && lazy_state_all_default(S))");
    out.line(format!("\t\t{}_clear(H)", feature));
    // x_ref_write(H, field, target): STATE_REF_SET(), the write of a weak reference field (ref_one(weak = TRUE) on the state type): no state for a null target when
    // there is none, and the state goes when that was its last non-default field.
    out.line(format!("/proc/{}_ref_write(datum/H, field as text, datum/target)", feature));
    out.line(format!("\tvar/datum/S = {}_peek(H)", feature));
    out.line("\tif(!S)");
    out.line("\t\tif(isnull(target))");
    out.line("\t\t\treturn");
    out.line(format!("\t\tS = {}_of(H)", feature));
    out.line("\trel_set(S, field, target)");
    out.line("\tif(isnull(target) && lazy_state_all_default(S))");
    out.line(format!("\t\t{}_clear(H)", feature));
}

/// The declared type of each single-valued relation var whose entry names no type: DM does not check a typed var, so a test build compares what is
/// written with it (own_type_ok(), rel_var_type_note()). Test builds only: a relation that names its type is already refused at runtime.
fn rel_var_types(cx: &GenCx, out: &mut GenOut) {
    let Some(rows) = rel_var_rows(cx) else { return };
    out.line(crate::sem::gen::TEST_GUARD);
    out.doc("declared_rel_var_types(): \"holder type|var\" -> the var's declared type, for the relations whose entry names none.");
    out.line("/proc/declared_rel_var_types()");
    out.line("	. = list()");
    for (key, ty) in &rows {
        out.line(format!("	.[{}] = {}", quote(key), ty));
    }
    out.line("#endif");
    out.blank();
}

/// The model's answer for one relation var of [`rel_var_types`]: None without a model, Some(None) for a var that is not a single object.
fn rel_var_type(cx: &GenCx, owner: &str, var: &str) -> Option<Option<String>> {
    let sem = cx.sem()?;
    Some(sem.var_decl(owner, var).filter(|sig| sig.is_object() && !sig.is_list()).map(|sig| sig.declared.clone()))
}

/// [`rel_var_types`]' rows: "holder type|var" -> the var's declared type, for each untyped single relation whose var is an object (None
/// without a model). Each var's type is a lookup ([`GenCx::ask`]).
fn rel_var_rows(cx: &GenCx) -> Option<BTreeMap<String, String>> {
    use std::cell::RefCell;
    if !cx.ask::<bool>(&["model".to_string()]) {
        return None;
    }
    let model = std::cell::Cell::new(true);
    let rows: RefCell<BTreeMap<String, String>> = RefCell::new(BTreeMap::new());
    for m in cx.markers("CAPABILITIES") {
        let Some(owner) = m.args.first().map(|s| s.trim().to_string()) else { continue };
        for a in m.args.iter().skip(1) {
            for name in ["ref_one", "owns_one"] {
                rewrite_calls(a, name, &|args| {
                    let var = args.first().and_then(|v| v.trim().strip_prefix("nameof(").and_then(|s| s.strip_suffix(')')).map(|s| s.trim().to_string()));
                    let typed = args.get(1).is_some_and(|t| split_opt(t).is_none());
                    if let (Some(var), false) = (var, typed) {
                        match cx.ask::<Option<Option<String>>>(&["rel_var_type".to_string(), owner.clone(), var.clone()]) {
                            Some(Some(declared)) => {
                                rows.borrow_mut().insert(format!("{}|{}", owner, var), declared);
                            }
                            Some(None) => {}
                            None => model.set(false),
                        }
                    }
                    String::new()
                });
            }
        }
    }
    model.get().then(|| rows.into_inner())
}

/// The keyed relations the CAPABILITIES lists declare (`ref_one(nameof(v), /type, by = nameof(id))`): the type the holder finds and the id var both
/// sides carry. A type is a keyed target whichever side builds its table first, so the table of a target built before any holder's (a door
/// placed before its button) must already know its key: the engine reads this list once, ahead of the first table.
fn keyed_targets(cx: &GenCx, out: &mut GenOut) {
    use std::cell::RefCell;
    let rows: RefCell<BTreeMap<String, (String, bool)>> = RefCell::new(BTreeMap::new());
    for m in cx.markers("CAPABILITIES") {
        let test_only = crate::sem::gen::test_only(&m.rel);
        for a in m.args.iter().skip(1) {
            for name in ["ref_one", "ref_many"] {
                rewrite_calls(a, name, &|args| {
                    let ty = args.get(1).filter(|t| split_opt(t).is_none()).cloned();
                    // `target_key` names the id var of the target when it differs from the holder's `by`.
                    let named = |name: &str| args.iter().filter_map(|x| split_opt(x)).find(|(k, _)| k == name).map(|(_, v)| v);
                    let by = named("target_key").or_else(|| named("by"));
                    if let (Some(ty), Some(by)) = (ty, by) {
                        let var = by.trim().strip_prefix("nameof(").and_then(|s| s.strip_suffix(')')).unwrap_or(by.trim()).trim();
                        // nameof(/type::var): the target's var, when the holder type has none of that name.
                        let var = var.rsplit("::").next().unwrap_or(var).to_string();
                        rows.borrow_mut().insert(ty.trim().to_string(), (var, test_only));
                    }
                    String::new()
                });
            }
        }
    }
    let rows = rows.into_inner();
    out.doc("declared_keyed_targets(): target type -> the id var a keyed relation (by =) matches it on, read once before the first ownership table.");
    out.line("/proc/declared_keyed_targets()");
    out.line("	. = list()");
    for (ty, (var, test_only)) in &rows {
        if *test_only {
            out.line(crate::sem::gen::TEST_GUARD);
        }
        out.line(format!("	.[{}] = {}", ty, quote(var)));
        if *test_only {
            out.line("#endif");
        }
    }
    out.blank();
}

/// The accessors of the weak references (`ref_one/ref_many(nameof(v), /type, weak = TRUE)`, relations proposal D5): the var holds a handle, so
/// `v()` on the holder type resolves it (weak_get(src.v): the datum or null, or the live members of a many). Generated, so no site writes its own.
fn weak_accessors(cx: &GenCx, out: &mut GenOut) {
    use std::cell::RefCell;
    let rows: RefCell<BTreeMap<(String, String), (Option<String>, bool, bool)>> = RefCell::new(BTreeMap::new());
    for m in cx.markers("CAPABILITIES") {
        let Some(holder) = m.args.first().map(|t| t.trim().to_string()) else { continue };
        let test_only = crate::sem::gen::test_only(&m.rel);
        for a in m.args.iter().skip(1) {
            for name in ["ref_one", "ref_many"] {
                rewrite_calls(a, name, &|args| {
                    let weak = args.iter().filter_map(|x| split_opt(x)).any(|(k, v)| k == "weak" && v.trim() == "TRUE");
                    if !weak {
                        return String::new();
                    }
                    let Some(var) = args.first().and_then(|v| nameof_inner(v.trim())) else { return String::new() };
                    let ty = args.get(1).filter(|t| split_opt(t).is_none()).map(|t| t.trim().to_string()).filter(|t| t.starts_with('/'));
                    rows.borrow_mut().insert((holder.clone(), var), (ty, name == "ref_many", test_only));
                    String::new()
                });
            }
        }
    }
    let rows = rows.into_inner();
    if rows.is_empty() {
        return;
    }
    out.doc("The weak references' accessors (ref_one/ref_many(weak = TRUE)): the var holds a handle; v() reads the live target, or null.");
    for ((holder, var), (ty, many, test_only)) in &rows {
        if *test_only {
            out.line(crate::sem::gen::TEST_GUARD);
        }
        match (many, ty) {
            (false, Some(t)) => out.line(format!("{}/proc/{}() as {}", holder, var, t)),
            (true, _) => out.line(format!("{}/proc/{}() as /list", holder, var)),
            _ => out.line(format!("{}/proc/{}()", holder, var)),
        }
        out.line(format!("\treturn weak_get(src.{})", var));
        if *test_only {
            out.line("#endif");
        }
    }
    out.blank();
}

/// The declarations of the files in one half of the tree: the engine and the game (`test_only` false), or the test fixtures.
fn section(cx: &GenCx, out: &mut GenOut, caps: &[Cap], globals: &BTreeSet<String>, statics: &BTreeSet<String>, test_only: bool) {
    let in_half = |rel: &str| crate::sem::gen::test_only(&rel) == test_only;
        let hooks = capability_hooks(cx);
        let contracts_by_name = capability_param_types(cx);
        let contracts = caps.iter().any(|c| in_half(&c.rel) && c.options.keys().any(|k| k.ends_with("_caps")));
        {
            out.line(if test_only {"/proc/test_cap_contracts_present()"} else {"/proc/game_cap_contracts_present()"});
            out.line(if contracts {"\treturn TRUE"} else {"\treturn FALSE"});
        }
        // Capabilities: the datum's param vars, the constructor, the registration row.
        for cap in caps.iter().filter(|c| in_half(&c.rel)) {
            out.doc(format!("{}({}, {}) at {}:{}", if cap.is_def { "CAPABILITY_DEF" } else { "CAPABILITY_TYPE" }, cap.name, cap.id, cap.rel, cap.line));
            if hooks.get(&cap.ty).is_some_and(|row| !row.contains("explicit")) {
                let mut bits = BTreeSet::new();
                let mut ty = cap.ty.as_str();
                while let Some((parent,_)) = ty.rsplit_once('/') {
                    if let Some(row) = hooks.get(ty) {
                        bits.extend(row.iter().filter(|x| x.as_str() != "explicit").cloned());
                    }
                    ty = parent;
                }
                if !bits.is_empty() {
                    out.line(&cap.ty);
                    out.line(format!("\tholder_hooks = {}",bits.into_iter().collect::<Vec<_>>().join(" | ")));
                }
            }
            for (opt, value) in &cap.options {
                if opt == "state_type" {
                    out.line(format!("{}/cap_data_type()",cap.ty));
                    out.line(format!("\treturn {value}"));
                    out.line(format!("/proc/{}_state(datum/activation/A, create = TRUE as num) as {}",cap.name,value));
                    out.line(format!("\tif(!A || A.dead || A.def?.cap_id != {})",cap.id));
                    out.line("\t\treturn null");
                    out.line("\treturn create ? activation_data(A) : A.data");
                } else {
                    out.line(format!("{}/{opt}()",cap.ty));
                    out.line(format!("\tvar/static/list/ids = {value}"));
                    out.line("\treturn ids");
                }
            }
            let contract = |p: &String| contracts_by_name.get(&(cap.name.clone(), p.clone()));
            if !cap.params.is_empty() {
                out.line(&cap.ty);
                for (p, d) in &cap.params {
                    if let Some(d) = d {
                        let annotation = contract(p).map_or_else(String::new, |ty| format!(" //: {ty}"));
                        out.line(format!("\tvar/{} = {}{}", p, one_line(d), annotation));
                    }
                }
            }
            let names: Vec<String> = cap.params.iter().map(|(p, _)| p.clone()).collect();
            let signature: Vec<_> = names.iter().map(|p| {
                let Some(ty) = contract(p) else { return p.clone() };
                if let Err(err) = crate::sem::field_annotation::parse(ty) {
                    out.diag(&cap.rel, cap.line, format!("{}({p}) contract: {err}", cap.name));
                }
                format!("{p} /*: {ty} */")
            }).collect();
            out.line(format!("/proc/{}({}) as {}", cap.name, signature.join(", "), cap.ty));
            out.line(format!("\treturn cap_construct({}, {}, list({}), {})", cap.id, cap.ty, names.join(", "), quote(&names.join(", "))));
            out.line(format!("/datum/capdef_decl/c_{}/spec()", cap.name));
            out.line(format!("\treturn list({}, {}, {}, {}, {}, {})", cap.id, cap.ty, key_expr(&cap.key), cap.stacks.clone().unwrap_or_else(|| "STACK".to_string()), quote(cap.prefix.as_deref().unwrap_or(&cap.name)), quote(&names.join(", "))));
            out.blank();
        }
        // State keys.
        let by_id: BTreeMap<&String, &String> = caps.iter().map(|c| (&c.id, &c.name)).collect();
        for m in cx.markers("cap_keys").filter(|m| in_half(&m.rel)) {
            let Some(cap_id) = m.args.first() else { continue };
            let cap_name = by_id.get(cap_id).map(|n| n.to_string()).unwrap_or_else(|| cap_id.trim_start_matches("CAP_").to_lowercase());
            let mut rows = Vec::new();
            let mut accessors = Vec::new();
            for a in m.args.iter().skip(1) {
                if let Some((k, v)) = split_opt(a) {
                    rows.push(format!("{} = {}", k, one_line(&v)));
                    accessors.push(k);
                }
            }
            out.doc(format!("cap_keys({}) at {}:{}", cap_id, m.rel, m.line));
            out.line(format!("/datum/cap_keys_decl/k_{}/spec()", cap_name));
            out.line(format!("\treturn list({}, list({}))", cap_id, rows.join(", ")));
            for k in accessors {
                out.line(format!("/// The state key {} of {}, read on a holder (a granted capability with several selectors names the selector).", k, cap_name));
                // cap_key_get returns a numeric state bit.
                out.line(format!("/proc/{}_{}(datum/holder, selector as text) as num", cap_name, k.to_lowercase()));
                out.line(format!("\treturn cap_key_get(holder, {}_{}, selector)", up(&cap_name), up(&k)));
            }
            out.blank();
        }
        // Stages, sources, graphs.
        for m in cx.markers("STAGE_DEF").filter(|m| in_half(&m.rel)) {
            if let (Some(g), Some(n)) = (m.args.first(), m.args.get(1)) {
                out.line(format!("/datum/stage_def/{}_{}/spec()", g, n));
                out.line(format!("\treturn list(STAGE_{}_{}, {}, {})", up(g), up(n), quote(g), quote(n)));
            }
        }
        for m in cx.markers("SOURCE_DEF").filter(|m| in_half(&m.rel)) {
            if let Some(n) = m.args.first() {
                out.line(format!("/datum/source_def/{}/spec()", n));
                out.line(format!("\treturn list(SRC_{}, {})", up(n), quote(n)));
            }
        }
        for m in cx.markers("STATE_GRAPH").filter(|m| in_half(&m.rel)) {
            let Some(g) = m.args.first() else { continue };
            let entries: Vec<String> = m.args.iter().skip(1).map(|a| qualify_globals(&one_line(a), globals)).collect();
            out.doc(format!("STATE_GRAPH({}) at {}:{}", g, m.rel, m.line));
            out.line(format!("/datum/graph_decl/g_{}/spec()", g.to_lowercase()));
            out.line(format!("\treturn list({}, {})", g, entries.join(", ")));
        }
        out.blank();
        // CAPABILITIES(T, entries...) and its CAPABILITIES_PART(T, feature) blocks: the type's one declared_entries(), the root's entries first,
        // then each part's by feature name.
        let lists: Vec<&Marker> = cx.markers("CAPABILITIES").filter(|m| in_half(&m.rel)).collect();
        let (groups, problems) = type_blocks(&lists);
        for (rel, line, msg) in problems {
            out.diag(&rel, line, msg);
        }
        for (ty, blocks) in groups {
            let Some(root) = blocks.first().filter(|m| m.part.is_none()).copied() else { continue };
            let ty = ty.as_str();
            out.doc(format!("CAPABILITIES({}) at {}:{}", ty, root.rel, root.line));
            // The block itself is a proc the type defines (not an override), so it has a typed proc path the native compiler and BYOND both
            // resolve: table_of_type() calls each ancestor's block proc with no instance (declared_entries_procs()).
            out.line(format!("{}/declared_entries(list/into /*: list(/datum/entry) */)", ty));
            out.line("\t..(into)");
            out.line(format!("\t{}(into)", block_proc_name(ty)));
            out.blank();
            out.line(format!("{}/proc/{}(list/into /*: list(/datum/entry) */)", ty, block_proc_name(ty)));
            out.line(format!("\tinto += entry_block({}, {}, {})", quote(&root.rel), root.line, ty));
            // table_build() marks the chain it asks for: a block whose table is already compiled is not read, so its constructors are not run again.
            out.line(format!("\tif(declare_block_skipped(into, {}))", ty));
            out.line("\t\treturn");
            for m in blocks {
                if let Some(feature) = &m.part {
                    out.line(format!("\t// part {} at {}:{}", feature, m.rel, m.line));
                }
                emit_block_entries(out, m, ty, caps, globals, statics);
            }
            out.blank();
        }
        lifeform_type_extras(cx, out, &in_half);
}

/// A type's CAPABILITIES blocks, merged: for each type (sorted) the root first, then its CAPABILITIES_PART blocks sorted by feature name (then file,
/// line). A second root, a part with no root, a bad or repeated feature name are problems (file, line, message); the offending block is left out of
/// its type's list so the rest still generates.
pub(crate) fn type_blocks<'a>(markers: &[&'a Marker]) -> (BTreeMap<String, Vec<&'a Marker>>, Vec<(String, u32, String)>) {
    let mut by_type: BTreeMap<String, (Vec<&'a Marker>, Vec<&'a Marker>)> = BTreeMap::new();
    let mut problems = Vec::new();
    for m in markers {
        let Some(ty) = m.args.first() else {
            problems.push((m.rel.clone(), m.line, "CAPABILITIES(T, entries...) needs a type".to_string()));
            continue;
        };
        let e = by_type.entry(ty.clone()).or_default();
        if m.part.is_some() {
            e.1.push(m)
        } else {
            e.0.push(m)
        }
    }
    let mut out: BTreeMap<String, Vec<&'a Marker>> = BTreeMap::new();
    // DM declares each part as the proc `T/proc/__capabilities_part_<feature>()`, and a proc a type declares cannot be declared again by a subtype:
    // a feature name is therefore unique across all types (name it for its type when two types take the same feature: `human_hands`).
    let mut features: BTreeMap<String, (String, String, u32)> = BTreeMap::new();
    for (ty, (mut roots, mut parts)) in by_type {
        roots.sort_by(|a, b| (&a.rel, a.line).cmp(&(&b.rel, b.line)));
        parts.sort_by(|a, b| (a.part.as_deref().unwrap_or(""), &a.rel, a.line).cmp(&(b.part.as_deref().unwrap_or(""), &b.rel, b.line)));
        for w in roots.windows(2) {
            problems.push((w[1].rel.clone(), w[1].line, format!("a second CAPABILITIES list for {} (the first is at {}:{}): one composition root per type; another file adds entries with CAPABILITIES_PART({}, feature)", ty, w[0].rel, w[0].line, ty)));
        }
        let mut list: Vec<&'a Marker> = roots.first().copied().into_iter().collect();
        let mut seen: BTreeMap<String, (String, u32)> = BTreeMap::new();
        for m in parts {
            let feature = m.part.clone().unwrap_or_default();
            let ok = !feature.is_empty() && feature.chars().all(|c| c.is_alphanumeric() || c == '_') && !feature.starts_with(|c: char| c.is_ascii_digit());
            if !ok {
                problems.push((m.rel.clone(), m.line, format!("CAPABILITIES_PART({}, `{}`): the feature is an identifier, CAPABILITIES_PART(T, feature)", ty, feature)));
                continue;
            }
            if roots.is_empty() {
                problems.push((m.rel.clone(), m.line, format!("CAPABILITIES_PART({}, {}) has no root: the type's CAPABILITIES({}) block (in its home file) must exist", ty, feature, ty)));
                continue;
            }
            if let Some((rel, line)) = seen.get(&feature) {
                problems.push((m.rel.clone(), m.line, format!("CAPABILITIES_PART({}, {}) is declared twice (the first is at {}:{}): one part per feature and type", ty, feature, rel, line)));
                continue;
            }
            if let Some((other, rel, line)) = features.get(&feature).filter(|(other, _, _)| *other != ty) {
                problems.push((m.rel.clone(), m.line, format!("CAPABILITIES_PART({}, {}): the feature is already used for {} at {}:{}; a feature name is unique across all types (the DM proc __capabilities_part_{} is declared on the type, and a subtype may not declare it again): name it for its type", ty, feature, other, rel, line, feature)));
                continue;
            }
            features.insert(feature.clone(), (ty.clone(), m.rel.clone(), m.line));
            seen.insert(feature, (m.rel.clone(), m.line));
            list.push(m);
        }
        if !list.is_empty() {
            out.insert(ty, list);
        }
    }
    (out, problems)
}

/// The entries of one block (a root or a part) as the lines of its type's declared_entries(). A part's entries carry their own file in
/// `entry_line`, so a diagnostic names the part's file:line.
fn emit_block_entries(out: &mut GenOut, m: &Marker, ty: &str, caps: &[Cap], globals: &BTreeSet<String>, statics: &BTreeSet<String>) {
    let offsets = arg_offsets(&m.body, &m.args);
    let file_arg = |section: Option<&str>| -> String {
        match (&m.part, section) {
            (None, None) => String::new(),
            (None, Some(s)) => format!(", {}", quote(s)),
            (Some(_), s) => format!(", {}, {}", s.map(quote).unwrap_or_else(|| "null".to_string()), quote(&m.rel)),
        }
    };
    // section(name, "doc") opens a section: the entries after it, to the next section or the block's end, are the type's own
    // entries like any other, and each carries the section's name with its file:line (Explain Type and Interaction print both).
    let mut current: Option<(String, u32, usize)> = None; // name, line, entries so far
    let mut seen_sections: BTreeMap<String, u32> = BTreeMap::new();
    let close_section = |cur: &Option<(String, u32, usize)>, out: &mut GenOut| {
        if let Some((name, line, 0)) = cur {
            out.diag(&m.rel, *line, format!("section({}) of {} has no entries", name, ty));
        }
    };
    for (i, a) in m.args.iter().enumerate().skip(1) {
        if a.is_empty() || is_static_entry(a, statics) {
            continue;
        }
        let line = m.line_at(offsets[i]);
        if is_var_assignment(a) {
            out.diag(&m.rel, line, format!("`{}` is a var assignment inside the CAPABILITIES block of {}: the block holds entries only, so the type's vars would be lost; put the CAPABILITIES block after the type's var lines", one_line(a), ty));
            continue;
        }
        if let Some(parts) = section_parts(a) {
            close_section(&current, out);
            let name = parts.first().map(|p| p.trim().to_string()).unwrap_or_default();
            let ok_name = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit());
            let ok_doc = parts.len() <= 2 && parts.get(1).map(|d| d.trim().starts_with('"')).unwrap_or(true);
            if !(ok_name && ok_doc) {
                out.diag(&m.rel, line, format!("`{}`: a section header is section(name) or section(name, \"doc\") with name an identifier", one_line(a)));
                current = None;
                continue;
            }
            if let Some(first) = seen_sections.insert(name.clone(), line) {
                out.diag(&m.rel, line, format!("section({}) of {} is declared twice (first at line {})", name, ty, first));
            }
            let doc = parts.get(1).map(|d| format!(": {}", one_line(d.trim().trim_matches('"')))).unwrap_or_default();
            out.line(format!("\t// section {}{}", name, doc));
            current = Some((name, line, 0));
            continue;
        }
        match current.as_mut() {
            Some((name, _, n)) => {
                *n += 1;
                out.line(format!("\tinto += entry_line({}{})", line, file_arg(Some(name))));
            }
            None => out.line(format!("\tinto += entry_line({}{})", line, file_arg(None))),
        }
        out.line(format!("\tinto += list({})", entry_text(a, caps, globals)));
    }
    close_section(&current, out);
}

/// Whether a block line is `name = value` (a var override that fell into a CAPABILITIES block) and not an entry call.
fn is_var_assignment(arg: &str) -> bool {
    let t = arg.trim_start();
    let end = t.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(t.len());
    if end == 0 {
        return false;
    }
    let rest = t[end..].trim_start();
    rest.starts_with('=') && !rest.starts_with("==")
}

/// The first argument of a `nameof(x)` text: `x`.
fn nameof_inner(arg: &str) -> Option<String> {
    let t = arg.trim();
    t.strip_prefix("nameof(").and_then(|s| s.strip_suffix(')')).map(|s| s.trim().to_string())
}

/// Whether a type path names an atom (its instances initialize through Initialize(), not New()).
fn is_atom_path(ty: &str) -> bool {
    ["/atom", "/obj", "/mob", "/turf", "/area"].iter().any(|p| ty == *p || ty.starts_with(&format!("{}/", p)))
}

/// The calls a block names, by constructor name (a quick scan: a name followed by `(`, outside strings).
fn block_calls(args: &[String], name: &str) -> Vec<Vec<String>> {
    use std::cell::RefCell;
    let found: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
    for a in args.iter().skip(1) {
        rewrite_calls(a, name, &|inner| {
            found.borrow_mut().push(inner.to_vec());
            String::new()
        });
    }
    found.into_inner()
}

/// The lifecycle forms (code/engine/lifeforms/) a type's block needs the generator for:
/// - a non-atom type whose block names a form (a type-level every() is one: lifeform_datum_new() arms it; so is factors(), whose table lifeform_datum_new() puts on the entity its relation names; after_init() is one too: lifeform_datum_new() takes the make() record that arms it), or an owns_one/owns_many with starts =, gets `lifeform_declared = TRUE`, so /datum/New() runs it;
///
/// A type whose block names click_on(), double_click_on(), drag_onto(), drag_over(), hover() or tooltip() gets NO native override: BYOND's mouse
/// callbacks are overridden only in code/engine/kernel/entry.dm, and the input resolver finds the declared entry in the type tables when the event
/// resolves (the `mouse_override` lint rejects any other definition).
fn lifeform_type_extras(cx: &GenCx, out: &mut GenOut, in_half: &dyn Fn(&str) -> bool) {
    const FORMS: &[&str] = &["rolls", "preset", "param", "built_from", "registry", "radio_listen", "per_type", "variants", "initial_contents", "knows", "starts_as", "derives", "lives_while", "on_ending", "modes", "every", "keeps_if", "setup", "name_prefix", "factors", "after_init"];
    let lists: Vec<&Marker> = cx.markers("CAPABILITIES").filter(|m| in_half(&m.rel)).collect();
    let (groups, _) = type_blocks(&lists);
    for (ty, blocks) in groups {
        let ty = ty.trim();
        // A type's blocks (root and parts) are one declaration: the flag is written once.
        let Some(m) = blocks.iter().copied().find(|m| {
            FORMS.iter().any(|f| !block_calls(&m.args, f).is_empty())
                || [("owns_one", "starts"), ("owns_many", "starts"), ("hud_element", "when"), ("hud_element", "when_proc")].iter().any(|(owns, key)| block_calls(&m.args, owns).iter().any(|a| a.iter().any(|x| split_opt(x).map(|(k, _)| k == *key).unwrap_or(false))))
        }) else { continue };
        if !is_atom_path(ty) && ty.starts_with("/datum") {
            out.doc(format!("{} declares a lifecycle form ({}:{}): /datum/New() runs it.", ty, m.rel, m.line));
            out.line(ty);
            out.line("\tlifeform_declared = TRUE");
        }
    }
}

/// A generated writer can only accept values admitted by its field. Read
/// explicit source contracts first so paths, unions and element types survive.
pub(super) fn field_contract(cx: &GenCx, sig: &crate::sem::VarSig) -> Option<String> {
    let line = cx.tree.get(&sig.file).map(|f| f.line(sig.line as usize)).unwrap_or("");
    if let Some(text) = crate::sem::field_annotation::annotation_text(line) {
        let ann = crate::sem::field_annotation::parse(text).ok()?;
        if !text.contains("*/") && !text.contains("/*")
            && !ann.ty.non_null().iter().any(|a| matches!(a, crate::sem::field_annotation::Alt::Any))
        {
            return Some(text.to_owned());
        }
    }
    if !sig.as_kind.is_empty() { return Some(sig.as_kind.into()); }
    if let Some(element) = sig.declared.strip_prefix("/list/") {
        return Some(format!("list(/{element})"));
    }
    if sig.declared.is_empty() || sig.is_list() || sig.declared == "/alist" { return None; }
    Some(sig.declared.clone())
}

/// Shared constructor names combine their owners' types. Merge parsed
/// alternatives so text + text|null stays valid, preserving nested unions.
fn make_contract(values: &BTreeSet<String>) -> Option<String> {
    use crate::sem::field_annotation::{parse, spelling, Ty};
    if values.len() == 1 {
        return values.first().cloned();
    }
    let mut union = Ty(Vec::new());
    for value in values {
        for alt in parse(value).ok()?.ty.0 {
            if !union.0.contains(&alt) {
                union.0.push(alt);
            }
        }
    }
    spelling(&union)
}

/// make(type, at =, by =, parts =, name = value...) and make_args(name = value...): their named parameters are every name a param() declares,
/// so DM checks a call's names; the bodies are the engine's (code/engine/lifeforms/params.dm). `analyze` checks each call against the made type.
fn make_procs(cx: &GenCx, out: &mut GenOut) {
    const RESERVED: &[&str] = &["type", "at", "by", "parts", "given", "src", "usr", "args"];
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut types: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for m in cx.markers("CAPABILITIES") {
        for call in block_calls(&m.args, "param") {
            let Some(first) = call.first() else { continue };
            let Some(name) = nameof_inner(first) else {
                out.diag(&m.rel, m.line, format!("param({}): the var is nameof(var)", first));
                continue;
            };
            if RESERVED.contains(&name.as_str()) {
                out.diag(&m.rel, m.line, format!("param(nameof({})): `{}` is one of make()'s own parameters; rename the var", name, name));
                continue;
            }
            if let Some(owner) = m.args.first() {
                if let Some(contract) = cx.ask::<Option<String>>(&["field_contract".into(), owner.trim().into(), name.clone()]) {
                    types.entry(name.clone()).or_default().insert(contract);
                }
            }
            names.insert(name);
        }
    }
    let params: Vec<String> = names.iter().map(|n| {
        let Some(contract) = types.get(n).and_then(make_contract) else { return format!("{n} = MAKE_UNSET"); };
        format!("{n} /*: {contract} */ = MAKE_UNSET")
    }).collect();
    let tail = if params.is_empty() { String::new() } else { format!(", {}", params.join(", ")) };
    out.doc("make(type, at =, by =, parts =, name = value...): a new instance with its params set before init (code/engine/lifeforms/params.dm).");
    out.line(format!("/proc/make(type /*: path */, at /*: /atom */ = null, by /*: /datum */ = null, parts /*: list(/obj/item) */ = null{}) as /datum", tail));
    out.line("\tvar/list/given = list()");
    for n in &names {
        out.line(format!("\tif({} != MAKE_UNSET)", n));
        out.line(format!("\t\tgiven[{}] = {}", quote(n), n));
    }
    out.line("\treturn make_build(type, at, by, parts, given)");
    out.doc("make_args(name = value...): the params of what a starts = makes (OWNER is the holder).");
    out.line(format!("/proc/make_args({}) as /datum/make_args", params.join(", ")));
    out.line("\tvar/list/given = list()");
    for n in &names {
        out.line(format!("\tif({} != MAKE_UNSET)", n));
        out.line(format!("\t\tgiven[{}] = {}", quote(n), n));
    }
    out.line("\treturn make_args_build(given)");
    out.blank();
}

/// The arguments of a `section(...)` header entry, or None when the entry is not one.
fn section_parts(entry: &str) -> Option<Vec<String>> {
    let t = entry.trim();
    let rest = t.strip_prefix("section")?.trim_start();
    if !rest.starts_with('(') {
        return None;
    }
    let open = t.len() - rest.len();
    let close = matching_paren(t, open)?;
    if !t[close + 1..].trim().is_empty() {
        return None;
    }
    Some(split_args(&t[open + 1..close]))
}

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(Ids));
    reg.push(Box::new(Declare));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sem::gen::render;
    use crate::tree::{SourceFile, Tree};
    use std::path::Path;

    #[test]
    fn make_contract_merges_overlapping_alternatives() {
        let types = BTreeSet::from(["text".into(), "text|null".into(), "text|list(num|text)".into()]);
        assert_eq!(make_contract(&types).as_deref(), Some("text|list(num|text)|null"));
    }

    fn gen(files: Vec<(&str, &str)>) -> (String, String, Vec<String>) {
        let tree = Tree::from_files(files.into_iter().map(|(r, t)| SourceFile::from_text(r, t)).collect());
        let cx = GenCx::new(&tree, Path::new("."));
        let (ids, d1) = render(&Ids, &cx);
        let (decl, d2) = render(&Declare, &cx);
        let diags = d1.into_iter().chain(d2).map(|d| d.msg).collect();
        (ids, decl, diags)
    }

    #[test]
    fn capability_metadata_uses_real_callbacks_and_guards_state() {
        let (_, text, diagnostics) = gen(vec![("code/library/widget.dm", r#"
CAPABILITY_TYPE(widget, CAP_WIDGET, /datum/capability/widget, key = NONE, state_type = /datum/cap_data/widget, requires_caps = list(CAP_A), conflicts_caps = list(CAP_B))
/datum/capability/widget/on_holder_init(datum/act/eval/A)
    return
/datum/capability/widget/on_holder_destroy(datum/act/eval/A)
    return
"#)]);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(text.contains("holder_hooks = HOLDER_HOOK_DESTROY | HOLDER_HOOK_INIT"));
        assert!(text.contains("proc/widget_state(datum/activation/A, create = TRUE as num) as /datum/cap_data/widget"));
        assert!(text.contains("A.dead || A.def?.cap_id != CAP_WIDGET"));
        assert!(text.contains("var/static/list/ids = list(CAP_A)"));
        assert!(text.contains("var/static/list/ids = list(CAP_B)"));
        assert!(text.contains("/proc/widget() as /datum/capability/widget"));
    }

    #[test]
    fn bad_capability_schema_fails_at_the_declaration() {
        let (_, _, errors) = gen(vec![("code/library/bad.dm", r#"
CAPABILITY_TYPE(widget, CAP_WIDGET, /datum/capability/widget, key = NONE, state_type = /obj, conflicts_caps = TRUE, cost = 0, cost = 1)
"#)]);
        for field in ["state_type", "conflicts_caps", "duplicate parameter cost"] {
            assert!(errors.iter().any(|d| d.contains(field)), "{errors:?}");
        }
    }

    const SRC: &str = r#"
#define CAP_HAND 5
STAT(/obj/machinery, operable, ALL)
STAT(/mob/living, stun, MAX, units = LIFE_CYCLE)
SOURCE_DEF(vv)
STAGE_DEF(door, frame)
STATE_GRAPH(GRAPH_DOOR, start(STAGE_DOOR_FRAME))
CAPABILITY_TYPE(widget, CAP_WIDGET, /datum/capability/widget, key = label, stacks = BEST(power), label = "main", power = 1)
CAPABILITY_DEF(cover, CAP_HAND)
cap_keys(CAP_WIDGET, ARMED = null, LIT = null)
CAPABILITIES(/obj/thing, \
	widget("a", power = 2), \
	link(/obj/thing::partner, /obj/thing::partner), \
	configure(CAP_WIDGET, "a", power = 9), \
	when(nameof(armed), contributes(STAT_OPERABLE, FALSE)))
"#;

    #[test]
    fn ids_come_from_the_markers_and_leave_hand_defines_alone() {
        let (ids, _, diags) = gen(vec![("code/a.dm", SRC)]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert!(ids.contains("#define STAT_OPERABLE 100001"), "{}", ids);
        assert!(ids.contains("#define STAT_STUN 100002"), "{}", ids);
        assert!(ids.contains("#define STATUS_STUN STAT_STUN"));
        assert!(ids.contains("#define STAT_STUN_IMMUNE STAT_IMMUNE(STAT_STUN)"));
        assert!(ids.contains("#define CAP_WIDGET 300"));
        assert!(!ids.contains("#define CAP_HAND"), "a hand-written define is not repeated");
        assert!(ids.contains("#define SRC_VV 1"));
        assert!(ids.contains("#define STAGE_DOOR_FRAME 1"));
        assert!(ids.contains("#define GRAPH_DOOR 1"));
        assert!(ids.contains("#define WIDGET_ARMED CAPKEY_ID(CAP_WIDGET, 1)"));
        assert!(ids.contains("#define WIDGET_LIT CAPKEY_ID(CAP_WIDGET, 2)"));
    }

    #[test]
    fn lifecycle_forms_get_make_a_datum_flag_and_no_native_input_override() {
        let src = "CAPABILITIES(/datum/req, \\\n\tparam(nameof(charge), int()), \\\n\trolls(nameof(x), range_of(1, 2)))\nCAPABILITIES(/obj/screen_thing, \\\n\tclick_on(PROC_REF(clicked)), \\\n\tdrag_over(PROC_REF(dragged)), \\\n\ttooltip(PROC_REF(tip)))\n";
        let (_, decl, diags) = gen(vec![("code/a.dm", src)]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert!(decl.contains("/proc/make(type /*: path */, at /*: /atom */ = null, by /*: /datum */ = null, parts /*: list(/obj/item) */ = null, charge = MAKE_UNSET) as /datum"), "{}", decl);
        assert!(decl.contains("/proc/make_args(charge = MAKE_UNSET) as /datum/make_args"), "{}", decl);
        assert!(decl.contains("/datum/req\n\tlifeform_declared = TRUE"), "{}", decl);
        for native in ["Click", "DblClick", "MouseDrop", "MouseDrag", "MouseEntered", "MouseExited"] {
            assert!(!decl.contains(&format!("/obj/screen_thing/{}(", native)), "no native mouse override is generated for a declared input ({}): {}", native, decl);
        }
        assert!(!decl.contains("input_declared"), "{}", decl);
        assert!(!decl.contains("/obj/screen_thing\n\tlifeform_declared"), "an atom runs its forms from Initialize()");
    }

    #[test]
    fn a_plain_datum_after_init_gets_the_datum_flag() {
        let src = "CAPABILITIES(/datum/ripens, \
	after_init(0, then(PROC_REF(ripe))))
CAPABILITIES(/obj/ripens, \
	after_init(0, then(PROC_REF(ripe))))
";
        let (_, decl, diags) = gen(vec![("code/a.dm", src)]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert!(decl.contains("/datum/ripens\n\tlifeform_declared = TRUE"), "lifeform_datum_new() takes the make() record that arms it: {}", decl);
        assert!(!decl.contains("/obj/ripens\n\tlifeform_declared"), "an atom arms it when its Initialize() returns");
    }

    #[test]
    fn capabilities_get_a_constructor_a_row_and_param_vars() {
        let (_, decl, diags) = gen(vec![("code/a.dm", SRC)]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert!(decl.contains("/datum/capability/widget\n\tvar/label = \"main\"\n\tvar/power = 1\n"), "{}", decl);
        assert!(decl.contains("/proc/widget(label, power)"));
        assert!(decl.contains("return cap_construct(CAP_WIDGET, /datum/capability/widget, list(label, power), \"label, power\")"));
        assert!(decl.contains("return list(CAP_WIDGET, /datum/capability/widget, \"label\", BEST(power), \"widget\", \"label, power\")"));
        assert!(decl.contains("/datum/capdef_decl/c_cover/spec()"));
        assert!(decl.contains("/datum/capability/def/cover"), "a DEF's datum type is /datum/capability/def/<name>");
    }

    #[test]
    fn a_capabilities_list_becomes_declared_entries_with_a_line_per_entry() {
        let (_, decl, _) = gen(vec![("code/a.dm", SRC)]);
        assert!(decl.contains("/obj/thing/declared_entries(list/into /*: list(/datum/entry) */)\n\t..(into)\n\tdeclared_block_obj_thing(into)"), "{}", decl);
        assert!(decl.contains("/obj/thing/proc/declared_block_obj_thing(list/into /*: list(/datum/entry) */)\n\tinto += entry_block(\"code/a.dm\", 11, /obj/thing)"), "{}", decl);
        assert!(decl.contains("into += entry_line(12)\n\tinto += list(global.widget(\"a\", power = 2))"), "{}", decl);
        assert!(decl.contains("entry_link(\"/obj/thing::partner\", \"/obj/thing::partner\")"), "link is rewritten: {}", decl);
        assert!(decl.contains("configure(global.widget(\"a\", power = 9))"), "configure(CAP_X, ...) is rewritten to the constructor: {}", decl);
        assert!(decl.contains("when(nameof(armed), contributes(STAT_OPERABLE, FALSE))"));
        assert!(decl.contains("into += entry_line(13)
	into += list(entry_link("), "every entry keeps its own line: {}", decl);
    }

    #[test]
    fn a_sparse_link_end_is_an_expression_not_text() {
        let block = "CAPABILITIES(/obj/thing)
	links(LINK_END(/obj/thing, LK_ONE), LINK_END(/obj/thing, LK_TWO), sparse = TRUE, holds_while = PROC_REF(x))
";
        let (_, decl, diags) = gen(vec![("code/a.dm", block)]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert!(decl.contains("entry_link(LINK_END(/obj/thing, LK_ONE), LINK_END(/obj/thing, LK_TWO), sparse = TRUE"), "{}", decl);
    }

    #[test]
    fn the_block_form_generates_what_the_legacy_list_does() {
        let bs = char::from(92u8);
        let legacy = format!("CAPABILITIES(/obj/thing, {bs}
	wall(1, 2), {bs}
	link(/obj/thing::partner, /obj/thing::partner), {bs}
	on_change(nameof(terminal.charge), ANY,
		then(PROC_REF(x))))
");
        let block = "CAPABILITIES(/obj/thing)
	wall(1, 2)
	links(/obj/thing::partner, /obj/thing::partner)
	on_change(nameof(terminal.charge), ANY,
		then(PROC_REF(x)))
";
        let (_, a, da) = gen(vec![("code/a.dm", legacy.as_str())]);
        let (_, b, db) = gen(vec![("code/a.dm", block)]);
        assert!(da.is_empty() && db.is_empty(), "{:?} {:?}", da, db);
        assert_eq!(a, b, "the same entries, the same lines");
        assert!(b.contains("entry_link(\"/obj/thing::partner\", \"/obj/thing::partner\")"), "{}", b);
        assert!(b.contains("on_change(\"terminal.charge\", ANY"), "{}", b);
    }

    #[test]
    fn one_extend_carries_every_part_of_its_key() {
        let (_, decl, diags) = gen(vec![("code/a.dm", "CAPABILITIES(/obj/thing)
	extend(\"construction.undo:x\", when(COVER_OPEN), priority(above(\"panel.open\")), needs(req(PROC_REF(y))))
")]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert!(decl.contains("extend(\"construction.undo:x\", when(COVER_OPEN), priority(above(\"panel.open\")), needs(req(PROC_REF(y))))"), "{}", decl);
        assert_eq!(decl.matches("extend(").count(), 1, "one entry for the key: {}", decl);
    }

    #[test]
    fn a_second_capabilities_list_for_a_type_is_reported() {
        let (_, _, diags) = gen(vec![("code/a.dm", "CAPABILITIES(/obj/x, a())\nCAPABILITIES(/obj/x, b())\n")]);
        assert_eq!(diags.len(), 1, "{:?}", diags);
        assert!(diags[0].contains("second CAPABILITIES list for /obj/x"), "{}", diags[0]);
    }

    const ROOT: &str = "CAPABILITIES(/obj/x)\n\twall(1)\n";

    #[test]
    fn parts_merge_into_the_one_declared_entries_root_first_then_by_feature() {
        let (_, decl, diags) = gen(vec![
            ("code/z.dm", "CAPABILITIES_PART(/obj/x, zed)\n\twall(30)\n"),
            ("code/a.dm", "CAPABILITIES_PART(/obj/x, beta)\n\twall(20)\n\tsection(s, \"doc\")\n\twall(21)\n"),
            ("code/m.dm", ROOT),
            ("code/b.dm", "CAPABILITIES_PART(/obj/x, alpha)\n\twall(10)\n"),
        ]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert_eq!(decl.matches("/obj/x/declared_entries(").count(), 1, "{}", decl);
        let at = |needle: &str| decl.find(needle).unwrap_or_else(|| panic!("{} missing in {}", needle, decl));
        let order = [at("list(wall(1))"), at("list(wall(10))"), at("list(wall(20))"), at("list(wall(21))"), at("list(wall(30))")];
        assert!(order.windows(2).all(|w| w[0] < w[1]), "root, then alpha, beta, zed: {}", decl);
        // The root's entries keep the block's own file; a part's entry names its file (and section) itself.
        assert!(decl.contains("into += entry_line(2)\n\tinto += list(wall(1))"), "{}", decl);
        assert!(decl.contains("into += entry_line(2, null, \"code/b.dm\")\n\tinto += list(wall(10))"), "{}", decl);
        assert!(decl.contains("into += entry_line(4, \"s\", \"code/a.dm\")\n\tinto += list(wall(21))"), "{}", decl);
        assert!(decl.contains("// part alpha at code/b.dm:1"), "{}", decl);
        assert_eq!(decl.matches("entry_block(").count(), 1, "one block per type: {}", decl);
    }

    #[test]
    fn the_merge_is_the_same_whatever_order_the_files_come_in() {
        let files = vec![("code/m.dm", ROOT), ("code/a.dm", "CAPABILITIES_PART(/obj/x, a)\n\twall(2)\n"), ("code/b.dm", "CAPABILITIES_PART(/obj/x, b)\n\twall(3)\n")];
        let mut rev = files.clone();
        rev.reverse();
        assert_eq!(gen(files).1, gen(rev).1);
    }

    #[test]
    fn a_part_needs_a_root_and_a_unique_identifier_feature() {
        let (_, _, diags) = gen(vec![("code/a.dm", "CAPABILITIES_PART(/obj/x, f)\n\twall(1)\n")]);
        assert!(diags.iter().any(|d| d.contains("has no root")), "{:?}", diags);
        let (_, _, diags) = gen(vec![("code/m.dm", ROOT), ("code/a.dm", "CAPABILITIES_PART(/obj/x, f)\n\twall(1)\n"), ("code/b.dm", "CAPABILITIES_PART(/obj/x, f)\n\twall(2)\n")]);
        assert_eq!(diags.len(), 1, "{:?}", diags);
        assert!(diags[0].contains("declared twice") && diags[0].contains("code/a.dm:1"), "{}", diags[0]);
        let (_, _, diags) = gen(vec![("code/m.dm", ROOT), ("code/a.dm", "CAPABILITIES_PART(/obj/x, \"f\")\n\twall(1)\n")]);
        assert!(diags.iter().any(|d| d.contains("the feature is an identifier")), "{:?}", diags);
        let (_, _, diags) = gen(vec![("code/m.dm", ROOT), ("code/a.dm", "CAPABILITIES_PART(/obj/x)\n\twall(1)\n")]);
        assert!(diags.iter().any(|d| d.contains("the feature is an identifier")), "{:?}", diags);
    }

    #[test]
    fn a_feature_name_is_unique_across_types() {
        let (_, _, diags) = gen(vec![("code/m.dm", ROOT), ("code/n.dm", "CAPABILITIES(/obj/y)\n\twall(1)\n"), ("code/a.dm", "CAPABILITIES_PART(/obj/x, f)\n\twall(2)\n"), ("code/b.dm", "CAPABILITIES_PART(/obj/y, f)\n\twall(3)\n")]);
        assert_eq!(diags.len(), 1, "{:?}", diags);
        assert!(diags[0].contains("unique across all types") && diags[0].contains("code/a.dm:1"), "{}", diags[0]);
    }

    #[test]
    fn a_diagnostic_inside_a_part_names_the_parts_file() {
        let (_, _, diags) = gen(vec![("code/m.dm", ROOT), ("code/p.dm", "CAPABILITIES_PART(/obj/x, f)\n\twall(1)\n\tpixel_x = -16\n")]);
        assert!(diags.iter().any(|d| d.contains("var assignment") && d.contains("/obj/x")), "{:?}", diags);
    }

    #[test]
    fn subtypes_declare_their_own_block_and_the_parts_stay_with_their_type() {
        let (_, decl, diags) = gen(vec![("code/m.dm", ROOT), ("code/p.dm", "CAPABILITIES_PART(/obj/x, f)\n\twall(2)\n"), ("code/s.dm", "CAPABILITIES(/obj/x/sub)\n\twall(3)\n")]);
        assert!(diags.is_empty(), "{:?}", diags);
        let sub = decl.find("/obj/x/sub/declared_entries(").expect("sub proc");
        let base = decl.find("/obj/x/declared_entries(").expect("base proc");
        assert!(decl[base..sub].contains("wall(2)") && !decl[sub..].contains("wall(2)"), "{}", decl);
        assert!(decl[sub..].contains("\t..(into)"), "the subtype chains to its parent's merged entries: {}", decl);
    }

    #[test]
    fn parts_add_static_entries_to_the_types_one_row() {
        let src = "STATIC_ENTRY(loot)\nSTATIC_ENTRY(map_resolver)\nCAPABILITIES(/obj/x)\n\tloot(table = list(1))\n";
        let (_, decl, diags) = gen(vec![("code/m.dm", src), ("code/p.dm", "CAPABILITIES_PART(/obj/x, f)\n\tmap_resolver(GLOBAL_PROC_REF(x))\n")]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert_eq!(decl.matches("procs?[/obj/x] = /obj/x/proc/declared_block_obj_x").count(), 1, "{}", decl);
        let row = decl.lines().find(|line| line.contains("global.loot(table = list(1))")).expect("root entry");
        assert!(row.contains("global.map_resolver(GLOBAL_PROC_REF(x))"), "{}", row);
    }

    #[test]
    fn on_change_paths_become_text() {
        let (_, decl, diags) = gen(vec![("code/a.dm", "CAPABILITIES(/obj/thing, \
	on_change(nameof(terminal.charge), ANY, then(PROC_REF(x))), \
	on_change(nameof(on), ENTER, then(PROC_REF(y))))
")]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert!(decl.contains("on_change(\"terminal.charge\", ANY"), "{}", decl);
        assert!(decl.contains("on_change(nameof(on), ENTER"), "a plain nameof stays: {}", decl);
    }

    #[test]
    fn a_section_groups_the_entries_after_it_and_names_them() {
        let (_, decl, diags) = gen(vec![("code/a.dm", "CAPABILITIES(/obj/thing)
	wall(1, 2)

	section(controls, \"The window and its buttons.\")
	interface(\"Thing\")
	op(\"press\", ui_act(), then(PROC_REF(pressed)))
	section(rules)
	extend(\"press\", needs(req_operable()))
")]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert!(decl.contains("\tinto += entry_line(2)\n\tinto += list(wall(1, 2))"), "an entry before any section has none: {}", decl);
        assert!(decl.contains("\t// section controls: The window and its buttons.\n\tinto += entry_line(5, \"controls\")\n\tinto += list(interface(\"Thing\"))"), "{}", decl);
        assert!(decl.contains("into += entry_line(6, \"controls\")\n\tinto += list(op(\"press\", ui_act(), then(PROC_REF(pressed))))"), "PROC_REF stays: the entries are the type's own: {}", decl);
        assert!(decl.contains("\t// section rules\n\tinto += entry_line(8, \"rules\")"), "{}", decl);
        assert!(!decl.contains("section("), "the header is no entry: {}", decl);
    }

    #[test]
    fn a_var_assignment_in_a_block_is_reported() {
        let (_, _, diags) = gen(vec![("code/a.dm", "CAPABILITIES(/obj/thing)
	wall(1, 2)
	pixel_x = -16
")]);
        assert!(diags.iter().any(|d| format!("{:?}", d).contains("var assignment")), "{:?}", diags);
    }

    #[test]
    fn bad_sections_are_reported() {
        let (_, _, diags) = gen(vec![("code/a.dm", "CAPABILITIES(/obj/thing)
	section(a)
	section(\"b\")
	wall(1)
	section(c, 12)
	section(d)
	wall(2)
	section(d)
	wall(3)
")]);
        let all = diags.join("\n");
        assert!(all.contains("section(a) of /obj/thing has no entries"), "{}", all);
        assert!(all.contains("`section(\"b\")`: a section header is"), "{}", all);
        assert!(all.contains("`section(c, 12)`"), "{}", all);
        assert!(all.contains("section(d) of /obj/thing is declared twice"), "{}", all);
    }

    #[test]
    fn static_entries_leave_the_instance_chain_for_a_registry() {
        let src = "STATIC_ENTRY(loot)
CAPABILITIES(/obj/random/x)
	loot(table = list(/obj/a = 2))
	wall(1, 2)
CAPABILITIES(/obj/random/x/y)
	configure(loot(chance = 5))
";
        let (_, decl, diags) = gen(vec![("code/a.dm", src)]);
        assert!(diags.is_empty(), "{:?}", diags);
        assert!(decl.contains("/proc/declared_static_block_procs()
	var/static/list/procs
	if(!procs)
		procs = list()
		declared_static_block_procs_part1(procs)
	return procs"), "{}", decl);
        assert!(decl.contains("	procs[/obj/random/x] = /obj/random/x/proc/declared_static_obj_random_x"), "{}", decl);
        assert!(decl.contains("/obj/random/x/proc/declared_static_obj_random_x()
	return list(\"code/a.dm\", 2, list(entry_line(3), global.loot(table = list(/obj/a = 2))))"), "{}", decl);
        assert!(decl.contains("/obj/random/x/y/proc/declared_static_obj_random_x_y()
	return list(\"code/a.dm\", 5, list(entry_line(6), configure(global.loot(chance = 5))))"), "{}", decl);
        assert!(!decl.contains("into += list(global.loot"), "a static entry is not in the instance chain: {}", decl);
        assert!(!decl.contains("configure(global.loot(chance = 5))
	into"), "{}", decl);
        assert!(decl.contains("into += list(wall(1, 2))"), "an ordinary entry stays: {}", decl);
    }

    #[test]
    fn option_splitting_and_key_forms() {
        assert_eq!(split_opt("key = name"), Some(("key".into(), "name".into())));
        assert_eq!(split_opt("a == b"), None);
        assert_eq!(key_expr(&Some("name".into())), "\"name\"");
        assert_eq!(key_expr(&Some("NONE".into())), "NONE");
        assert_eq!(key_expr(&None), "NONE");
    }
}
