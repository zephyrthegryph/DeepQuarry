//! Machine-readable capability queries for editors. Marker-only queries still
//! work during a broken build. Inheritance is always read from the compiler.
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

use super::decls::{decl_files, Decls, Marker};
use super::gen::test_only;
use super::Sem;
use crate::gens::declare::{arg_offsets, type_blocks};
use crate::tree::Tree;
use serde_json::{json, Value};

const USAGE: &str = "analyze sem caps complete [prefix] | definition NAME | refs NAME | plan /type | fields /type [prefix] [--with-tests]";

pub(super) fn run(tree: &Tree, args: &[String]) -> ExitCode {
    let tests = args.iter().any(|a| a == "--with-tests");
    let parts: Vec<_> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--with-tests")
        .collect();
    match query(tree, &parts, tests) {
        Ok(data) => {
            println!(
                "{}",
                json!({"version": 1, "query": parts[0], "results": data})
            );
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("analyze: {message}");
            ExitCode::from(2)
        }
    }
}

fn query(tree: &Tree, parts: &[&str], tests: bool) -> Result<Value, String> {
    let decls = Decls::get(tree);
    let accepts = |m: &&Marker| tests || !test_only(&m.rel);
    match parts {
        ["plan", ty] | ["fields", ty] | ["fields", ty, _] => {
            let sem = super::sem_for(tree).ok_or("compiler model unavailable")?;
            if sem.ty(ty).is_none() {
                return Err(format!("unknown type {ty}"));
            }
            let mut chain = vec![ty.to_string()];
            while let Some(parent) = sem.parent_of(chain.last().unwrap()) {
                if chain.contains(&parent) {
                    return Err(format!("cyclic parent chain for {ty}"));
                }
                chain.push(parent);
            }
            chain.reverse();
            return if parts[0] == "plan" {
                let markers: Vec<_> = decls
                    .markers_named("CAPABILITIES")
                    .filter(accepts)
                    .collect();
                Ok(plan(&markers, &chain))
            } else {
                Ok(fields(
                    &sem,
                    &decls,
                    &chain,
                    parts.get(2).copied().unwrap_or(""),
                ))
            };
        }
        ["complete"] | ["complete", _] | ["definition", _] | ["refs", _] => {}
        _ => return Err(USAGE.into()),
    }
    let search = parts.get(1).copied().unwrap_or("");
    let mut found: Vec<_> = decls
        .markers
        .iter()
        .filter(accepts)
        .filter(|m| matches!(m.name.as_str(), "CAPABILITY_TYPE" | "CAPABILITY_DEF"))
        .filter(|m| m.args.len() >= if m.name == "CAPABILITY_TYPE" { 3 } else { 2 })
        .filter(|m| {
            m.args[..2].iter().any(|key| {
                if parts[0] == "complete" {
                    key.starts_with(search)
                } else {
                    key == search
                }
            })
        })
        .collect();
    found.sort_by_key(|m| (&m.args[0], &m.rel, m.line));
    if parts[0] == "refs" {
        return match found.as_slice() {
            [m] => Ok(references(tree, m, tests)),
            [] => Err(format!("unknown capability {search}")),
            _ => Err(format!("ambiguous capability {search}")),
        };
    }
    Ok(Value::Array(
        found
            .into_iter()
            .map(|m| definition(m, &decls, tests))
            .collect(),
    ))
}

fn definition(m: &Marker, decls: &Decls, tests: bool) -> Value {
    let (name, id) = (&m.args[0], &m.args[1]);
    let (ty, start) = if m.name == "CAPABILITY_TYPE" {
        (m.args[2].clone(), 3)
    } else {
        (format!("/datum/capability/def/{name}"), 2)
    };
    let mut options = BTreeMap::new();
    let mut params = Vec::new();
    for arg in &m.args[start..] {
        let (key, default) = arg
            .split_once('=')
            .map_or((arg.as_str(), None), |(k, v)| (k.trim(), Some(v.trim())));
        match key {
            "key" | "prefix" | "stacks" | "state_type" | "requires_caps" | "conflicts_caps" => {
                options.insert(key, default);
            }
            _ => params.push(json!({"name":key,"default":default})),
        }
    }
    let keys: Vec<_> = decls
        .markers_named("cap_keys")
        .filter(|k| k.args.first() == Some(id) && (tests || !test_only(&k.rel)))
        .map(|k| json!({"file": k.rel, "line": k.line, "entries": k.args[1..]}))
        .collect();
    let state_accessor = options
        .contains_key("state_type")
        .then(|| format!("{name}_state"));
    json!({"name":name,"id":id,"type":ty,"file":m.rel,"line":m.line,"form":m.name,
        "parameters":params,"options":options,"keys":keys,"state_accessor":state_accessor})
}

/// Reference candidates are lexical. Never claim a bare call binds the
/// constructor in a scope where another proc might shadow it.
fn references(tree: &Tree, m: &Marker, tests: bool) -> Value {
    let (name, id) = (&m.args[0], &m.args[1]);
    let state = if m.args.iter().any(|a| {
        a.split_once('=')
            .is_some_and(|(k, _)| k.trim() == "state_type")
    }) {
        "(?:_state)?"
    } else {
        ""
    };
    let re = regex::Regex::new(&format!(
        r"\b(?:{}{}\b\s*\(|{}\b)",
        regex::escape(name),
        state,
        regex::escape(id)
    ))
    .unwrap();
    let mut rows = Vec::new();
    for f in decl_files(tree) {
        if f.rel.contains("/_generated/") || (!tests && test_only(&f.rel)) {
            continue;
        }
        if !f.text().contains(name) && !f.text().contains(id) {
            continue;
        }
        // Marker byte offsets refer to the original source. The compact
        // code() view drops comment and string bytes, shifting later hits.
        let code = f.clean();
        for hit in re.find_iter(&code.text) {
            let offset = hit.start();
            if f.rel == m.rel && (m.body_offset..m.body_offset + m.body.len()).contains(&offset) {
                continue;
            }
            let line = code.line_of(offset);
            let before = &code.text[code.line_start(line)..offset];
            let symbol = hit.as_str().trim_end_matches('(').trim_end();
            if symbol != id
                && before.trim_end().ends_with(['.', ':', '/'])
                && !before.trim_end().ends_with("global.")
            {
                continue;
            }
            rows.push(json!({"file":f.rel,"line":line,"byte_column":offset-code.line_start(line)+1,"symbol":symbol}));
        }
    }
    Value::Array(rows)
}

/// Ordered source provenance. Runtime conditions and proc-returned entries
/// are intentionally left as expressions, just as written in the editor.
fn plan(markers: &[&Marker], chain: &[String]) -> Value {
    let (blocks, problems) = type_blocks(markers);
    let mut entries = Vec::new();
    for ty in chain {
        for m in blocks.get(ty).into_iter().flatten() {
            let offsets = arg_offsets(&m.body, &m.args);
            for (text, offset) in m.args.iter().zip(offsets).skip(1) {
                entries.push(
                    json!({"owner":ty,"inherited":Some(ty)!=chain.last(),"feature":m.part,
                    "file":m.rel,"line":m.line_at(offset),"entry":text}),
                );
            }
        }
    }
    json!({"chain":chain,"entries":entries,"declaration_errors":problems})
}

fn fields(sem: &Sem, decls: &Decls, chain: &[String], prefix: &str) -> Value {
    let ty = chain.last().unwrap();
    let mut names = BTreeSet::new();
    // The root node also holds all globals, which aren't instance fields.
    for owner in chain.iter().filter(|path| path.as_str() != "/") {
        if let Some(t) = sem.ty(owner) {
            names.extend(
                t.get()
                    .vars
                    .keys()
                    .filter(|name| name.starts_with(prefix))
                    .cloned(),
            );
        }
    }
    Value::Array(names.into_iter().filter_map(|name| {
        let sig = sem.var_decl(ty, &name)?;
        let tracked = chain.iter().any(|owner| decls.tracked.get(owner).is_some_and(|s| s.contains(&name)));
        let relation = chain.iter().any(|owner| decls.is_relation(owner, &name));
        let setter = sem.proc_ref(ty, &format!("set_{name}")).filter(|p| p.ty().get().path != "").map(|p| {
            let b = sem.proc_body(p);
            json!({"name":b.name,"owner":b.owner,"file":b.file,"line":b.line})
        });
        Some(json!({"name":name,"owner":sem.var_owner(ty,&name),"file":sig.file,"line":sig.line,"type":sig.declared,
            "as":sig.as_kind,"tracked":tracked,"relation":relation,"const":sig.is_const,"setter":setter}))
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::SourceFile;

    fn fixture() -> Tree {
        Tree::from_files(vec![
            SourceFile::from_text(
                "code/example.dm",
                r#"CAPABILITY_TYPE(lamp, CAP_LAMP, /datum/capability/lamp, key = bulb, state_type = /datum/cap_data/lamp, requires_caps = list(CAP_POWER), conflicts_caps = list(CAP_DARK), bulb = "red")
cap_keys(CAP_LAMP, ON = null)
CAPABILITIES_PART(/obj/base, zed)
    lamp("blue")
CAPABILITIES(/obj/base)
    lamp("red")
CAPABILITIES_PART(/obj/base, alpha)
    lamp("green")
CAPABILITIES(/obj/other)
    configure(lamp("blue"))
/proc/uses()
    lamp_state(A)
    // lamp()
    var/x = "CAP_LAMP"
    obj.lamp()
    lamps()
    /* UTF-8 ☀ */ global.lamp()
"#,
            ),
            SourceFile::from_text(
                "code/tests/helper.dm",
                "CAPABILITY_DEF(lamp_test, CAP_LAMP_TEST, key = NONE)\n",
            ),
        ])
    }

    #[test]
    fn discover_and_reference() {
        let tree = fixture();
        let by_id = query(&tree, &["definition", "CAP_LAMP"], false).unwrap();
        assert_eq!(query(&tree, &["complete", "lam"], false).unwrap(), by_id);
        assert_eq!(
            query(&tree, &["complete", "lam"], true)
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            by_id[0]["parameters"],
            json!([{"name":"bulb","default":"\"red\""}])
        );
        assert_eq!(by_id[0]["options"]["requires_caps"], "list(CAP_POWER)");
        assert_eq!(by_id[0]["options"]["conflicts_caps"], "list(CAP_DARK)");
        assert_eq!(by_id[0]["keys"][0]["line"], 2);
        assert_eq!(by_id[0]["state_accessor"], "lamp_state");
        let refs = query(&tree, &["refs", "lamp"], false).unwrap();
        assert_eq!(
            refs.as_array()
                .unwrap()
                .iter()
                .map(|v| v["line"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            [2, 4, 6, 8, 10, 12, 17]
        );
        assert_eq!(
            refs[6]["byte_column"],
            "    /* UTF-8 ☀ */ global.".len() + 1
        );
    }

    #[test]
    fn source_order_uses_parent_chain_and_generator_merge() {
        let tree = fixture();
        let decls = Decls::get(&tree);
        let result = plan(
            &decls.markers_named("CAPABILITIES").collect::<Vec<_>>(),
            &["/obj/base".into(), "/obj/other".into()],
        );
        let entries = result["entries"].as_array().unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|v| v["line"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            [6, 8, 4, 10]
        );
        assert_eq!(entries[1]["feature"], "alpha");
        assert_eq!(entries[2]["inherited"], true);
        assert_eq!(entries[3]["inherited"], false);
    }
}
