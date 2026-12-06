use bevy_ecs::prelude::*;
use rustydream_ecs::{
    DmIdentity, DmValue, EcsVm, EcsVmError, GeneratedRuntime, NativeConversion, NativeMatrix,
    NativeStartupObject, dm_to_native, native_to_dm,
};
use rustydream_ir::mir::{
    self, BasicBlock, BlockId, BytecodeSpan, CallArguments, CallTarget, ConstantValue, Instruction,
    OpenDreamOperand, Operation, ParameterMetadata, Procedure, Terminator, ValueId, ValueType,
};
use rustydream_native_core::StartupObject;
use rustydream_native_core::{ResolvedTypeQuery, TypeQuery};
use std::path::PathBuf;

#[derive(Clone)]
struct SandboxRuntime(PathBuf);

impl GeneratedRuntime for SandboxRuntime {
    fn initial_interface(&self) -> Option<String> {
        Some(
            "window \"mainwindow\"\n\telem \"asset_cache_browser\"\n\t\ttype = BROWSER\n\t\tis-visible = false\n"
                .into(),
        )
    }

    fn sandbox_root(&self) -> Option<PathBuf> {
        Some(self.0.clone())
    }

    fn initialize_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        Err(EcsVmError::UnknownType(type_id))
    }

    fn load_field(
        &self,
        _world: &World,
        entity: Entity,
        name: &str,
    ) -> Result<DmValue, EcsVmError> {
        Err(EcsVmError::Unsupported(format!(
            "missing field {name} on {entity:?}"
        )))
    }

    fn store_field(
        &self,
        _world: &mut World,
        entity: Entity,
        name: &str,
        _value: DmValue,
    ) -> Result<(), EcsVmError> {
        Err(EcsVmError::Unsupported(format!(
            "missing field {name} on {entity:?}"
        )))
    }

    fn is_subtype(&self, candidate: u32, ancestor: u32) -> bool {
        candidate == ancestor
    }

    fn transition_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        old_type: u32,
        new_type: u32,
    ) -> Result<(), EcsVmError> {
        if old_type == new_type {
            Ok(())
        } else {
            Err(EcsVmError::UnknownType(new_type))
        }
    }
}

fn native_module(name: &str, argument_count: u16) -> mir::Module {
    mir::Module {
        procedures: vec![Procedure {
            id: 0,
            name: name.into(),
            argument_count,
            parameters: (0..argument_count)
                .map(|index| ParameterMetadata {
                    name: format!("arg{index}"),
                    default: None,
                })
                .collect(),
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![Instruction {
                    result: Some(ValueId(0)),
                    result_type: Some(ValueType::Null),
                    operation: Operation::Constant {
                        value: ConstantValue::Null,
                    },
                    span: BytecodeSpan { start: 0, end: 0 },
                }],
                terminator: Terminator::Return { value: ValueId(0) },
                exception: None,
            }],
        }],
        ..Default::default()
    }
}

#[test]
fn num2text_native_produces_distinct_padded_hex_masks() {
    let mut vm = EcsVm::new(native_module("num2text", 3)).unwrap();
    assert_eq!(
        vm.invoke(
            0,
            vec![
                DmValue::Number(5.0),
                DmValue::Number(2.0),
                DmValue::Number(16.0),
            ],
        )
        .unwrap(),
        DmValue::String("05".into())
    );
    assert_eq!(
        vm.invoke(
            0,
            vec![
                DmValue::Number(255.0),
                DmValue::Number(2.0),
                DmValue::Number(16.0),
            ],
        )
        .unwrap(),
        DmValue::String("ff".into())
    );
}

#[test]
fn rgb2num_native_parses_short_long_alpha_and_color_spaces() {
    let mut vm = EcsVm::new(native_module("rgb2num", 2)).unwrap();
    let values = |value: DmValue| match value {
        DmValue::List(list) => list.values(),
        value => panic!("rgb2num returned {value:?}"),
    };
    assert_eq!(
        values(vm.invoke(0, vec![DmValue::String("#12f".into())]).unwrap()),
        vec![
            DmValue::Number(17.0),
            DmValue::Number(34.0),
            DmValue::Number(255.0),
        ]
    );
    assert_eq!(
        values(
            vm.invoke(
                0,
                vec![DmValue::String("#12F5E680".into()), DmValue::Number(0.0)],
            )
            .unwrap()
        ),
        vec![
            DmValue::Number(18.0),
            DmValue::Number(245.0),
            DmValue::Number(230.0),
            DmValue::Number(128.0),
        ]
    );
    let hsv = values(
        vm.invoke(
            0,
            vec![DmValue::String("#ca60db".into()), DmValue::Number(1.0)],
        )
        .unwrap(),
    );
    let [DmValue::Number(h), DmValue::Number(s), DmValue::Number(v)] = hsv.as_slice() else {
        panic!("HSV result was not numeric: {hsv:?}")
    };
    assert!((*h - 291.707_317).abs() < 0.001);
    assert!((*s - 56.164_384).abs() < 0.001);
    assert!((*v - 85.882_353).abs() < 0.001);
}

fn interface_native_module() -> mir::Module {
    let mut module = native_module("winset", 3);
    for (id, (name, arguments)) in [("winexists", 2), ("winget", 3), ("winclone", 3)]
        .into_iter()
        .enumerate()
    {
        let mut procedure = native_module(name, arguments).procedures.remove(0);
        procedure.id = id as u32 + 1;
        module.procedures.push(procedure);
    }
    module
}

#[test]
fn interface_natives_retain_control_type_and_properties() {
    let root = tempfile::tempdir().unwrap();
    let mut vm = EcsVm::with_runtime(
        interface_native_module(),
        SandboxRuntime(root.path().to_owned()),
    )
    .unwrap();
    let client = vm.world_mut().spawn(DmIdentity { type_id: 1 }).id();
    let player = DmValue::Entity(client);

    assert_eq!(
        vm.invoke(
            0,
            vec![
                player.clone(),
                DmValue::String("lobby_browser".into()),
                DmValue::String("type=BROWSER;is-visible=true;size=900x700".into()),
            ],
        )
        .unwrap(),
        DmValue::Null
    );
    assert_eq!(
        vm.invoke(
            1,
            vec![player.clone(), DmValue::String("lobby_browser".into())]
        )
        .unwrap(),
        DmValue::String("BROWSER".into())
    );
    assert_eq!(
        vm.invoke(
            2,
            vec![
                player.clone(),
                DmValue::String("lobby_browser".into()),
                DmValue::String("is-visible;size".into()),
            ],
        )
        .unwrap(),
        DmValue::String("is-visible=true;size=900x700".into())
    );
    assert_eq!(
        vm.invoke(1, vec![player.clone(), DmValue::String("missing".into())])
            .unwrap(),
        DmValue::String(String::new())
    );
    vm.invoke(
        0,
        vec![
            player.clone(),
            DmValue::String("tgui_window_template".into()),
            DmValue::String("type=MAIN;is-visible=false;size=400x600".into()),
        ],
    )
    .unwrap();
    assert_eq!(
        vm.invoke(
            3,
            vec![
                player.clone(),
                DmValue::String("tgui_window_template".into()),
                DmValue::String("tgui-window-1".into()),
            ],
        )
        .unwrap(),
        DmValue::Number(1.0)
    );
    assert_eq!(
        vm.invoke(
            1,
            vec![player.clone(), DmValue::String("tgui-window-1".into())]
        )
        .unwrap(),
        DmValue::String("MAIN".into())
    );
    assert_eq!(
        vm.invoke(
            1,
            vec![
                DmValue::Entity(client),
                DmValue::String("asset_cache_browser".into()),
            ],
        )
        .unwrap(),
        DmValue::String("BROWSER".into())
    );
    assert_eq!(
        vm.invoke(
            2,
            vec![player, DmValue::Null, DmValue::String("hwmode".into()),],
        )
        .unwrap(),
        DmValue::String("true".into())
    );
}

#[test]
fn startup_text_natives_preserve_dm_path_helper_semantics() {
    let mut vm = EcsVm::new(native_module("ckey", 1)).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("Alice Smith_42".into())])
            .unwrap(),
        DmValue::String("alicesmith42".into())
    );
    let mut vm = EcsVm::new(native_module("ckeyEx", 1)).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("Alice Smith_42".into())])
            .unwrap(),
        DmValue::String("AliceSmith42".into())
    );

    let mut vm = EcsVm::new(native_module("findlasttext", 4)).unwrap();
    assert_eq!(
        vm.invoke(
            0,
            vec![
                DmValue::String("/datum/config_entry".into()),
                DmValue::String("/".into())
            ]
        )
        .unwrap(),
        DmValue::Number(7.0)
    );

    let mut vm = EcsVm::new(native_module("replacetext", 5)).unwrap();
    assert_eq!(
        vm.invoke(
            0,
            vec![
                DmValue::String("/datum/config_entry".into()),
                DmValue::String("/datum/".into()),
                DmValue::String(String::new()),
            ]
        )
        .unwrap(),
        DmValue::String("config_entry".into())
    );

    let mut vm = EcsVm::new(native_module("lowertext", 1)).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("Player_Requirements".into())])
            .unwrap(),
        DmValue::String("player_requirements".into())
    );

    let mut vm = EcsVm::new(native_module("text2ascii", 2)).unwrap();
    assert_eq!(
        vm.invoke(
            0,
            vec![DmValue::String("  1  ".into()), DmValue::Number(3.0)]
        )
        .unwrap(),
        DmValue::Number(49.0)
    );
    assert_eq!(
        vm.invoke(
            0,
            vec![DmValue::String("abc".into()), DmValue::Number(-1.0)]
        )
        .unwrap(),
        DmValue::Number(99.0)
    );
}

#[test]
fn parameter_natives_round_trip_ordered_and_associative_lists() {
    let mut vm = EcsVm::new(native_module("list2params", 1)).unwrap();
    let input = DmValue::associative_list(vec![
        (
            DmValue::String("material name".into()),
            DmValue::String("steel/alloy".into()),
        ),
        (DmValue::String("count".into()), DmValue::Number(2.0)),
    ]);
    assert_eq!(
        vm.invoke(0, vec![input]).unwrap(),
        DmValue::String("material+name=steel%2Falloy&count=2".into())
    );

    let mut vm = EcsVm::new(native_module("params2list", 1)).unwrap();
    let decoded = vm
        .invoke(
            0,
            vec![DmValue::String(
                "material+name=steel%2Falloy;tag=a&tag=b".into(),
            )],
        )
        .unwrap();
    let DmValue::AssociativeList(decoded) = decoded else {
        panic!("params2list did not return a list");
    };
    assert_eq!(
        decoded.get(&DmValue::String("material name".into())),
        DmValue::String("steel/alloy".into())
    );
    let DmValue::List(tags) = decoded.get(&DmValue::String("tag".into())) else {
        panic!("repeated parameter did not produce a value list");
    };
    assert_eq!(
        tags.values(),
        vec![DmValue::String("a".into()), DmValue::String("b".into())]
    );
}

#[test]
fn url_natives_encode_asset_names_and_round_trip_utf8() {
    let mut vm = EcsVm::new(native_module("url_encode", 2)).unwrap();
    assert_eq!(
        vm.invoke(
            0,
            vec![
                DmValue::String("tgui bundle/λ.js".into()),
                DmValue::Number(0.0),
            ],
        )
        .unwrap(),
        DmValue::String("tgui+bundle%2F%CE%BB.js".into())
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::Number(42.0)]).unwrap(),
        DmValue::String("42".into())
    );

    let mut vm = EcsVm::new(native_module("url_decode", 1)).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("tgui+bundle%2F%CE%BB.js".into())],)
            .unwrap(),
        DmValue::String("tgui bundle/λ.js".into())
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::Null]).unwrap(),
        DmValue::String(String::new())
    );
}

#[test]
fn ascii2text_converts_dm_character_codes() {
    let mut vm = EcsVm::new(native_module("ascii2text", 1)).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Number(54.0)]).unwrap(),
        DmValue::String("6".into())
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::Number(0x03bb as f64)]).unwrap(),
        DmValue::String("λ".into())
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::Number(-1.0)]).unwrap(),
        DmValue::Null
    );
}

#[test]
fn json_natives_round_trip_nested_associative_and_sequential_lists() {
    let value = DmValue::associative_list(vec![
        (DmValue::String("enabled".into()), DmValue::Number(1.0)),
        (
            DmValue::String("values".into()),
            DmValue::list(vec![DmValue::String("a".into()), DmValue::Null]),
        ),
    ]);
    let mut encoder = EcsVm::new(native_module("json_encode", 2)).unwrap();
    let DmValue::String(encoded) = encoder.invoke(0, vec![value.clone()]).unwrap() else {
        panic!("json_encode did not return text")
    };
    let mut decoder = EcsVm::new(native_module("json_decode", 1)).unwrap();
    let DmValue::AssociativeList(decoded) =
        decoder.invoke(0, vec![DmValue::String(encoded)]).unwrap()
    else {
        panic!("json_decode did not return an associative list")
    };
    assert_eq!(
        decoded.get(&DmValue::String("enabled".into())),
        DmValue::Number(1.0)
    );
    let DmValue::List(values) = decoded.get(&DmValue::String("values".into())) else {
        panic!("nested JSON array did not decode as a list")
    };
    assert_eq!(
        values.values(),
        vec![DmValue::String("a".into()), DmValue::Null]
    );
}

#[test]
fn fexists_observes_only_files_inside_the_runtime_sandbox() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("created.log"), b"header\n").unwrap();
    let runtime = SandboxRuntime(root.path().to_owned());
    let mut vm = EcsVm::with_runtime(native_module("fexists", 1), runtime).unwrap();

    assert_eq!(
        vm.invoke(0, vec![DmValue::String("created.log".into())])
            .unwrap(),
        DmValue::Number(1.0)
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("missing.log".into())])
            .unwrap(),
        DmValue::Number(0.0)
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("../created.log".into())])
            .unwrap(),
        DmValue::Number(0.0)
    );
}

#[test]
fn file_predicate_and_text_read_are_bounded_to_the_runtime_sandbox() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("map.dmm"), b"map bytes\n").unwrap();
    let runtime = SandboxRuntime(root.path().to_owned());
    let mut vm = EcsVm::with_runtime(native_module("file", 1), runtime.clone()).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("map.dmm".into())])
            .unwrap(),
        DmValue::String("map.dmm".into())
    );
    let mut vm = EcsVm::with_runtime(native_module("isfile", 1), runtime.clone()).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("map.dmm".into())])
            .unwrap(),
        DmValue::Number(1.0)
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("../map.dmm".into())])
            .unwrap(),
        DmValue::Number(0.0)
    );

    let mut vm = EcsVm::with_runtime(native_module("file2text", 1), runtime).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("map.dmm".into())])
            .unwrap(),
        DmValue::String("map bytes\n".into())
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::ResourcePath("map.dmm".into())])
            .unwrap(),
        DmValue::String("map bytes\n".into())
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("../map.dmm".into())])
            .unwrap(),
        DmValue::Null
    );
}

#[test]
fn file2list_reads_sandboxed_lines_without_a_trailing_phantom_entry() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("names.txt"), b"Alpha\r\n\r\nBeta\r\n").unwrap();
    let runtime = SandboxRuntime(root.path().to_owned());
    let mut vm = EcsVm::with_runtime(native_module("file2list", 1), runtime).unwrap();

    let result = vm
        .invoke(0, vec![DmValue::String("names.txt".into())])
        .unwrap();
    let DmValue::List(lines) = result else {
        panic!("expected file2list result, got {result:?}");
    };
    assert_eq!(
        lines.values(),
        vec![
            DmValue::String("Alpha".into()),
            DmValue::String(String::new()),
            DmValue::String("Beta".into()),
        ]
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("../names.txt".into())])
            .unwrap(),
        DmValue::Null
    );
}

#[test]
fn splittext_preserves_empty_fields_for_dm_file_list_wrappers() {
    let mut vm = EcsVm::new(native_module("splittext", 2)).unwrap();
    let result = vm
        .invoke(
            0,
            vec![
                DmValue::String("Alpha\n\nBeta".into()),
                DmValue::String("\n".into()),
            ],
        )
        .unwrap();
    let DmValue::List(parts) = result else {
        panic!("expected splittext list, got {result:?}");
    };
    assert_eq!(
        parts.values(),
        vec![
            DmValue::String("Alpha".into()),
            DmValue::String(String::new()),
            DmValue::String("Beta".into()),
        ]
    );
}

#[test]
fn matrix_native_has_stable_entity_identity_and_scale_mutates_six_values() {
    let mut module = native_module("matrix", 6);
    module.strings.push("Scale".into());
    module.procedures.push(Procedure {
        id: 1,
        name: "scale_matrix".into(),
        argument_count: 3,
        parameters: (0..3)
            .map(|index| ParameterMetadata {
                name: format!("arg{index}"),
                default: None,
            })
            .collect(),
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                Instruction {
                    result: Some(ValueId(0)),
                    result_type: Some(ValueType::Dynamic),
                    operation: Operation::Load {
                        place: mir::Place::Argument(0),
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                },
                Instruction {
                    result: Some(ValueId(1)),
                    result_type: Some(ValueType::Dynamic),
                    operation: Operation::Load {
                        place: mir::Place::Argument(1),
                    },
                    span: BytecodeSpan { start: 1, end: 2 },
                },
                Instruction {
                    result: Some(ValueId(2)),
                    result_type: Some(ValueType::Dynamic),
                    operation: Operation::Load {
                        place: mir::Place::Argument(2),
                    },
                    span: BytecodeSpan { start: 2, end: 3 },
                },
                Instruction {
                    result: Some(ValueId(3)),
                    result_type: Some(ValueType::Tuple(vec![ValueType::Dynamic])),
                    operation: Operation::OpenDream {
                        opcode: 0x6a,
                        operands: vec![OpenDreamOperand::String(0)],
                        inputs: vec![ValueId(0), ValueId(1), ValueId(2)],
                        output_count: 1,
                    },
                    span: BytecodeSpan { start: 3, end: 4 },
                },
                Instruction {
                    result: Some(ValueId(4)),
                    result_type: Some(ValueType::Dynamic),
                    operation: Operation::TupleElement {
                        tuple: ValueId(3),
                        index: 0,
                    },
                    span: BytecodeSpan { start: 4, end: 5 },
                },
            ],
            terminator: Terminator::Return { value: ValueId(4) },
            exception: None,
        }],
    });
    let mut vm = EcsVm::with_runtime(module, Types).unwrap();
    let DmValue::Entity(matrix) = vm.invoke(0, vec![]).unwrap() else {
        panic!()
    };
    assert_eq!(
        vm.world().get::<NativeMatrix>(matrix).unwrap().values,
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
    );
    assert_eq!(
        vm.invoke(
            1,
            vec![
                DmValue::Entity(matrix),
                DmValue::Number(8.0),
                DmValue::Number(2.0)
            ]
        )
        .unwrap(),
        DmValue::Entity(matrix)
    );
    assert_eq!(
        vm.world().get::<NativeMatrix>(matrix).unwrap().values,
        [8.0, 0.0, 0.0, 0.0, 2.0, 0.0]
    );
}

#[derive(Default)]
struct Types;

impl GeneratedRuntime for Types {
    fn initialize_entity(&self, _: &mut World, _: Entity, type_id: u32) -> Result<(), EcsVmError> {
        if type_id <= 3 {
            Ok(())
        } else {
            Err(EcsVmError::UnknownType(type_id))
        }
    }

    fn load_field(&self, _: &World, _: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        Err(EcsVmError::UnknownField(name.into()))
    }

    fn store_field(
        &self,
        _: &mut World,
        _: Entity,
        name: &str,
        _: DmValue,
    ) -> Result<(), EcsVmError> {
        Err(EcsVmError::UnknownField(name.into()))
    }

    fn is_subtype(&self, type_id: u32, expected: u32) -> bool {
        type_id == expected || (expected == 1 && type_id == 2)
    }

    fn resolve_type_query(&self, query: &TypeQuery) -> ResolvedTypeQuery {
        match query {
            TypeQuery::Type(id) => ResolvedTypeQuery::Type(*id),
            TypeQuery::Path(path) if path == "/datum" => ResolvedTypeQuery::Type(1),
            TypeQuery::Path(path) if path == "/mob" => ResolvedTypeQuery::Type(1),
            TypeQuery::Path(path) if path == "/image" => ResolvedTypeQuery::Type(2),
            TypeQuery::Path(path) if path == "/matrix" => ResolvedTypeQuery::Type(3),
            TypeQuery::Path(path) if path == "/regex" => ResolvedTypeQuery::Type(3),
            _ => ResolvedTypeQuery::Ignored,
        }
    }

    fn descendants_inclusive(&self, type_id: u32) -> Vec<u32> {
        if type_id == 1 {
            vec![1, 2]
        } else {
            vec![type_id]
        }
    }

    fn transition_entity(
        &self,
        _: &mut World,
        _: Entity,
        _: u32,
        _: u32,
    ) -> Result<(), EcsVmError> {
        Ok(())
    }
}

#[test]
fn fundamental_type_predicate_stubs_use_dm_values_and_runtime_ancestry() {
    for (name, value, expected) in [
        ("isnull", DmValue::Null, 1.0),
        ("isnum", DmValue::Number(4.0), 1.0),
        ("istext", DmValue::String("x".into()), 1.0),
        ("islist", DmValue::list(vec![]), 1.0),
        ("islist", DmValue::String("x".into()), 0.0),
    ] {
        let mut vm = EcsVm::with_runtime(native_module(name, 1), Types).unwrap();
        assert_eq!(
            vm.invoke(0, vec![value]).unwrap(),
            DmValue::Number(expected)
        );
    }

    let mut vm = EcsVm::with_runtime(native_module("ismob", 1), Types).unwrap();
    let mob = vm.allocate(2).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(mob)]).unwrap(),
        DmValue::Number(1.0)
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::Null]).unwrap(),
        DmValue::Number(0.0)
    );
}

#[test]
fn findtext_accepts_a_native_regex_object() {
    let mut module = native_module("regex", 2);
    module
        .procedures
        .push(native_module("findtext", 4).procedures.remove(0));
    module.procedures[1].id = 1;
    let mut vm = EcsVm::with_runtime(module, Types).unwrap();
    let regex = vm
        .invoke(0, vec![DmValue::String("^#[0-9a-fA-F]{6}$".into())])
        .unwrap();
    assert_eq!(
        vm.invoke(1, vec![DmValue::String("#662154".into()), regex])
            .unwrap(),
        DmValue::Number(1.0)
    );
}

#[test]
fn crash_native_never_falls_through_as_a_null_result() {
    let mut vm = EcsVm::new(native_module("CRASH", 1)).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("bad target".into())]),
        Err(EcsVmError::UncaughtThrow(DmValue::String(
            "bad target".into()
        )))
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::String("diagnostic%//%[]%//%".into())])
            .unwrap(),
        DmValue::Null
    );
}

#[test]
fn empty_mir_procedure_dispatches_to_numeric_native() {
    let mut vm = EcsVm::new(native_module("round", 1)).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Number(3.75)]).unwrap(),
        DmValue::Number(3.0)
    );
}

#[test]
fn global_call_opcode_dispatches_native_procedure_id() {
    let mut module = native_module("round", 1);
    module.procedures[0].id = 1;
    module.procedures.insert(
        0,
        Procedure {
            id: 0,
            name: "caller".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::Number),
                        operation: Operation::Constant {
                            value: ConstantValue::Number(8.9),
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    Instruction {
                        result: Some(ValueId(1)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::Call {
                            target: CallTarget::Global(1),
                            arguments: CallArguments::Positional(vec![ValueId(0)]),
                        },
                        span: BytecodeSpan { start: 1, end: 2 },
                    },
                ],
                terminator: Terminator::Return { value: ValueId(1) },
                exception: None,
            }],
        },
    );
    let mut vm = EcsVm::new(module).unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(8.0));
}

#[test]
fn omitted_optional_native_argument_is_not_padded_with_null() {
    let mut module = native_module("round", 2);
    module.procedures[0].id = 1;
    module.procedures.insert(
        0,
        Procedure {
            id: 0,
            name: "caller".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::Number),
                        operation: Operation::Constant {
                            value: ConstantValue::Number(-0.5),
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    Instruction {
                        result: Some(ValueId(1)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::Call {
                            target: CallTarget::Global(1),
                            arguments: CallArguments::Positional(vec![ValueId(0)]),
                        },
                        span: BytecodeSpan { start: 1, end: 2 },
                    },
                ],
                terminator: Terminator::Return { value: ValueId(1) },
                exception: None,
            }],
        },
    );

    let mut vm = EcsVm::new(module).unwrap();
    assert_eq!(vm.invoke(0, Vec::new()).unwrap(), DmValue::Number(-1.0));
}

#[test]
fn type_natives_use_generated_runtime_hierarchy() {
    let mut vm = EcsVm::with_runtime(native_module("typesof", 1), Types).unwrap();
    let DmValue::List(result) = vm
        .invoke(0, vec![DmValue::TypePath("/datum".into())])
        .unwrap()
    else {
        panic!("typesof did not return a list")
    };
    assert_eq!(result.values(), vec![DmValue::Type(1), DmValue::Type(2)]);
}

#[test]
fn native_conversion_preserves_entity_and_list_identity() {
    let mut world = World::new();
    let entity = world.spawn(DmIdentity { type_id: 2 }).id();
    let list = DmValue::list(vec![
        DmValue::Entity(entity),
        DmValue::Type(2),
        DmValue::TypePath("/datum/example".into()),
    ]);
    let mut conversion = NativeConversion::default();
    let native = dm_to_native(&world, &list, &mut conversion).unwrap();
    let round_trip = native_to_dm(&world, native, &conversion).unwrap();
    assert_eq!(round_trip, list);
    let DmValue::List(round_trip) = round_trip else {
        unreachable!()
    };
    assert_eq!(round_trip.values()[0], DmValue::Entity(entity));
    assert_eq!(
        round_trip.values()[2],
        DmValue::TypePath("/datum/example".into())
    );
}

#[test]
fn image_native_allocates_generated_entity_with_portable_metadata() {
    let mut vm = EcsVm::with_runtime(native_module("image", 1), Types).unwrap();
    let DmValue::Entity(image) = vm
        .invoke(0, vec![DmValue::ResourcePath("icons/test.dmi".into())])
        .unwrap()
    else {
        panic!("image did not return an entity")
    };
    assert_eq!(vm.world().get::<DmIdentity>(image).unwrap().type_id, 2);
    assert!(vm.world().get::<NativeStartupObject>(image).is_some());
}

#[test]
fn image_seven_formal_shorthand_preserves_declared_arity_and_alignment() {
    let mut vm = EcsVm::with_runtime(native_module("image", 7), Types).unwrap();
    let DmValue::Entity(image) = vm
        .invoke(
            0,
            vec![
                DmValue::ResourcePath("icons/test.dmi".into()),
                DmValue::String("0".into()),
                DmValue::Null,
                DmValue::Null,
                DmValue::Null,
                DmValue::Null,
                DmValue::Null,
            ],
        )
        .unwrap()
    else {
        panic!("image did not return an entity")
    };
    let NativeStartupObject(StartupObject::Image(metadata)) =
        vm.world().get::<NativeStartupObject>(image).unwrap()
    else {
        panic!("expected image metadata")
    };
    assert_eq!(metadata.location, rustydream_native_core::NativeValue::Null);
    assert_eq!(metadata.icon_state.as_deref(), Some("0"));
    assert_eq!(metadata.pixel_y, None);
}

#[test]
fn image_first_text_shorthand_preserves_named_layer_and_direction_slots() {
    let mut vm = EcsVm::with_runtime(native_module("image", 7), Types).unwrap();
    let DmValue::Entity(image) = vm
        .invoke(
            0,
            vec![
                DmValue::String("rock_side".into()),
                DmValue::Null,
                DmValue::Null,
                DmValue::Number(3.1),
                DmValue::Number(2.0),
            ],
        )
        .unwrap()
    else {
        panic!("image did not return an entity")
    };
    let NativeStartupObject(StartupObject::Image(metadata)) =
        vm.world().get::<NativeStartupObject>(image).unwrap()
    else {
        panic!("expected image metadata")
    };
    assert_eq!(metadata.icon, rustydream_native_core::NativeValue::Null);
    assert_eq!(metadata.location, rustydream_native_core::NativeValue::Null);
    assert_eq!(metadata.icon_state.as_deref(), Some("rock_side"));
    assert_eq!(metadata.layer, Some(3.1));
    assert_eq!(metadata.direction, Some(2.0));
}
