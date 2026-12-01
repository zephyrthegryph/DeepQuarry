use super::*;
use crate::parse;

#[test]
fn scoped_label_preserves_nested_body_and_targeted_control() {
    let source = "/proc/test(L)\n    if(L)\n        outer_loop:\n            for(var/x in L)\n                break outer_loop\n    if(L)\n        outer_loop:\n            for(var/x in L)\n                continue outer_loop\n";
    let ast = parse(source);
    assert!(ast.diagnostics.is_empty(), "{:?}", ast.diagnostics);
    let parsed = parse_proc_body(&ast.items[0]);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    assert_eq!(parsed.statements.len(), 2);
    for (index, control) in parsed.statements.iter().enumerate() {
        let StatementKind::If { then_branch, .. } = &control.kind else {
            panic!("expected if");
        };
        let StatementKind::Label {
            name,
            body: label_body,
        } = &then_branch[0].kind
        else {
            panic!("expected scoped label");
        };
        assert_eq!(name, "outer_loop");
        let StatementKind::For {
            body: loop_body, ..
        } = &label_body[0].kind
        else {
            panic!("expected nested for");
        };
        if index == 0 {
            assert!(
                matches!(&loop_body[0].kind, StatementKind::BreakLabel(label) if label == "outer_loop")
            );
        } else {
            assert!(
                matches!(&loop_body[0].kind, StatementKind::ContinueLabel(label) if label == "outer_loop")
            );
        }
    }
}

#[test]
fn nested_control_and_absolute_spans() {
    let source = "/proc/test(L)\n    var/x = 0\n    for(var/i in L)\n        if(i)\n            x += i\n        else\n            helper()\n    while(x)\n        x = x - 1\n    return x\n";
    let ast = parse(source);
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert_eq!(body.statements.len(), 4);
    let StatementKind::For {
        control: ForControl::Each { binding, iterable },
        body: loop_body,
    } = &body.statements[1].kind
    else {
        panic!("expected foreach")
    };
    assert_eq!(binding, "var/i");
    assert_eq!(&source[iterable.span.range()], "L");
    let StatementKind::If {
        then_branch,
        else_branch,
        ..
    } = &loop_body[0].kind
    else {
        panic!("expected if")
    };
    assert!(matches!(then_branch[0].kind, StatementKind::Assign { .. }));
    assert!(matches!(else_branch[0].kind, StatementKind::Call(_)));
    assert!(matches!(
        body.statements[2].kind,
        StatementKind::While { .. }
    ));
}

#[test]
fn switch_string_labels_do_not_become_numeric_ranges() {
    let ast = parse("/proc/test(choice)\n    switch(choice)\n        if(\"Ready to Hatch\") return 1\n        if(\"Switch to STANDARD\", \"Switch to BROAD\") return 2\n        if(1 to 3) return 3\n");
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    let StatementKind::Switch { cases, .. } = &body.statements[0].kind else {
        panic!("switch");
    };
    assert!(matches!(
        cases[0].alternatives[0],
        SwitchAlternative::Exact(_)
    ));
    assert_eq!(cases[1].alternatives.len(), 2);
    assert!(matches!(
        cases[2].alternatives[0],
        SwitchAlternative::Range(_, _)
    ));
}

#[test]
fn parenthesized_return_and_throw_are_control_statements() {
    let ast = parse("/proc/test()\n    return(1 + 2)\n    throw(7)\n");
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert!(matches!(
        body.statements[0].kind,
        StatementKind::Return(Some(_))
    ));
    assert!(matches!(body.statements[1].kind, StatementKind::Throw(_)));
}

#[test]
fn inline_controls_and_native_comma_for() {
    let ast = parse("/proc/test(A)\n    if(!istype(A)) return\n    else return 1\n    for(A, A && !istype(A), A=A.loc);\n    while(A) A = A.loc\n");
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    let StatementKind::If {
        then_branch,
        else_branch,
        ..
    } = &body.statements[0].kind
    else {
        panic!("if");
    };
    assert!(matches!(then_branch[0].kind, StatementKind::Return(None)));
    assert!(matches!(
        else_branch[0].kind,
        StatementKind::Return(Some(_))
    ));
    let StatementKind::For {
        control,
        body: loop_body,
    } = &body.statements[1].kind
    else {
        panic!("for");
    };
    assert!(matches!(control, ForControl::CStyle { .. }));
    assert!(loop_body.is_empty());
    let StatementKind::While {
        body: loop_body, ..
    } = &body.statements[2].kind
    else {
        panic!("while");
    };
    assert!(matches!(loop_body[0].kind, StatementKind::Assign { .. }));
}

#[test]
fn pair_iteration_preserves_both_bindings_and_iterable() {
    let ast = parse("/proc/test(L)\n    for(var/I, V in L)\n        output(I, V)\n    for(var/key, value in alist(\"x\" = L))\n        output(key, value)\n    for(var/I, V in L) qdel(V)\n");
    assert!(ast.diagnostics.is_empty(), "{:?}", ast.diagnostics);
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert!(
        matches!(&body.statements[0].kind, StatementKind::For { control: ForControl::Pair { key_binding, value_binding, .. }, .. } if key_binding == "var/I" && value_binding == "V")
    );
    assert!(
        matches!(&body.statements[1].kind, StatementKind::For { control: ForControl::Pair { key_binding, value_binding, .. }, .. } if key_binding == "var/key" && value_binding == "value")
    );
    assert!(
        matches!(&body.statements[2].kind, StatementKind::For { control: ForControl::Pair { .. }, body } if body.len() == 1)
    );
}

#[test]
fn inline_return_if_conditions_from_game_parse_cleanly() {
    let ast = parse("/proc/test(user)\n    if (GLOB.prison_shuttle_moving_to_station || GLOB.prison_shuttle_moving_to_prison) return\n    if (istype(user, /mob/observer)) return\n    if(user.stat || !Adjacent(user)) return\n");
    assert!(ast.diagnostics.is_empty(), "{:?}", ast.diagnostics);
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert!(body.statements.iter().all(|statement| matches!(&statement.kind, StatementKind::If { then_branch, .. } if matches!(&then_branch[0].kind, StatementKind::Return(None)))));
}

#[test]
fn bare_var_declarations_retain_spelling_and_values() {
    let ast = parse(
        "/proc/test()\n    var amount = 1\n    var\tname = \"Ada\"\n    var/typed/item = null\n",
    );
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    let declarations = body
        .statements
        .iter()
        .map(|statement| match &statement.kind {
            StatementKind::Var { declaration, value } => {
                assert!(value.is_some());
                declaration.as_str()
            }
            other => panic!("expected var declaration, got {other:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(declarations, ["var amount", "var\tname", "var/typed/item"]);
}

#[test]
fn spawn_blocks_and_inline_body_are_structured() {
    let source = "/proc/test()\n    spawn(5)\n        tick()\n    spawn() tick()\n    spawn\n        tick()\n";
    let ast = parse(source);
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert_eq!(body.statements.len(), 3);
    let StatementKind::Spawn {
        delay: Some(delay),
        body: first_body,
    } = &body.statements[0].kind
    else {
        panic!("expected timed spawn")
    };
    assert_eq!(&source[delay.span.range()], "5");
    assert!(matches!(first_body[0].kind, StatementKind::Call(_)));
    for statement in &body.statements[1..] {
        let StatementKind::Spawn { delay, body } = &statement.kind else {
            panic!("expected spawn")
        };
        assert!(delay.is_none());
        assert_eq!(body.len(), 1);
        assert!(matches!(body[0].kind, StatementKind::Call(_)));
    }
}

#[test]
fn do_while_pairs_following_condition() {
    let source = "/proc/test()\n    do\n        tick()\n    while(ready())\n    return 1\n";
    let ast = parse(source);
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert_eq!(body.statements.len(), 2);
    let StatementKind::DoWhile {
        body: loop_body,
        condition,
    } = &body.statements[0].kind
    else {
        panic!("expected do-while")
    };
    assert!(matches!(loop_body[0].kind, StatementKind::Call(_)));
    assert_eq!(&source[condition.span.range()], "ready()");
}

#[test]
fn proc_set_attributes_and_src_in_are_typed() {
    let source = "/obj/proc/test()\n    set waitfor = FALSE\n    set name = \"Look in bag\"\n    set src in view(1)\n    return\n";
    let ast = parse(source);
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert_eq!(body.statements.len(), 4);
    let attributes = body.statements[..3]
        .iter()
        .map(|statement| match &statement.kind {
            StatementKind::Set {
                attribute,
                relation,
                value,
            } => {
                assert!(!source[value.span.range()].is_empty());
                (attribute.as_str(), relation.as_str())
            }
            other => panic!("expected set declaration, got {other:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(attributes, [("waitfor", "="), ("name", "="), ("src", "in")]);
}

#[test]
fn switch_and_ternary_return_are_structured() {
    let ast = parse(
        "/proc/test()\n    switch(x)\n        if(1)\n            return 1\n    return x ? 1 : 2\n",
    );
    let body = parse_proc_body(&ast.items[0]);
    assert_eq!(body.statements.len(), 2);
    assert!(matches!(
        body.statements[0].kind,
        StatementKind::Switch { .. }
    ));
    assert!(matches!(
        body.statements[1].kind,
        StatementKind::Return(Some(_))
    ));
    assert!(body.diagnostics.is_empty());
}

#[test]
fn else_if_chain_is_nested_without_orphans() {
    let ast = parse("/proc/test(x)\n    if(x == 1)\n        return 1\n    else if(x == 2)\n        return 2\n    else\n        return 3\n");
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert_eq!(body.statements.len(), 1);
    let StatementKind::If { else_branch, .. } = &body.statements[0].kind else {
        panic!("expected if")
    };
    let StatementKind::If { else_branch, .. } = &else_branch[0].kind else {
        panic!("expected else if")
    };
    assert!(matches!(else_branch[0].kind, StatementKind::Return(_)));
}

#[test]
fn native_common_operations_fixture_has_structured_bodies() {
    let source = include_str!("../../../fixtures/lowering/common_ops.dm");
    let ast = parse(source);
    assert!(ast.diagnostics.is_empty(), "{:?}", ast.diagnostics);
    assert_eq!(ast.items.len(), 5);
    for proc in &ast.items {
        let body = parse_proc_body(proc);
        assert!(
            body.diagnostics.is_empty(),
            "{}: {:?}",
            proc.header,
            body.diagnostics
        );
        assert_eq!(body.statements.len(), 1);
        assert!(!matches!(
            body.statements[0].kind,
            StatementKind::Unsupported
        ));
    }
}

#[test]
fn range_for_with_step_is_structured() {
    let source = "/proc/count()\n    for(var/i = 1 to 10 step 2)\n        output(i)\n";
    let ast = parse(source);
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    let StatementKind::For {
        control:
            ForControl::Range {
                binding,
                start,
                end,
                step,
            },
        body: loop_body,
    } = &body.statements[0].kind
    else {
        panic!("expected range for")
    };
    assert_eq!(binding, "var/i");
    assert_eq!(&source[start.span.range()], "1");
    assert_eq!(&source[end.span.range()], "10");
    assert_eq!(&source[step.as_ref().unwrap().span.range()], "2");
    assert!(matches!(loop_body[0].kind, StatementKind::Call(_)));
}

#[test]
fn c_style_for_is_structured() {
    let ast = parse("/proc/count(n)\n    for(var/i = 0; i < n; i = i + 1)\n        return i\n");
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert!(matches!(
        body.statements[0].kind,
        StatementKind::For {
            control: ForControl::CStyle { .. },
            ..
        }
    ));
}

#[test]
fn in_range_for_used_by_game_code_is_structured() {
    let ast = parse("/proc/count(n)\n    for(var/i in 1 to n)\n        return i\n");
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert!(matches!(
        body.statements[0].kind,
        StatementKind::For {
            control: ForControl::Range { .. },
            ..
        }
    ));
}

#[test]
fn try_catch_and_throw_are_structured() {
    let ast = parse("/proc/guard()\n    try\n        throw \"bad\"\n    catch(var/exception/E)\n        return E\n");
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty());
    let StatementKind::Try {
        body: protected,
        catch_binding,
        catch_header_span: _,
        catch_body,
    } = &body.statements[0].kind
    else {
        panic!("expected try")
    };
    assert_eq!(catch_binding.as_deref(), Some("var/exception/E"));
    assert!(matches!(protected[0].kind, StatementKind::Throw(_)));
    assert!(matches!(catch_body[0].kind, StatementKind::Return(Some(_))));
}

#[test]
fn local_var_block_issues_ordered_declarations_with_current_expression_spans() {
    let source = "/proc/probe()\n    var\n        first = 7\n        second = 11\n    return first + second\n";
    let parsed = crate::parse(source);
    let body = crate::parse_body_items(&parsed.items[0].children);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert_eq!(body.statements.len(), 3);
    for (index, name, value) in [(0, "first", "7"), (1, "second", "11")] {
        let statement = &body.statements[index];
        let crate::StatementKind::Var {
            declaration,
            value: Some(expression),
        } = &statement.kind
        else {
            panic!("missing declaration")
        };
        assert_eq!(declaration, &format!("var/{name}"));
        assert_eq!(
            &source[statement.header_span.start..statement.header_span.end],
            format!("{name} = {value}")
        );
        assert_eq!(&source[expression.span.start..expression.span.end], value);
    }
}

#[test]
fn local_var_groups_inherit_type_prefix_without_reordering_initializers() {
    let source = "/proc/probe()\n    var\n        list\n            first = list(7)\n            second = first.Copy()\n    var/list\n        third = second.Copy()\n";
    let parsed = crate::parse(source);
    let body = crate::parse_body_items(&parsed.items[0].children);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    assert_eq!(body.statements.len(), 3);
    for (statement, name, value) in body
        .statements
        .iter()
        .zip([
            ("first", "list(7)"),
            ("second", "first.Copy()"),
            ("third", "second.Copy()"),
        ])
        .map(|(s, (n, v))| (s, n, v))
    {
        let crate::StatementKind::Var {
            declaration,
            value: Some(expression),
        } = &statement.kind
        else {
            panic!("missing declaration")
        };
        assert_eq!(declaration, &format!("var/list/{name}"));
        assert_eq!(&source[expression.span.start..expression.span.end], value);
    }
    let invalid = crate::parse("/proc/probe()\n    var\n        if(1)\n            wrong = 7\n");
    let body = crate::parse_body_items(&invalid.items[0].children);
    assert!(!body.diagnostics.is_empty());
    assert!(body.statements.is_empty());
}

#[test]
fn var_block_comma_leaves_are_native_source_errors() {
    for source in [
        "/proc/probe()\n    var\n        list\n            first = list(7), second = first.Copy()\n",
        "/proc/probe()\n    var\n        first = 7, first = 11\n",
    ] {
        let parsed = crate::parse(source);
        let body = crate::parse_body_items(&parsed.items[0].children);
        assert!(body.statements.is_empty());
        assert_eq!(body.diagnostics.len(), 1);
        let diagnostic = &body.diagnostics[0];
        assert_eq!(diagnostic.kind, crate::DiagnosticKind::InvalidDeclarationGroup);
        assert_eq!(diagnostic.message, ",: expected }");
        assert_eq!(&source[diagnostic.span.start..diagnostic.span.end], ",");
    }
    let parsed =
        crate::parse("/proc/probe()\n    var/list/first = list(7), second = first.Copy()\n");
    let body = crate::parse_body_items(&parsed.items[0].children);
    assert!(body.diagnostics.is_empty());
    assert_eq!(body.statements.len(), 2);
}

#[test]
fn for_in_over_a_member_named_to_is_not_a_range() {
    let ast = parse("/proc/test(V)\n    for(var/entry in V.to)\n        return entry\n");
    let body = parse_proc_body(&ast.items[0]);
    assert!(body.diagnostics.is_empty(), "{:?}", body.diagnostics);
    let StatementKind::For { control, .. } = &body.statements[0].kind else {
        panic!("expected for")
    };
    assert!(matches!(control, ForControl::Each { .. }), "{control:?}");
}

#[test]
fn empty_else_is_told_from_no_else() {
    let ast = parse("/proc/test(x)\n    if(x)\n        return 1\n    else\n    if(x)\n        return 2\n");
    let body = parse_proc_body(&ast.items[0]);
    let StatementKind::If { else_branch, has_else, .. } = &body.statements[0].kind else {
        panic!("expected if")
    };
    assert!(*has_else && else_branch.is_empty());
    let StatementKind::If { has_else, .. } = &body.statements[1].kind else {
        panic!("expected second if")
    };
    assert!(!*has_else);
}

/// `var/x = a in L` in a local declaration, as dm.exe 516.1687 compiles it: with a constant `list(...)` or `to` range the
/// local gets `a`; any other right side is "unexpected 'in' expression".
#[test]
fn local_initializer_in_clause_matches_dreammaker() {
    for (body, accepted) in [
        ("var/x = a in list(1, 2)", true),
        ("var/x = a in 1 to 5", true),
        ("var/x = a + 1 in list(1)", true),
        ("var/x = (a in L)", true),
        ("var/x = a in L", false),
        ("var/x = a in world", false),
        ("var/x = a in view()", false),
        ("var/x = a in L[1]", false),
        ("var/x = a in typesof(/datum)", false),
        ("var/x = a in list(1) + L", false),
    ] {
        let source = format!("/proc/test(a, L)\n    {body}\n");
        let ast = parse(&source);
        let parsed = parse_proc_body(&ast.items[0]);
        assert_eq!(parsed.diagnostics.is_empty(), accepted, "{body}: {:?}", parsed.diagnostics);
        if accepted {
            let StatementKind::Var { value: Some(value), .. } = &parsed.statements[0].kind else {
                panic!("{body}: expected an initialized local");
            };
            assert!(
                !matches!(&value.kind, ExprKind::Binary { op, .. } if op == "in"),
                "{body}: the local takes the value before `in`"
            );
        }
    }
}
