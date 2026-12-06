/var/ctl_g = 0
/var/list/ctl_gl = list()
/proc/bump()
    ctl_g++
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
    ctl_g = 0
    var/a = 0 && bump()
    var/b = 1 || bump()
    return ctl_g * 100 + a * 10 + b
/proc/noshort()
    ctl_g = 0
    var/a = 1 && bump()
    var/b = 0 || bump()
    return ctl_g * 100 + a * 10 + b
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
    ctl_g++
    return ctl_g
/proc/gtwice()
    ctl_g = 0
    ginc()
    ginc()
    return ctl_g
/proc/gliststart()
    return ctl_gl.len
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
/proc/snip_control_if_chain_high()
    world.log << ifelse(9)
/proc/snip_control_if_chain_mid()
    world.log << ifelse(3)
/proc/snip_control_if_chain_low()
    world.log << ifelse(0)
/proc/snip_control_while_loop()
    world.log << whileloop()
/proc/snip_control_for_range()
    world.log << forto()
/proc/snip_control_for_range_with_negative_step()
    world.log << forstep()
/proc/snip_control_c_style_for()
    world.log << cfor()
/proc/snip_control_do_while()
    world.log << dowhile()
/proc/snip_control_switch_single()
    world.log << sw(1)
/proc/snip_control_switch_list()
    world.log << sw(3)
/proc/snip_control_switch_range()
    world.log << sw(5)
/proc/snip_control_switch_default()
    world.log << sw(9)
/proc/snip_control_break_leaves_the_loop()
    world.log << brk()
/proc/snip_control_continue_skips()
    world.log << cont()
/proc/snip_control_nested_loops()
    world.log << nestedloops()
/proc/snip_control_ternary_true()
    world.log << tern(1)
/proc/snip_control_ternary_false()
    world.log << tern(0)
/proc/snip_control_short_circuit_skips_the_call()
    world.log << shortc()
/proc/snip_control_non_short_circuit_runs_the_call()
    world.log << noshort()
/proc/snip_control_default_argument_used()
    world.log << usedeflt()
/proc/snip_control_default_argument_overridden()
    world.log << overdeflt()
/proc/snip_control_named_arguments_any_order()
    world.log << named()
/proc/snip_control_positional_then_named()
    world.log << mixed()
/proc/snip_control_recursion()
    world.log << fact(5)
/proc/snip_control_dot_is_the_return_value()
    world.log << dotvar()
/proc/snip_control_args_list_length()
    world.log << usecnt()
/proc/snip_control_missing_arguments_are_null()
    world.log << usefewer()
/proc/snip_control_long_loop()
    world.log << big()
/proc/snip_control_global_variable_persists_in_a_run()
    world.log << gtwice()
/proc/snip_control_global_list_starts_empty()
    world.log << gliststart()
/proc/snip_control_block_scoped_local()
    world.log << localshadow()
/proc/snip_control_early_return()
    world.log << early(1)
/proc/snip_control_arguments_are_locals()
    world.log << argmodify(4)
/proc/snip_control_static_variable_keeps_its_value_across_calls()
    world.log << staticthrice()
/proc/snip_control_string_switch()
    world.log << swstr("b")
