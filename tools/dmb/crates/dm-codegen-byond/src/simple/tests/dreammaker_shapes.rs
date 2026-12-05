//! Instruction shapes that DreamMaker 516.1687 (`dm.exe`) compiles and native must match, one test per rule. Each source was
//! compiled with `dm.exe` and the procedure read back with `dmb-equiv dump-proc`; `tools/ci/dm_equiv.sh` compares the whole
//! tree the same way.
use super::*;

/// The mnemonics of a procedure body compiled from `source` with arguments `a`, `b` and `c`.
fn shape(source: &str) -> Vec<String> {
    let ast = dm_syntax::parse(source);
    let params: Vec<String> = ["a", "b", "c"].iter().map(|p| p.to_string()).collect();
    let compiled = compile_simple_proc_with_params(&ast.items[0].children, &params).unwrap();
    let mut ledger = Ledger::default();
    for (index, text) in string_texts(&compiled).iter().enumerate() {
        ledger
            .bind(reference(Table::String, text.as_str()), 100 + index as u32)
            .unwrap();
    }
    let linked = link_proc(&compiled.code, &ledger).unwrap();
    byond_dmb::bytecode::decode(&linked.words)
        .unwrap()
        .iter()
        // `PushInt n` is `PushVal n` for a small whole number (FORMAT.md).
        .map(|instruction| {
            if instruction.name == "PushInt" {
                "PushVal"
            } else {
                instruction.name
            }
            .to_string()
        })
        .collect()
}

fn proc_returning(expression: &str) -> String {
    format!("/proc/test(a, b, c)\n  return {expression}\n")
}

fn assigning(expression: &str) -> String {
    format!("/proc/test(a, b, c)\n  a = {expression}\n  return a\n")
}

#[test]
fn square_replaces_a_product_of_the_same_plain_value() {
    assert_eq!(
        shape(&proc_returning("a*a")),
        ["GetVar", "Square", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("a**2")),
        ["GetVar", "Square", "Ret", "End"]
    );
    // The left operand of another product stays a plain product; an index or a call is not a plain value.
    assert_eq!(
        shape(&proc_returning("a*a*b")),
        ["GetVar", "GetVar", "Mul", "GetVar", "Mul", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("a[1]*a[1]"))
            .iter()
            .filter(|op| *op == "Square")
            .count(),
        0
    );
}

#[test]
fn text_chains_with_a_parenthesised_sum_move_right_except_at_the_root_of_an_assignment() {
    // `"P" + (a + b) + "."`: after `return` the tail moves into the right operand, `P (a b Add) "." Add Add`.
    assert_eq!(
        shape(&proc_returning("\"P\" + (a + b) + \".\"")),
        ["PushVal", "GetVar", "GetVar", "Add", "PushVal", "Add", "Add", "Ret", "End"]
    );
    // As the whole value of an assignment the chain is left as written: `P (a b Add) Add "." Add`.
    assert_eq!(
        shape(&assigning("\"P\" + (a + b) + \".\"")),
        [
            "PushVal", "GetVar", "GetVar", "Add", "Add", "PushVal", "Add", "SetVar", "GetVar",
            "Ret", "End"
        ]
    );
    // A subtraction in the middle is not an `+` chain.
    assert_eq!(
        shape(&proc_returning("a - (b - c) - 1")),
        ["GetVar", "GetVar", "GetVar", "Sub", "Sub", "PushVal", "Sub", "Ret", "End"]
    );
}

#[test]
fn constants_decide_short_circuit_chains() {
    // `a && 1 && b` is `a && b`; `a && 0 && b` ends at the 0; `a || null || b` is `a || b`.
    assert_eq!(
        shape(&proc_returning("a && 1 && b")),
        ["GetVar", "JmpAnd", "GetVar", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("a && 0 && b")),
        ["GetVar", "JmpAnd", "PushVal", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("a || null || b")),
        ["GetVar", "JmpOr", "GetVar", "Ret", "End"]
    );
    // A constant text decides a ternary and `!`.
    assert_eq!(
        shape(&proc_returning("\"x\" ? a : b")),
        ["GetVar", "Ret", "End"]
    );
    assert_eq!(shape(&proc_returning("!\"x\"")), ["PushVal", "Ret", "End"]);
}

#[test]
fn rgb_of_constants_is_text() {
    assert_eq!(
        shape(&proc_returning("rgb(80,80,80,230)")),
        ["PushVal", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("rgb(a,80,80,230)"))
            .last()
            .map(String::as_str),
        Some("End")
    );
    assert!(shape(&proc_returning("rgb(a,80,80,230)")).contains(&"Rgba".to_string()));
    // rgb2num of constant color text is the list of components.
    assert_eq!(
        shape(&proc_returning("rgb2num(\"#30e028\")")),
        ["PushVal", "PushVal", "PushVal", "NewList", "Ret", "End"]
    );
}

#[test]
fn two_argument_image_has_its_own_opcode() {
    assert_eq!(
        shape(&proc_returning("image(a, b)")),
        ["GetVar", "GetVar", "NewImage", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("image(a)")),
        ["GetVar", "NewImageArgs", "Ret", "End"]
    );
}

#[test]
fn pick_thresholds_add_the_whole_number_share_of_each_choice() {
    let ast = dm_syntax::parse("/proc/test()\n  return pick(1, 2, 3, 4)\n");
    let compiled = compile_simple_proc_with_params(&ast.items[0].children, &[]).unwrap();
    let linked = link_proc(&compiled.code, &Ledger::default()).unwrap();
    let decoded = byond_dmb::bytecode::decode(&linked.words).unwrap();
    let pick = decoded
        .iter()
        .find(|ins| ins.opcode == 0x79)
        .expect("PickSwitch");
    let thresholds: Vec<u32> = match pick.typed_operands().unwrap().first() {
        Some(byond_dmb::bytecode::Operand::PickSwitch { cases, .. }) => {
            cases.iter().map(|(w, _)| *w).collect()
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(thresholds, [16383, 32766, 49149]);
}

#[test]
fn switch_tables_list_a_cases_alternatives_last_to_first_and_ranges_before_values() {
    let ast = dm_syntax::parse(
        "/proc/test(a)\n  switch(a)\n    if(1, 2, 3)\n      return 1\n    if(10 to 20, 30 to 40)\n      return 2\n    if(7)\n      return 3\n",
    );
    let compiled = compile_simple_proc_with_params(&ast.items[0].children, &["a".into()]).unwrap();
    let linked = link_proc(&compiled.code, &Ledger::default()).unwrap();
    let decoded = byond_dmb::bytecode::decode(&linked.words).unwrap();
    let switch = decoded
        .iter()
        .find(|ins| ins.opcode == 0x7a)
        .expect("SwitchRange");
    match switch.typed_operands().unwrap().first() {
        Some(byond_dmb::bytecode::Operand::RangeSwitch { ranges, exact, .. }) => {
            let number = |v: &byond_dmb::operands::Value| f32::from_bits(v.number_bits().unwrap());
            assert_eq!(
                ranges
                    .iter()
                    .map(|(low, _, _)| number(low))
                    .collect::<Vec<_>>(),
                [30.0, 10.0]
            );
            assert_eq!(
                exact.iter().map(|(v, _)| number(v)).collect::<Vec<_>>(),
                [3.0, 2.0, 1.0, 7.0]
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn self_call_without_arguments_has_its_own_opcode() {
    assert_eq!(
        shape("/proc/test(a)\n  return .()\n"),
        ["CallSelf", "Ret", "End"]
    );
}

#[test]
fn range_loops_fuse_the_producer_into_the_iterator() {
    let ops = shape("/proc/test(a)\n  for(var/x in range(a, a))\n    a++\n  return a\n");
    assert!(
        ops.contains(&"IterLoad".to_string()) && !ops.contains(&"Range".to_string()),
        "{ops:?}"
    );
}

#[test]
fn a_name_statement_emits_nothing() {
    assert_eq!(
        shape("/proc/test(a)\n  a\n  return 1\n"),
        ["PushVal", "Ret", "End"]
    );
}

#[test]
fn bit_operators_bind_looser_than_comparison_and_in_binds_loosest() {
    let parse = |source: &str| dm_syntax::parse_expression(source).expr.unwrap();
    // `a == b | c` is `(a == b) | c`; `a << b < c` is `a << (b < c)`.
    assert!(
        matches!(&parse("a == b | c").kind, dm_syntax::ExprKind::Binary { op, .. } if op == "|")
    );
    assert!(
        matches!(&parse("a << b < c").kind, dm_syntax::ExprKind::Binary { op, .. } if op == "<<")
    );
    // `a in b ? c : d` is `a in (b ? c : d)` and `a || b in c` is `(a || b) in c`.
    assert!(
        matches!(&parse("a in b ? c : d").kind, dm_syntax::ExprKind::Binary { op, rhs, .. }
        if op == "in" && matches!(rhs.kind, dm_syntax::ExprKind::Conditional { .. }))
    );
    assert!(
        matches!(&parse("a || b in c").kind, dm_syntax::ExprKind::Binary { op, .. } if op == "in")
    );
    // `<>` is `!=`.
    assert!(matches!(&parse("a <> b").kind, dm_syntax::ExprKind::Binary { op, .. } if op == "!="));
}

/// The strings a procedure interns, in order.
fn strings_of(source: &str) -> Vec<String> {
    let ast = dm_syntax::parse(source);
    let params: Vec<String> = ["a", "b", "c"].iter().map(|p| p.to_string()).collect();
    string_texts(&compile_simple_proc_with_params(&ast.items[0].children, &params).unwrap())
}

fn statement(text: &str) -> String {
    format!("/proc/test(a, b, c)\n  {text}\n")
}

#[test]
fn a_store_through_a_safe_chain_tests_each_receiver_and_stores_after_the_last() {
    // `a?.b.c = v`: the value follows the guard, saved registers are restored on the way out.
    assert_eq!(
        shape(&statement("a?.b.c = 6")),
        [
            "GetVar",
            "SetCachePopJmpIfNull",
            "PushCache",
            "PushVal",
            "PopCache",
            "SetVar",
            "End"
        ]
    );
    assert_eq!(
        shape(&statement("a?.b.c += 6")),
        [
            "GetVar",
            "SetCachePopJmpIfNull",
            "PushCache",
            "PushVal",
            "PopCache",
            "AugAdd",
            "End"
        ]
    );
    // `a?.b?.c = v`: the second receiver is read from the cache the first guard set; its null path restores the register
    // the first guard saved.
    assert_eq!(
        shape(&statement("a?.b?.c = 6")),
        [
            "GetVar",
            "SetCachePopJmpIfNull",
            "PushCache",
            "GetVar",
            "SetCachePopJmpIfNull",
            "PushCache",
            "PushVal",
            "PopCache",
            "SetVar",
            "PopCache",
            "End"
        ]
    );
}

#[test]
fn a_bare_null_before_equals_is_the_text_null() {
    // `list(null = a)` is keyed by the text "null", as `list(word = a)` is keyed by "word".
    assert!(strings_of(&proc_returning("list(null = a)")).contains(&"null".to_string()));
    assert!(strings_of(&proc_returning("list(word = a)")).contains(&"word".to_string()));
}

#[test]
fn an_assignment_value_through_a_parenthesised_receiver_keeps_its_value_with_push_top() {
    assert_eq!(
        shape(&proc_returning("(a.b = 5)")),
        ["PushVal", "SetVarExpr", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("((a).b = 5)")),
        ["PushVal", "PushTop", "GetVar", "SetVar", "SetVar", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("((a.b).c = 5)")),
        ["PushVal", "PushTop", "GetVar", "SetVar", "SetVar", "Ret", "End"]
    );
}

#[test]
fn digests_and_character_codes_of_constant_text_are_constants() {
    assert_eq!(
        shape(&proc_returning("md5(\"abc\")")),
        ["PushVal", "Ret", "End"]
    );
    assert!(strings_of(&proc_returning("md5(\"abc\")"))
        .contains(&"900150983cd24fb0d6963f7d28e17f72".to_string()));
    assert!(strings_of(&proc_returning("md5(\"\")"))
        .contains(&"d41d8cd98f00b204e9800998ecf8427e".to_string()));
    assert!(strings_of(&proc_returning("md5(\"a\" + \"b\")"))
        .contains(&"187ef4436122d1cc2f40dc2b92f0eba0".to_string()));
    assert!(strings_of(&proc_returning("sha1(\"abc\")"))
        .contains(&"a9993e364706816aba3e25717850c26c9cd0d89d".to_string()));
    assert!(strings_of(&proc_returning("sha1(\"\")"))
        .contains(&"da39a3ee5e6b4b0d3255bfef95601890afd80709".to_string()));
    // A value that is not a constant text is a call.
    assert_eq!(
        shape(&proc_returning("md5(a)")),
        ["GetVar", "Md5", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("md5(1)")),
        ["PushVal", "Md5", "Ret", "End"]
    );
    // The code of the first character is a number; a position keeps the call.
    assert_eq!(
        shape(&proc_returning("text2ascii(\"A\")")),
        ["PushVal", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("text2ascii(\"\")")),
        ["PushVal", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("text2ascii(\"AB\", 2)")),
        ["PushVal", "PushVal", "Text2Ascii", "Ret", "End"]
    );
}

/// The mnemonics of `/datum/foo/proc/test(O, L, a)` where `/datum/foo` has `var/default`, `O` is a `/datum/bar` (with
/// `var/value`) and `L` a `/list`.
fn owner_shape(body: &str) -> Vec<String> {
    let source = format!("/proc/test(O, L, a)\n{body}");
    let ast = dm_syntax::parse(&source);
    assert!(ast.diagnostics.is_empty(), "{:?}", ast.diagnostics);
    let mut bindings = LowerBindings {
        parameters: ["O", "L", "a"].iter().map(|p| p.to_string()).collect(),
        current_type_path: Some("/datum/foo".into()),
        ..Default::default()
    };
    bindings.fields.insert("default".into());
    bindings.parameter_types.insert("O".into(), "/datum/bar".into());
    bindings.parameter_types.insert("L".into(), "/list".into());
    let compiled = compile_simple_proc_with_bindings(&ast.items[0].children, &bindings).unwrap();
    let mut ledger = Ledger::default();
    for (index, text) in string_texts(&compiled).iter().enumerate() {
        ledger
            .bind(reference(Table::String, text.as_str()), 100 + index as u32)
            .unwrap();
    }
    let linked = link_proc(&compiled.code, &ledger).unwrap();
    byond_dmb::bytecode::decode(&linked.words)
        .unwrap()
        .iter()
        .map(|instruction| instruction.name.to_string())
        .collect()
}

/// `||=` and `&&=` save the cache register around a right side that reads through it, and an instance field read
/// implicitly from `src` (`default`) does: its operand loads `src` into the cache register. dm.exe 516.1687 output, read
/// back with `dmb-equiv dump-proc`.
#[test]
fn logical_assignment_saves_the_cache_around_an_implicit_src_field() {
    assert_eq!(
        owner_shape("  L[\"k\"] ||= default\n"),
        [
            "GetVar", "PushVal", "SetVar", "SetVar", "GetVar", "Test", "Jnz", "PushCache", "GetVar", "PopCache",
            "SetVar", "End"
        ]
    );
    assert_eq!(
        owner_shape("  L[\"k\"] &&= default\n"),
        [
            "GetVar", "PushVal", "SetVar", "SetVar", "GetVar", "Test", "Jz", "PushCache", "GetVar", "PopCache",
            "SetVar", "End"
        ]
    );
    assert_eq!(
        owner_shape("  return (L[\"k\"] ||= default)\n"),
        [
            "GetVar", "PushVal", "SetVar", "SetVar", "GetVar", "JmpOr", "PushCache", "GetVar", "PopCache",
            "SetVarExpr", "Ret", "End"
        ]
    );
    for body in ["  O.value ||= default\n", "  O.value ||= src.default\n", "  O.value ||= O.value\n"] {
        assert_eq!(
            owner_shape(body),
            ["GetVar", "Test", "Jnz", "PushCache", "GetVar", "PopCache", "SetVar", "End"],
            "{body}"
        );
    }
    assert_eq!(
        owner_shape("  return (O.value ||= default)\n"),
        ["GetVar", "JmpOr", "PushCache", "GetVar", "PopCache", "SetVarExpr", "Ret", "End"]
    );
    // A src field target saves the cache around a src field value too, but not around an argument.
    assert_eq!(
        owner_shape("  default &&= default\n"),
        ["GetVar", "Test", "Jz", "PushCache", "GetVar", "PopCache", "SetVar", "End"]
    );
    assert_eq!(
        owner_shape("  default ||= a\n"),
        ["GetVar", "Test", "Jnz", "GetVar", "SetVar", "End"]
    );
    assert_eq!(
        owner_shape("  default ||= O.value\n"),
        ["GetVar", "Test", "Jnz", "PushCache", "GetVar", "PopCache", "SetVar", "End"]
    );
    // A local or argument target needs no saved register; neither does a plain argument value or constant text.
    assert_eq!(
        owner_shape("  a ||= default\n"),
        ["GetVar", "Test", "Jnz", "GetVar", "SetVar", "End"]
    );
    assert_eq!(
        owner_shape("  O.value ||= a\n"),
        ["GetVar", "Test", "Jnz", "GetVar", "SetVar", "End"]
    );
    assert_eq!(
        owner_shape("  O.value ||= \"\\[default]\"\n"),
        ["GetVar", "Test", "Jnz", "PushVal", "SetVar", "End"]
    );
}

fn body(lines: &str) -> String {
    format!("/proc/test(a, b, c)\n{lines}")
}

/// `%%`, `%%=` and `:=` (BYOND 515) lower to Modulo, AugModulo and AssignInto; a constant `%%` folds.
#[test]
fn byond_515_operators_lower_as_dreammaker_does() {
    assert_eq!(shape(&proc_returning("a %% b")), ["GetVar", "GetVar", "Modulo", "Ret", "End"]);
    assert_eq!(
        shape(&proc_returning("a %% b * c")),
        ["GetVar", "GetVar", "Modulo", "GetVar", "Mul", "Ret", "End"]
    );
    assert_eq!(shape(&proc_returning("7.5 %% 2")), ["PushVal", "Ret", "End"]);
    assert_eq!(shape(&proc_returning("(-7) %% 3")), ["PushVal", "Ret", "End"]);
    assert_eq!(
        shape(&body("  a %%= b\n  return a\n")),
        ["GetVar", "AugModulo", "GetVar", "Ret", "End"]
    );
    assert_eq!(
        shape(&body("  a := b\n  return a\n")),
        ["GetVar", "AssignInto", "GetVar", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("(a := b)")),
        ["GetVar", "AssignInto", "PushEval", "Ret", "End"]
    );
    assert_eq!(
        shape(&proc_returning("(a %%= b)")),
        ["GetVar", "AugModulo", "PushEval", "Ret", "End"]
    );
}

/// `x = a in L` is `(x = a) in L`: the assignment's value is the membership test's left side.
#[test]
fn assignment_binds_tighter_than_in() {
    assert_eq!(
        shape(&body("  a = b in c\n  return a\n")),
        ["GetVar", "GetVar", "SetVarExpr", "IsIn", "GetVar", "Ret", "End"]
    );
}

/// `del(src)` ends the procedure, and DreamMaker still compiles what follows it, in a global procedure too.
#[test]
fn statements_after_del_src_are_compiled() {
    assert_eq!(
        shape(&body("  del(src)\n  a = 2\n  return a\n")),
        ["GetVar", "PushVal", "SetVar", "Del", "End", "PushVal", "SetVar", "GetVar", "Ret", "End"]
    );
    assert_eq!(
        shape(&body("  if(a)\n    del(src)\n    a = 3\n  return a\n")),
        [
            "GetVar", "Test", "Jz", "GetVar", "PushVal", "SetVar", "Del", "End", "PushVal", "SetVar", "GetVar", "Ret",
            "End"
        ]
    );
    // A statement after it is checked: an undefined name is an error.
    let ast = dm_syntax::parse("/proc/test(a)\n  del(src)\n  missing_name = 1\n");
    assert!(compile_simple_proc_with_params(&ast.items[0].children, &["a".into()]).is_err());
}

/// `break`/`continue` in a `spawn` body jump in the enclosing loop and a nested `for-in` saves the iterator, exactly as
/// DreamMaker compiles them (dm.exe 516.1687 accepts the form and emits these jumps).
#[test]
fn loop_jumps_inside_spawn_match_dreammaker() {
    assert_eq!(
        shape(&body("  while(a)\n    spawn()\n      break\n    a--\n  return a\n")),
        ["GetVar", "Test", "Jz", "PushVal", "Spawn", "Jmp", "End", "Dec", "JmpLoop", "GetVar", "Ret", "End"]
    );
    assert_eq!(
        shape(&body("  for(var/i in 1 to 3)\n    spawn()\n      continue\n  return a\n")),
        [
            "PushVal", "SetVar", "PushVal", "PushVal", "Check2Numbers", "ForRange", "PushVal", "Spawn", "JmpLoop", "End",
            "JmpLoop", "PopN", "GetVar", "Ret", "End"
        ]
    );
    assert_eq!(
        shape(&body("  try\n    while(a)\n      spawn()\n        break\n  catch\n  return a\n")),
        ["Try", "GetVar", "Test", "Jz", "PushVal", "Spawn", "Catch", "End", "JmpLoop", "Catch", "Pop", "GetVar", "Ret", "End"]
    );
}

/// A C-style `for` declaration stores null each time the loop is entered, before any initializer.
#[test]
fn c_style_for_declaration_stores_null_on_entry() {
    assert_eq!(
        shape(&body("  for(var/i; i < 3; i++)\n    a++\n  return a\n")),
        ["PushVal", "SetVar", "GetVar", "PushVal", "Tl", "Test", "Jz", "Inc", "Inc", "JmpLoop", "GetVar", "Ret", "End"]
    );
    assert_eq!(
        shape(&body("  for(var/i = 0; i < 3; i++)\n    a++\n  return a\n")),
        [
            "PushVal", "SetVar", "PushVal", "SetVar", "GetVar", "PushVal", "Tl", "Test", "Jz", "Inc", "Inc", "JmpLoop",
            "GetVar", "Ret", "End"
        ]
    );
    assert_eq!(
        shape(&body("  for(var/k in 1 to 2)\n    for(var/i; i < 3; i++)\n      a++\n  return a\n")),
        [
            "PushVal", "SetVar", "PushVal", "PushVal", "Check2Numbers", "ForRange", "PushVal", "SetVar", "GetVar",
            "PushVal", "Tl", "Test", "Jz", "Inc", "Inc", "JmpLoop", "JmpLoop", "PopN", "GetVar", "Ret", "End"
        ]
    );
}
