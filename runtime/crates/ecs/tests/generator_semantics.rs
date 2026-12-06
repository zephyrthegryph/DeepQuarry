use rustydream_ecs::generate_sharded_type_layers;
use rustydream_ir::{Constant, Global, Program, TypeDefinition};
use std::collections::BTreeMap;

fn fixture() -> Program {
    Program {
        types: vec![
            TypeDefinition {
                id: Some(0),
                path: "/datum".into(),
                variables: BTreeMap::from([
                    ("value".into(), Constant::Number(1.0)),
                    (
                        "items".into(),
                        Constant::List(vec![Constant::String("x".into())]),
                    ),
                ]),
                procedures: BTreeMap::from([("work".into(), vec![10, 11])]),
                procedure_chains: BTreeMap::from([("work".into(), vec![vec![10, 11]])]),
                global_variables: BTreeMap::from([("static_cache".into(), 0)]),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(1),
                path: "/datum/child".into(),
                parent: Some("/datum".into()),
                parent_id: Some(0),
                variables: BTreeMap::from([("value".into(), Constant::Number(2.0))]),
                procedures: BTreeMap::from([("work".into(), vec![12])]),
                procedure_chains: BTreeMap::from([("work".into(), vec![vec![12, 10, 11]])]),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(2),
                path: "/datum/child/leaf".into(),
                parent: Some("/datum/child".into()),
                parent_id: Some(1),
                variables: BTreeMap::from([(
                    "raw".into(),
                    Constant::Raw(serde_json::json!({"future": [1, true]})),
                )]),
                ..Default::default()
            },
        ],
        globals: vec![Global {
            id: Some(0),
            name: "configured".into(),
            value: Constant::AssociativeList(vec![(
                Constant::String("enabled".into()),
                Constant::Number(1.0),
            )]),
        }],
        ..Default::default()
    }
}

#[test]
fn emits_lossless_defaults_and_override_application() {
    let generated = generate_sharded_type_layers(&fixture());
    let all = generated.files.values().cloned().collect::<String>();
    assert!(all.contains("DmValue::Number(1.0)"));
    assert!(all.contains("DmValue::list(vec![DmValue::String(\"x\".into())])"));
    assert!(all.contains("DmValue::Raw(\"{\\\"future\\\":[1,true]}\".into())"));
    assert!(
        all.contains("set_field(world, entity, 0, 1, DmValue::Number(2.0))")
            || all.contains("set_field(world, entity, 0, 0, DmValue::Number(2.0))")
    );
}

#[test]
fn emits_field_subtype_proc_and_transition_dispatch() {
    let generated = generate_sharded_type_layers(&fixture());
    let root = &generated.files["mod.rs"];
    assert!(root.contains("pub fn get_field"));
    assert!(root.contains("pub fn set_field"));
    assert!(root.contains("pub fn is_subtype"));
    assert!(root.contains("pub fn resolve_proc"));
    assert!(
        root.contains("fn resolve_proc(&self, type_id: u32, name: &str, override_index: usize)")
    );
    assert!(root.contains("GeneratedProcInfo { owner: 1, name: \"work\", procedure: 12"));
    assert!(root.contains("pub fn change_type"));
    assert!(root.contains("pub fn resolve_parent_proc"));
    assert!(root.contains("pub fn resolve_type_global_id"));
    assert!(root.contains("(0, \"static_cache\") => return Some(0)"));
    assert!(root.contains("fn type_global_id(&self"));
    assert!(root.contains("fn resolve_parent_proc(&self"));
    assert!(
        generated
            .files
            .values()
            .any(|source| source.contains("pub fn remove"))
    );
}

#[test]
fn preserves_override_chains_and_emits_global_initialization() {
    let generated = generate_sharded_type_layers(&fixture());
    let root = &generated.files["mod.rs"];
    assert!(root.contains("(1, \"work\") => &[&[12, 10, 11]]"));
    assert!(root.contains("chain.iter().rev().nth(override_index)"));
    assert!(root.contains("chain.get(index - 1)"));
    assert!(root.contains("pub static GLOBAL_INFO"));
    assert!(root.contains("(\"configured\", 0)"));
    assert!(root.contains("fn initialize_globals(&self"));
    assert!(root.contains("DmValue::associative_list"));
}

#[test]
fn generated_type_queries_preserve_explicit_proc_paths() {
    let program = Program {
        types: vec![TypeDefinition {
            id: Some(7),
            path: "/datum/controller/global_vars".into(),
            ..Default::default()
        }],
        procedures: vec![
            rustydream_ir::Procedure {
                id: 10,
                name: "InitGlobalfoo".into(),
                owning_type_id: Some(7),
                ..Default::default()
            },
            rustydream_ir::Procedure {
                id: 11,
                name: "Initialize".into(),
                owning_type_id: Some(7),
                attributes: 0x2,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let root = &generate_sharded_type_layers(&program).files["mod.rs"];
    assert!(
        root.contains(
            "\"/datum/controller/global_vars/proc\" => ResolvedTypeQuery::Procs(vec![10])"
        )
    );
    assert!(!root.contains("ResolvedTypeQuery::Procs(vec![10, 11])"));
    assert!(root.contains("TypeQuery::Path(path) => resolve_path_query(path)"));
}

#[test]
fn emits_indexed_field_name_dispatch_instead_of_metadata_scan() {
    let generated = generate_sharded_type_layers(&fixture());
    let root = &generated.files["mod.rs"];
    assert!(root.contains("fn resolve_field_name(type_id: u32, name: &str)"));
    assert!(root.contains("\"value\" =>"));
    assert!(root.contains("if is_subtype(type_id, 0)"));
    assert!(!root.contains("FIELD_INFO.iter().find"));
}
