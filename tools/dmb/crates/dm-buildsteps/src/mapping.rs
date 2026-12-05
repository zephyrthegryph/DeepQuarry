//! `fluffstation.mapping.dme` and `maps/~mapping/variant_stubs.dm` (tools/build/gen_mapping_dme.py), byte for byte.
//!
//! What is read: the variant registry (`code/content/variants/variant_tables.dm`), the rows of every variant table (files under
//! `code/` that name `variants_`), the type paths the census declares under a registered family (every `.dm` file under
//! `code/` but `code/tests/`; only a declared `/family/key` drops a stub), and `fluffstation.dme`. Each file's rows and declared
//! family members are kept by stat in the facts store, so an edit reads only the edited file.

use crate::census;
use crate::py;
use crate::store::{Store, TableRows};
use crate::tree::Tree;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

pub const REGISTRY: &str = "code/content/variants/variant_tables.dm";
pub const STUBS: &str = "maps/~mapping/variant_stubs.dm";
pub const MAPPING_DME: &str = "fluffstation.mapping.dme";

struct Res {
    reg_line: Regex,
    table_start: Regex,
    row: Regex,
    pair: Regex,
    ident: Regex,
}

fn res() -> &'static Res {
    static R: OnceLock<Res> = OnceLock::new();
    R.get_or_init(|| Res {
        reg_line: Regex::new(r#"^\t(/[\w/]+) = "(variants_\w+)","#).unwrap(),
        table_start: Regex::new(r"^GLOBAL_LIST_INIT\((variants_\w+), *list\(").unwrap(),
        row: Regex::new(r#"^\t"([^"]+)" = list\((.*)\),\s*$"#).unwrap(),
        pair: Regex::new(r#"(?s)^"([A-Za-z_]\w*)"\s*=\s*(.+)$"#).unwrap(),
        ident: Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").unwrap(),
    })
}

/// `check_variants.load_registry`: family parent -> table name.
pub fn load_registry(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = std::fs::read_to_string(root.join(REGISTRY)).map_err(|e| format!("{REGISTRY}: {e}"))?;
    let text = py::universal(text);
    let mut parents = BTreeMap::new();
    for line in text.split_inclusive('\n') {
        if let Some(m) = res().reg_line.captures(line) {
            parents.insert(m[1].to_string(), m[2].to_string());
        }
    }
    Ok(parents)
}

/// `gen_mapping_dme.split_top`: split on commas outside quotes and brackets.
fn split_top(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut parts: Vec<String> = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let mut depth = 0i64;
    let mut in_s: Option<u8> = None;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = in_s {
            cur.push(c);
            if c == b'\\' {
                if let Some(&d) = b.get(i + 1) {
                    cur.push(d);
                }
                i += 2;
                continue;
            }
            if c == q {
                in_s = None;
            }
        } else if c == b'"' || c == b'\'' {
            in_s = Some(c);
            cur.push(c);
        } else if matches!(c, b'(' | b'[' | b'{') {
            depth += 1;
            cur.push(c);
        } else if matches!(c, b')' | b']' | b'}') {
            depth -= 1;
            cur.push(c);
        } else if c == b',' && depth == 0 {
            parts.push(py::strip(&String::from_utf8_lossy(&cur)).to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
        i += 1;
    }
    let last = String::from_utf8_lossy(&cur).into_owned();
    if !py::strip(&last).is_empty() {
        parts.push(py::strip(&last).to_string());
    }
    parts
}

/// `gen_mapping_dme.table_rows` of one file's text.
pub fn table_rows(text: &str) -> Vec<TableRows> {
    let r = res();
    let mut out: Vec<TableRows> = Vec::new();
    let mut cur: Option<usize> = None;
    for line in text.split_inclusive('\n') {
        if let Some(m) = r.table_start.captures(line) {
            let name = m[1].to_string();
            let at = out.iter().position(|(n, _)| *n == name).unwrap_or_else(|| {
                out.push((name, Vec::new()));
                out.len() - 1
            });
            cur = Some(at);
            continue;
        }
        if cur.is_some() && line.starts_with("))") {
            cur = None;
            continue;
        }
        let Some(at) = cur else { continue };
        let Some(row) = r.row.captures(line.trim_end_matches('\n')) else { continue };
        let mut pairs = Vec::new();
        for part in split_top(&row[2]) {
            if let Some(v) = r.pair.captures(&part) {
                pairs.push((v[1].to_string(), py::strip(&v[2]).to_string()));
            }
        }
        out[at].1.push((row[1].to_string(), pairs));
    }
    out
}

pub struct Output {
    pub stubs: String,
    pub mapping: String,
    pub count: usize,
}

pub fn build(root: &Path, tree: &mut Tree, store: &mut Store) -> Result<Output, String> {
    let parents = load_registry(root)?;
    let parent_set: HashSet<&str> = parents.keys().map(String::as_str).collect();
    store.set_registry(&parents.keys().cloned().collect::<Vec<_>>().join("\n"));
    let entries = tree.dm(root, "code").to_vec();
    let mut rows: HashMap<String, HashMap<String, Vec<(String, String)>>> = HashMap::new();
    let mut declared: HashSet<String> = HashSet::new();
    // The files whose facts are missing are read in parallel (a cold store reads all of code/).
    let mut todo: Vec<(usize, bool, bool)> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        let facts = store.facts(&e.rel, e.size, e.mtime_ns);
        let need_rows = facts.rows.is_none();
        let need_census = !e.rel.starts_with("code/tests/") && facts.census.is_none();
        if need_rows || need_census {
            todo.push((i, need_rows, need_census));
        }
    }
    use rayon::prelude::*;
    let computed: Vec<(usize, Option<(bool, Vec<TableRows>)>, Option<Vec<String>>)> = todo
        .par_iter()
        .map(|&(i, need_rows, need_census)| {
            let text = py::read_text(&root.join(&entries[i].rel)).unwrap_or_default();
            let rows = need_rows.then(|| if text.contains("variants_") { (true, table_rows(&text)) } else { (false, Vec::new()) });
            let census = need_census.then(|| {
                census::declared(&text)
                    .into_iter()
                    .filter(|p| p.rsplit_once('/').is_some_and(|(dir, _)| parent_set.contains(dir)))
                    .collect()
            });
            (i, rows, census)
        })
        .collect();
    for (i, rows, census) in computed {
        let e = &entries[i];
        let facts = store.facts(&e.rel, e.size, e.mtime_ns);
        if rows.is_some() {
            facts.rows = rows;
        }
        if census.is_some() {
            facts.census = census;
        }
        store.mark();
    }
    for e in &entries {
        let census_wanted = !e.rel.starts_with("code/tests/");
        let facts = store.facts(&e.rel, e.size, e.mtime_ns);
        if let Some((true, tables)) = &facts.rows {
            for (name, table) in tables {
                let into = rows.entry(name.clone()).or_default();
                for (key, pairs) in table {
                    into.insert(key.clone(), pairs.clone());
                }
            }
        }
        if census_wanted {
            if let Some(found) = &facts.census {
                declared.extend(found.iter().cloned());
            }
        }
    }
    let mut lines: Vec<String> = vec![
        "// Stub types for the old paths of collapsed variant families, for StrongDMM only (fluffstation.mapping.dme).".into(),
        "// GENERATED by tools/build/gen_mapping_dme.py from the variant tables (code/content/variants/); do not edit.".into(),
        "// Not part of fluffstation.dme: the game never builds these types; the map loader turns the old paths into the parent and the row.".into(),
        String::new(),
    ];
    let mut count = 0;
    for (parent, table_name) in &parents {
        let Some(table) = rows.get(table_name) else { continue };
        if table.is_empty() {
            continue;
        }
        let mut keys: Vec<&String> = table.keys().collect();
        keys.sort();
        for key in keys {
            let path = format!("{parent}/{key}");
            if !res().ident.is_match(key) || declared.contains(&path) {
                continue;
            }
            lines.push(path);
            for (var, expr) in &table[key] {
                lines.push(format!("\t{var} = {expr}"));
            }
            count += 1;
        }
    }
    let stubs = format!("{}\n", lines.join("\n"));
    let dme = py::read_raw(&root.join(crate::dme::DME)).map_err(|e| format!("{}: {e}", crate::dme::DME))?;
    let nl = if dme.contains("\r\n") { "\r\n" } else { "\n" };
    let dme = dme.replace("\r\n", "\n");
    let marker = "// END_INCLUDE";
    if !dme.contains(marker) {
        return Err("fluffstation.dme changed shape".into());
    }
    let head = "// fluffstation.mapping.dme: GENERATED by tools/build/gen_mapping_dme.py. fluffstation.dme plus the variant stub types, for StrongDMM.\n// Open this one to map; build and run fluffstation.dme.\n";
    let mapping = format!("{head}{}", dme.replacen(marker, &format!("#include \"maps\\~mapping\\variant_stubs.dm\"\n{marker}"), 1));
    Ok(Output { stubs, mapping: mapping.replace('\n', nl), count })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_pairs() {
        let text = "GLOBAL_LIST_INIT(variants_signs, list(\n\t\"a\" = list(\"name\" = \"A, b\", \"icon_state\" = list(1, 2)),\n\t\"b\" = list(),\n))\n\t\"c\" = list(\"x\" = 1),\n";
        let rows = table_rows(text);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1[0], ("a".to_string(), vec![("name".into(), "\"A, b\"".into()), ("icon_state".into(), "list(1, 2)".into())]));
        assert_eq!(rows[0].1.len(), 2);
    }
}
