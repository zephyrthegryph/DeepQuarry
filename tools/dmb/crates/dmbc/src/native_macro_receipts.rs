//! Native compile-only evidence: decoded ABI literals, not inferred SDK values.
#[test]
fn native_negative_macro_precedence_matches_fresh_scalar_ast() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/phase1/native_sdk_macros");
    let receipt: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("receipt.json")).unwrap()).unwrap();
    let image = byond_dmb::dmb::Dmb::from_bytes(
        &std::fs::read(root.join("precedence.native.bin")).unwrap(),
    )
    .unwrap();
    let plan = dm_preprocess::regions::plan_regions(
        &root.join("precedence.dme"),
        &dm_preprocess::FileSystem,
        &std::collections::BTreeMap::new(),
    );
    let expanded = dm_preprocess::regions::expand_regions_text(&plan, 2);
    assert!(expanded.diagnostics.is_empty());
    let parsed = dm_syntax::parse(&expanded.text);
    assert!(parsed.diagnostics.is_empty());
    for entry in receipt["precedence"].as_array().unwrap() {
        let path = entry["path"].as_str().unwrap();
        let id = image
            .procs
            .iter()
            .position(|proc| image.string(proc.strings[0]) == Some(path.as_bytes()))
            .unwrap();
        let expected: Vec<u32> = entry["words"]
            .as_array()
            .unwrap()
            .iter()
            .map(|word| word.as_u64().unwrap() as u32)
            .collect();
        assert_eq!(image.proc_code_words(id).unwrap(), expected, "{path}");
        let header = format!("{path}()");
        let item = parsed
            .items
            .iter()
            .find(|item| item.header == header)
            .unwrap();
        let expression =
            dm_syntax::parse_expression(item.children[0].header.strip_prefix("return ").unwrap());
        assert!(expression.diagnostics.is_empty(), "{path}");
        let value = dm_tree::constants::evaluate_expr_with_resources(
            expression.expr.as_ref().unwrap(),
            |_| None,
            |_| None,
            |_| None,
            |_| None,
        );
        let Some(dm_tree::constants::Constant::Number(value)) = value else {
            panic!("{path}: scalar value unavailable");
        };
        assert_eq!(
            value.to_bits(),
            entry["number_bits"].as_u64().unwrap() as u32,
            "{path}"
        );
    }
}

#[test]
fn native_rgb_initializer_defaults_match_pinned_pure_call_policy() {
    use dm_tree::constants::{evaluate_with_resources_and_calls, Constant};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/phase1/native_rgb_initializers");
    let receipt: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("receipt.json")).unwrap()).unwrap();
    let image =
        byond_dmb::dmb::Dmb::from_bytes(&std::fs::read(root.join("positive.native.bin")).unwrap())
            .unwrap();
    let engine = crate::engine::EngineSnapshot::from_bytes(
        include_bytes!("../../../fixtures/native_template.bin"),
        1,
    )
    .unwrap();
    let policy = crate::pure_calls::PinnedPureCalls::new(&engine).unwrap();
    for case in receipt["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let value = case["value"].as_str().unwrap();
        let variable = &image.variables[case["native_variable_index"].as_u64().unwrap() as usize];
        assert_eq!(image.string(variable.name), Some(name.as_bytes()));
        assert_eq!(variable.kind, 6);
        assert_eq!(image.string(variable.value), Some(value.as_bytes()));
        let path = format!("/proc/{name}");
        let procedure = image
            .procs
            .iter()
            .position(|proc| image.string(proc.strings[0]) == Some(path.as_bytes()))
            .unwrap();
        assert_eq!(
            image.proc_code_words(procedure).unwrap(),
            [0x60, 6, variable.value, 0x12, 0]
        );
        assert_eq!(
            evaluate_with_resources_and_calls(
                case["expression"].as_str().unwrap(),
                |name| (name == "R_COMPONENT").then_some(Constant::Number(255.0)),
                |_| None,
                |_| None,
                |_| None,
                Some(&policy)
            ),
            Ok(Some(Constant::Text(value.into())))
        );
    }
    let receiver = image
        .classes
        .iter()
        .find(|class| image.string(class.initial_ids[0]) == Some(b"/datum/probe"))
        .unwrap();
    assert_eq!(
        receiver.lists_and_procs[2], 65535,
        "native RGB defaults have no runtime initializer"
    );
}
