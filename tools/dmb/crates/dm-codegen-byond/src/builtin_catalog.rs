pub use dm_ir::builtin_catalog::*;

#[cfg(test)]
mod tests {
    use super::*;
    use byond_dmb::{bytecode, dmb::Dmb};

    const NATIVE: &[u8] =
        include_bytes!("../../../fixtures/native_compiler/builtin_catalog.native.bin");

    #[test]
    fn missing_builtin_signatures_match_native() {
        let native = Dmb::from_bytes(include_bytes!(
            "../../../fixtures/native_compiler/builtin_missing.native.bin"
        ))
        .unwrap();
        let ast = dm_syntax::parse(include_str!(
            "../../../fixtures/native_compiler/builtin_missing.dm"
        ));
        assert!(ast.diagnostics.is_empty());
        let parameters = ["A", "B", "C", "D", "E", "F"].map(String::from).to_vec();
        for item in &ast.items {
            let path = item.header.split('(').next().unwrap();
            let tail = path.strip_prefix("/proc/probe_").unwrap();
            let (name, arity) = tail.rsplit_once('_').unwrap();
            let spec = lookup_with_arity(name, arity.parse().unwrap()).unwrap();
            let compiled =
                crate::compile_simple_proc_with_params(&item.children, &parameters).unwrap();
            let linked = crate::link_proc(&compiled.code, &crate::Ledger::default()).unwrap();
            let actual = bytecode::decode(&linked.words).unwrap();
            let id = native
                .procs
                .iter()
                .position(|proc| native.string(proc.strings[0]) == Some(path.as_bytes()))
                .unwrap();
            let expected = bytecode::decode(native.proc_code_words(id).unwrap()).unwrap();
            let prefix = |code: Vec<byond_dmb::bytecode::Instruction>| {
                let at = code
                    .iter()
                    .position(|instruction| instruction.opcode == spec.opcode)
                    .unwrap();
                let end = at + 1 + usize::from(spec.post_opcode.is_some());
                code[..end]
                    .iter()
                    .map(|instruction| (instruction.opcode, instruction.operands.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(prefix(actual), prefix(expected), "{path}");
        }
    }

    #[test]
    fn additional_builtin_signatures_match_native() {
        let native = Dmb::from_bytes(include_bytes!(
            "../../../fixtures/native_compiler/builtin_additional.native.bin"
        ))
        .unwrap();
        let ast = dm_syntax::parse(include_str!(
            "../../../fixtures/native_compiler/builtin_additional.dm"
        ));
        assert!(ast.diagnostics.is_empty());
        let parameters = ["A", "B", "C", "D", "E", "F"].map(String::from).to_vec();
        for item in &ast.items {
            let path = item.header.split('(').next().unwrap();
            let tail = path.strip_prefix("/proc/probe_").unwrap();
            let (name, arity) = tail.rsplit_once('_').unwrap();
            if name == "gradient" {
                continue;
            }
            let spec = lookup_with_arity(name, arity.parse().unwrap()).unwrap();
            let compiled =
                crate::compile_simple_proc_with_params(&item.children, &parameters).unwrap();
            let linked = crate::link_proc(&compiled.code, &crate::Ledger::default()).unwrap();
            let actual = bytecode::decode(&linked.words).unwrap();
            let id = native
                .procs
                .iter()
                .position(|proc| native.string(proc.strings[0]) == Some(path.as_bytes()))
                .unwrap();
            let expected = bytecode::decode(native.proc_code_words(id).unwrap()).unwrap();
            let prefix = |code: Vec<byond_dmb::bytecode::Instruction>| {
                let at = code
                    .iter()
                    .position(|instruction| instruction.opcode == spec.opcode)
                    .unwrap();
                let end = at + 1 + usize::from(spec.post_opcode.is_some());
                code[..end]
                    .iter()
                    .map(|instruction| (instruction.opcode, instruction.operands.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(prefix(actual), prefix(expected), "{path}");
        }
    }

    #[test]
    fn catalog_matches_native_dreammaker_procs() {
        let dmb = Dmb::from_bytes(NATIVE).unwrap();
        let names = [
            "abs",
            "sin",
            "cos",
            "tan",
            "arcsin",
            "arccos",
            "arctan",
            "sqrt",
            "log",
            "round",
            "floor",
            "ceil",
            "length",
            "length_char",
            "lowertext",
            "uppertext",
            "num2text",
            "text2num",
            "isnull",
            "isnum",
            "istext",
            "islist",
            "ispath",
            "isfile",
            "isicon",
            "isloc",
            "ismob",
            "isobj",
            "isarea",
            "isturf",
            "get_dir",
            "get_dist",
            "get_step",
            "get_step_towards",
            "get_step_rand",
            "get_step_away",
            "turn",
            "locate",
            "hascall",
            "fcopy",
            "fdel",
            "fexists",
            "file2text",
            "text2file",
            "flist",
            "fcopy_rsc",
            "text2path",
            "params2list",
            "list2params",
            "typesof",
            "sorttextEx",
            "findlasttext",
            "findlasttextEx",
            "spantext",
            "nonspantext",
            "jointext",
            "splittext",
            "prob",
            "md5",
            "sha1",
            "json_encode",
            "json_decode",
            "html_encode",
            "html_decode",
            "url_encode",
            "url_decode",
            "ckey",
            "ckeyEx",
            "sorttext",
            "ascii2text",
            "text2ascii",
            "copytext_char",
            "findtextEx",
            "rgb",
            "matrix",
            "time2text",
            "rgb2num",
            "replacetext",
            "replacetextEx",
        ];
        for name in names {
            let spec = lookup(name).unwrap();
            let path = format!("/proc/catalog_{name}");
            let (index, _) = dmb
                .procs
                .iter()
                .enumerate()
                .find(|(_, proc)| dmb.string(proc.strings[0]) == Some(path.as_bytes()))
                .unwrap_or_else(|| panic!("missing native fixture for {name}"));
            let code = bytecode::decode(dmb.proc_code_words(index).unwrap()).unwrap();
            let instruction = code
                .iter()
                .find(|instruction| instruction.opcode == spec.opcode)
                .unwrap_or_else(|| panic!("wrong opcode for {name}: {code:?}"));
            let expected_operands = match spec.count_operand {
                OpcodeCountPolicy::None => vec![],
                OpcodeCountPolicy::EmittedArgs => vec![spec.min_args as u32],
                OpcodeCountPolicy::Fixed(value) => vec![value],
            };
            assert_eq!(instruction.operands, expected_operands, "{name}");
            if let Some(post) = spec.post_opcode {
                let position = code
                    .iter()
                    .position(|instruction| instruction.opcode == spec.opcode)
                    .unwrap();
                assert_eq!(
                    code.get(position + 1).map(|instruction| instruction.opcode),
                    Some(post),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn optional_null_and_count_operand_match_native_stack() {
        let dmb = Dmb::from_bytes(NATIVE).unwrap();
        let proc_code = |name: &str| {
            let path = format!("/proc/catalog_{name}");
            let (index, _) = dmb
                .procs
                .iter()
                .enumerate()
                .find(|(_, proc)| dmb.string(proc.strings[0]) == Some(path.as_bytes()))
                .unwrap();
            bytecode::decode(dmb.proc_code_words(index).unwrap()).unwrap()
        };
        let one = proc_code("url_encode");
        let two = proc_code("url_encode2");
        assert!(one
            .iter()
            .any(|instruction| { instruction.opcode == 0x60 && instruction.operands == [0, 0] }));
        assert!(!two.iter().any(|instruction| instruction.opcode == 0x60));
        let three = proc_code("sorttext3");
        assert!(three
            .iter()
            .any(|instruction| { instruction.opcode == 0x72 && instruction.operands == [3] }));
        let opcodes = |name| {
            proc_code(name)
                .iter()
                .map(|instruction| instruction.opcode)
                .collect::<Vec<_>>()
        };
        assert_eq!(&opcodes("text2ascii")[..3], &[0x33, 0x60, 0xdb]);
        assert_eq!(&opcodes("copytext_char")[..4], &[0x33, 0x33, 0x60, 0x14e]);
        assert_eq!(&opcodes("findtextEx")[..5], &[0x33, 0x33, 0x50, 0x60, 0x70]);
        assert_eq!(&opcodes("rgb2num")[..3], &[0x33, 0x50, 0x162]);
        assert_eq!(
            &opcodes("replacetext")[..6],
            &[0x33, 0x33, 0x33, 0x50, 0x60, 0x130]
        );
        assert_eq!(
            &opcodes("replacetext4")[..6],
            &[0x33, 0x33, 0x33, 0x33, 0x60, 0x130]
        );
        assert_eq!(
            &opcodes("replacetext5")[..6],
            &[0x33, 0x33, 0x33, 0x33, 0x33, 0x130]
        );
        assert_eq!(
            lookup("url_encode").unwrap().trailing_defaults,
            &[DefaultValue::Null]
        );
        assert!(opcodes("locate1").contains(&0x5b));
        assert!(opcodes("locate2").contains(&0x97));
        assert_eq!(&opcodes("get_step_away")[..4], &[0x33, 0x33, 0x60, 0x92]);
        assert_eq!(&opcodes("get_step_away3")[..4], &[0x33, 0x33, 0x33, 0x92]);
        assert!(lookup("exp").is_none());
    }

    #[test]
    fn named_image_and_animate_use_associative_argument_lists() {
        let native = Dmb::from_bytes(NATIVE).unwrap();
        for (name, count, call_opcode) in [
            ("image_named", 3, 0xd3),
            ("image_mixed", 2, 0xd3),
            ("animate_named", 3, 0x128),
        ] {
            let path = format!("/proc/catalog_{name}");
            let index = native
                .procs
                .iter()
                .position(|proc| native.string(proc.strings[0]) == Some(path.as_bytes()))
                .unwrap();
            let code = bytecode::decode(native.proc_code_words(index).unwrap()).unwrap();
            let assoc = code
                .iter()
                .position(|instruction| instruction.opcode == 0xc8)
                .unwrap();
            assert_eq!(code[assoc].operands, [count], "{name}");
            assert_eq!(code[assoc + 1].opcode, call_opcode, "{name}");
        }
        for (name, opcode, operands) in [
            ("image_one", 0xd4, vec![1]),
            ("animate_one", 0x129, vec![]),
            ("animate_two", 0x129, vec![]),
        ] {
            let path = format!("/proc/catalog_{name}");
            let index = native
                .procs
                .iter()
                .position(|proc| native.string(proc.strings[0]) == Some(path.as_bytes()))
                .unwrap();
            let code = bytecode::decode(native.proc_code_words(index).unwrap()).unwrap();
            let call = code
                .iter()
                .find(|instruction| instruction.opcode == opcode)
                .unwrap();
            assert_eq!(call.operands, operands, "{name}");
            if name == "animate_two" {
                assert_eq!(code[0].opcode, 0x33);
                assert_eq!(code[1].opcode, 0x129);
            }
        }
    }

    #[test]
    fn matrix_and_time2text_optional_forms_match_native_bodies() {
        let native = Dmb::from_bytes(NATIVE).unwrap();
        for (name, expression, parameters) in [
            (
                "matrix6",
                "matrix(a,b,c,d,e,f)",
                vec!["a", "b", "c", "d", "e", "f"],
            ),
            ("time2text1", "time2text(a)", vec!["a"]),
            ("time2text2", "time2text(a,b)", vec!["a", "b"]),
        ] {
            let path = format!("/proc/catalog_{name}");
            let source = format!(
                "{path}({})\n    return {expression}\n",
                parameters.join(",")
            );
            let ast = dm_syntax::parse(&source);
            assert!(ast.diagnostics.is_empty());
            let parameters = parameters.into_iter().map(String::from).collect::<Vec<_>>();
            let compiled =
                crate::compile_simple_proc_with_params(&ast.items[0].children, &parameters)
                    .unwrap();
            let linked = crate::link_proc(&compiled.code, &crate::Ledger::default()).unwrap();
            let id = native
                .procs
                .iter()
                .position(|proc| native.string(proc.strings[0]) == Some(path.as_bytes()))
                .unwrap();
            assert_eq!(linked.words, native.proc_code_words(id).unwrap(), "{path}");
        }
    }

    #[test]
    fn generator_and_alist_native_special_forms() {
        let native = Dmb::from_bytes(include_bytes!(
            "../../../fixtures/native_compiler/generator_alist.native.bin"
        ))
        .unwrap();
        let code = |name: &str| {
            let path = format!("/proc/probe_{name}");
            let index = native
                .procs
                .iter()
                .position(|proc| native.string(proc.strings[0]) == Some(path.as_bytes()))
                .unwrap();
            bytecode::decode(native.proc_code_words(index).unwrap()).unwrap()
        };
        for (name, arity) in [
            ("generator_num", 3),
            ("generator_four", 4),
            ("generator_vector", 3),
        ] {
            let instructions = code(name);
            assert_eq!(instructions[0].opcode, 0x60);
            assert_eq!(instructions[0].operands[0], 6);
            assert_eq!(
                native.string(instructions[0].operands[1]),
                Some(b"/generator".as_slice())
            );
            assert!(instructions
                .iter()
                .any(|instruction| instruction.opcode == 1 && instruction.operands == [arity]));
        }
        let named = code("generator_named");
        let assoc = named
            .iter()
            .position(|instruction| instruction.opcode == 0xc8)
            .unwrap();
        assert_eq!(named[assoc].operands, [3]);
        assert_eq!(named[assoc + 1].opcode, 0xcf);
        assert!(code("alist_pairs")
            .iter()
            .any(|instruction| instruction.opcode == 0x17c && instruction.operands == [2]));
        assert!(code("alist_empty")
            .iter()
            .any(|instruction| instruction.opcode == 0x17c && instruction.operands == [0]));
    }

    #[test]
    fn view_catalog_forms_match_native() {
        let native = Dmb::from_bytes(include_bytes!(
            "../../../fixtures/native_compiler/view_orange.native.bin"
        ))
        .unwrap();
        let spec = lookup("view").unwrap();
        assert_eq!((spec.opcode, spec.min_args, spec.max_args), (0x1b, 0, 2));
        assert_eq!(spec.trailing_defaults, &[DefaultValue::Null, DefaultValue::Null]);
        for (name, expression, parameters) in [
            ("zero", "view()", vec![]),
            ("one", "view(6)", vec![]),
            ("two", "view(6, A)", vec!["A"]),
        ] {
            let path = format!("/proc/probe_view_{name}");
            let source = format!(
                "{path}({})\n    return {expression}\n",
                parameters.join(",")
            );
            let ast = dm_syntax::parse(&source);
            assert!(ast.diagnostics.is_empty());
            let parameters = parameters.into_iter().map(String::from).collect::<Vec<_>>();
            let compiled =
                crate::compile_simple_proc_with_params(&ast.items[0].children, &parameters)
                    .unwrap();
            let linked = crate::link_proc(&compiled.code, &crate::Ledger::default()).unwrap();
            let id = native
                .procs
                .iter()
                .position(|proc| native.string(proc.strings[0]) == Some(path.as_bytes()))
                .unwrap();
            assert_eq!(linked.words, native.proc_code_words(id).unwrap(), "{path}");
        }
    }

    #[test]
    fn orange_special_operand_and_turf_membership_match_native() {
        let native = Dmb::from_bytes(include_bytes!(
            "../../../fixtures/native_compiler/view_orange.native.bin"
        ))
        .unwrap();
        for name in ["zero", "one", "two"] {
            let path = format!("/proc/probe_orange_{name}");
            let id = native
                .procs
                .iter()
                .position(|proc| native.string(proc.strings[0]) == Some(path.as_bytes()))
                .unwrap();
            let code = bytecode::decode(native.proc_code_words(id).unwrap()).unwrap();
            let orange = code
                .iter()
                .find(|instruction| instruction.name == "ORange")
                .unwrap();
            assert_eq!(orange.operands, [0xae]);
        }
        let id = native
            .procs
            .iter()
            .position(|proc| native.string(proc.strings[0]) == Some(b"/proc/probe_turf_in_orange"))
            .unwrap();
        let code = bytecode::decode(native.proc_code_words(id).unwrap()).unwrap();
        assert_eq!(
            code.iter()
                .map(|instruction| instruction.name)
                .collect::<Vec<_>>(),
            ["PushInt", "PushVal", "ORange", "PushVal", "IsIn", "GetFlag", "Pick", "Ret", "End"]
        );
        assert_eq!(code[4].operands, [5]);
    }
}

#[path = "builtin_named_calls.rs"]
mod named_calls;
pub use named_calls::is_intrinsic_named_call;
