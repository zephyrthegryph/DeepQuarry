//! Loops, switch, procs with defaults and named arguments, globals and statics.
#[macro_use]
mod common;

suite!(img, r####"
/var/g = 0
/var/list/gl = list()
/proc/bump()
    g++
    return 1
/proc/ifelse(x)
    if(x > 5)
        return 1
    else if(x > 2)
        return 2
    else
        return 3
/proc/whileloop()
    var/i = 0
    var/s = 0
    while(i < 5)
        i++
        s += i
    return s
/proc/forto()
    var/s = 0
    for(var/i in 1 to 4)
        s += i
    return s
/proc/forstep()
    var/s = 0
    for(var/i in 10 to 1 step -3)
        s += i
    return s
/proc/cfor()
    var/s = 0
    for(var/i = 0, i < 3, i++)
        s += i
    return s
/proc/dowhile()
    var/i = 0
    do
        i++
    while(i < 3)
    return i
/proc/sw(x)
    switch(x)
        if(1)
            return 10
        if(2, 3)
            return 20
        if(4 to 6)
            return 30
        else
            return 0
/proc/swstr(x)
    switch(x)
        if("a")
            return 1
        if("b")
            return 2
    return 0
/proc/brk()
    var/s = 0
    for(var/i in 1 to 10)
        if(i == 4)
            break
        s += i
    return s
/proc/cont()
    var/s = 0
    for(var/i in 1 to 6)
        if(i % 2)
            continue
        s += i
    return s
/proc/nestedloops()
    var/s = 0
    for(var/i in 1 to 3)
        for(var/j in 1 to 3)
            s += i * j
    return s
/proc/tern(x)
    return x ? 7 : 8
/proc/shortc()
    g = 0
    var/a = 0 && bump()
    var/b = 1 || bump()
    return g * 100 + a * 10 + b
/proc/noshort()
    g = 0
    var/a = 1 && bump()
    var/b = 0 || bump()
    return g * 100 + a * 10 + b
/proc/deflt(a, b = 5)
    return a + b
/proc/usedeflt()
    return deflt(1)
/proc/overdeflt()
    return deflt(1, 2)
/proc/sub2(a, b)
    return a - b
/proc/named()
    return sub2(b = 2, a = 10)
/proc/mixed()
    return sub2(10, b = 3)
/proc/fact(n)
    if(n <= 1)
        return 1
    return n * fact(n - 1)
/proc/dotvar()
    . = 5
    . += 2
/proc/cnt()
    return args.len
/proc/usecnt()
    return cnt(1, 2, 3)
/proc/fewer(a, b)
    return isnull(b)
/proc/usefewer()
    return fewer(1)
/proc/big()
    var/s = 0
    for(var/i in 1 to 1000)
        s += i
    return s
/proc/ginc()
    g++
    return g
/proc/gtwice()
    g = 0
    ginc()
    ginc()
    return g
/proc/gliststart()
    return gl.len
/proc/counter()
    var/static/n = 0
    n++
    return n
/proc/staticthrice()
    counter()
    counter()
    return counter()
/proc/localshadow()
    var/x = 1
    if(x)
        var/y = 5
        x += y
    return x
/proc/early(x)
    if(x)
        return 1
    return 2
/proc/argmodify(a)
    a = a + 1
    return a
"####);

num_tests!(img;
    if_chain_high: "ifelse"(9.0) => 1.0;
    if_chain_mid: "ifelse"(3.0) => 2.0;
    if_chain_low: "ifelse"(0.0) => 3.0;
    while_loop: "whileloop"() => 15.0;
    for_range: "forto"() => 10.0;
    for_range_with_negative_step: "forstep"() => 22.0;
    c_style_for: "cfor"() => 3.0;
    do_while: "dowhile"() => 3.0;
    switch_single: "sw"(1.0) => 10.0;
    switch_list: "sw"(3.0) => 20.0;
    switch_range: "sw"(5.0) => 30.0;
    switch_default: "sw"(9.0) => 0.0;
    break_leaves_the_loop: "brk"() => 6.0;
    continue_skips: "cont"() => 12.0;
    nested_loops: "nestedloops"() => 36.0;
    ternary_true: "tern"(1.0) => 7.0;
    ternary_false: "tern"(0.0) => 8.0;
    short_circuit_skips_the_call: "shortc"() => 1.0;
    non_short_circuit_runs_the_call: "noshort"() => 211.0;
    default_argument_used: "usedeflt"() => 6.0;
    default_argument_overridden: "overdeflt"() => 3.0;
    named_arguments_any_order: "named"() => 8.0;
    positional_then_named: "mixed"() => 7.0;
    recursion: "fact"(5.0) => 120.0;
    dot_is_the_return_value: "dotvar"() => 7.0;
    args_list_length: "usecnt"() => 3.0;
    missing_arguments_are_null: "usefewer"() => 1.0;
    long_loop: "big"() => 500500.0;
    global_variable_persists_in_a_run: "gtwice"() => 2.0;
    global_list_starts_empty: "gliststart"() => 0.0;
    block_scoped_local: "localshadow"() => 6.0;
    early_return: "early"(1.0) => 1.0;
    arguments_are_locals: "argmodify"(4.0) => 5.0;
);

#[test]
fn static_variable_keeps_its_value_across_calls() {
    common::img_num(&img(), "staticthrice", vec![], 3.0);
}

#[test]
fn string_switch() {
    let o = common::run_image(img(), "swstr", vec![rustydream_bvm::Value::text("b")]);
    assert_eq!(common::num(&o.ret), 2.0);
}
