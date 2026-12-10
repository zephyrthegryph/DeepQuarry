/proc/snip_flow_switch_text()
    var/r = ""
    for(var/s in list("a", "B", "abc", ""))
        switch(s)
            if("a")
                r += "1"
            if("b")
                r += "2"
            if("abc", "")
                r += "3"
            else
                r += "9"
    world.log << r
/proc/snip_flow_switch_range_float()
    var/r = ""
    for(var/v in list(0.5, 1, 1.5, 3, 3.5))
        switch(v)
            if(0 to 1)
                r += "a"
            if(1.2 to 3)
                r += "b"
            else
                r += "c"
    world.log << r
/proc/snip_flow_switch_null()
    var/x
    switch(x)
        if(null)
            world.log << "null"
        if(0)
            world.log << "zero"
        else
            world.log << "other"
/proc/snip_flow_switch_zero()
    var/x = 0
    switch(x)
        if(null)
            world.log << "null"
        if(0)
            world.log << "zero"
        else
            world.log << "other"
/proc/snip_flow_switch_type()
    var/x = /datum
    switch(x)
        if(/datum)
            world.log << "datum"
        else
            world.log << "other"
/proc/snip_flow_switch_no_fallthrough()
    var/n = 0
    switch(2)
        if(1)
            n += 1
        if(2)
            n += 10
        if(3)
            n += 100
    world.log << n
/proc/snip_flow_switch_expr_order()
    var/n = 0
    switch(5)
        if(1 to 3, 5)
            n = 1
        if(5)
            n = 2
    world.log << n
/proc/snip_flow_for_step_float()
    var/s = ""
    for(var/i in 0 to 1 step 0.25)
        s += "[i] "
    world.log << s
/proc/snip_flow_for_to_empty()
    var/n = 0
    for(var/i in 5 to 1)
        n++
    world.log << n
/proc/snip_flow_for_neg_default_step()
    var/n = 0
    for(var/i in 3 to 1 step -1)
        n += i
    world.log << n
/proc/snip_flow_for_var_modify()
    var/s = ""
    for(var/i in 1 to 5)
        s += "[i]"
        i += 1
    world.log << s
/proc/snip_flow_for_bound_once()
    var/n = 3
    var/c = 0
    for(var/i in 1 to n)
        n = 10
        c++
    world.log << c
/proc/snip_flow_cfor_scope()
    var/s = ""
    for(var/i = 1, i <= 3, i++)
        s += "[i]"
    world.log << s
/proc/snip_flow_cfor_multi()
    var/s = ""
    for(var/i = 0, i < 3, i++)
        for(var/j = 0, j < 2, j++)
            s += "[i][j] "
    world.log << s
/proc/snip_flow_while_break_continue()
    var/i = 0
    var/s = ""
    while(TRUE)
        i++
        if(i == 2)
            continue
        if(i > 4)
            break
        s += "[i]"
    world.log << s
/proc/snip_flow_do_while_once()
    var/n = 0
    do
        n++
    while(FALSE)
    world.log << n
/proc/snip_flow_label_break()
    var/s = ""
    outer:
        for(var/i in 1 to 3)
            for(var/j in 1 to 3)
                if(j == 2)
                    continue outer
                if(i == 3)
                    break outer
                s += "[i][j] "
    world.log << s
/proc/snip_flow_goto()
    var/n = 0
    top:
    n++
    if(n < 3)
        goto top
    world.log << n
/proc/snip_flow_ternary_chain()
    var/x = 5
    world.log << (x < 3 ? "a" : x < 6 ? "b" : "c")
/proc/snip_flow_if_assign_cond()
    var/x = 0
    if(x = 5)
        world.log << "assigned [x]"
/proc/snip_flow_short_circuit_value()
    world.log << "[(null || 0 || "x")] [(1 && 2 && 3)] [(1 && 0 && 3)]"
/proc/snip_flow_compound_assign()
    var/x = 10
    x += 5
    x -= 3
    x *= 2
    x /= 4
    x %= 4
    x *= x
    world.log << x
/proc/snip_flow_bit_compound()
    var/x = 12
    x &= 10
    x |= 1
    x ^= 3
    x <<= 2
    x >>= 1
    world.log << x
/proc/snip_flow_logical_assign()
    var/x
    x ||= 5
    var/y = 3
    y &&= 8
    var/z = 0
    z &&= 9
    world.log << "[x] [y] [z]"
/proc/snip_flow_incr_forms()
    var/x = 5
    var/a = x++
    var/b = ++x
    var/c = x--
    var/d = --x
    world.log << "[a] [b] [c] [d] [x]"
/proc/snip_flow_incr_null()
    var/x
    x++
    var/y
    y--
    world.log << "[x] [y]"
/proc/snip_flow_incr_text()
    var/x = "a"
    x++
    world.log << x
/proc/snip_flow_expression_value_of_assignment()
    var/a
    var/b = (a = 4) + 1
    world.log << "[a] [b]"
/proc/snip_flow_chain_assign()
    var/a
    var/b
    a = b = 3
    world.log << "[a][b]"
/proc/snip_flow_named_args_mixed()
    world.log << flow_named(1, c = 3)
/proc/flow_named(a, b = 20, c = 30)
    return "[a] [b] [c]"
/proc/snip_flow_named_all()
    world.log << flow_named(c = 1, a = 2)
/proc/snip_flow_arg_default_expr_order()
    world.log << flow_dflt(5)
/proc/flow_dflt(a, b = a * 2, c = b + 1)
    return "[a] [b] [c]"
/proc/snip_flow_arg_default_null()
    world.log << flow_dflt2()
/proc/flow_dflt2(a, b)
    return "[isnull(a)] [isnull(b)]"
/proc/snip_flow_args_list()
    world.log << flow_args(1, "x", 3)
/proc/flow_args()
    var/s = ""
    for(var/a in args)
        s += "[a],"
    return "[args.len] [s]"
/proc/snip_flow_args_named_list()
    world.log << flow_args2(a = 1, b = 2)
/proc/flow_args2()
    return "[args.len] [args["a"]] [args[1]]"
/proc/snip_flow_args_after_modify()
    world.log << flow_args3(1, 2)
/proc/flow_args3(a, b)
    a = 10
    return "[args[1]] [a]"
/proc/snip_flow_arglist_call()
    var/list/L = list(1, 2)
    world.log << flow_dflt(arglist(L))
/proc/snip_flow_dot_var()
    world.log << flow_dot()
/proc/flow_dot()
    . = 1
    . += 5
    if(. > 3)
        return
    return 99
/proc/snip_flow_dot_default_null()
    world.log << "[isnull(flow_dot2())]"
/proc/flow_dot2()
    var/x = 1
    return
/proc/snip_flow_implicit_return_null()
    world.log << "[isnull(flow_noret())]"
/proc/flow_noret()
    var/x = 1
/proc/snip_flow_return_in_try()
    world.log << flow_ret_try()
/proc/flow_ret_try()
    try
        return 1
    catch
        return 2
/proc/snip_flow_try_finally_like()
    var/s = ""
    try
        s += "a"
        throw 1
        s += "b"
    catch
        s += "c"
    s += "d"
    world.log << s
/proc/snip_flow_catch_no_var()
    try
        throw "x"
    catch
        world.log << "caught"
/proc/snip_flow_throw_list()
    try
        throw list(1, 2)
    catch(var/e)
        world.log << "[islist(e)]"
/proc/snip_flow_throw_datum()
    try
        throw new /datum
    catch(var/e)
        world.log << "[istype(e, /datum)]"
/proc/snip_flow_throw_exception()
    try
        throw EXCEPTION("boom")
    catch(var/exception/e)
        world.log << "[e.name]"
/proc/snip_flow_rethrow()
    try
        try
            throw "inner"
        catch(var/e)
            throw "re-[e]"
    catch(var/f)
        world.log << f
/proc/snip_flow_nested_catch_order()
    var/s = ""
    try
        try
            throw 1
        catch
            s += "a"
        s += "b"
        throw 2
    catch
        s += "c"
    world.log << s
/proc/snip_flow_catch_in_loop_continue()
    var/s = ""
    for(var/i in 1 to 4)
        try
            if(i % 2)
                throw i
            s += "ok[i] "
        catch(var/e)
            s += "e[e] "
            continue
    world.log << s
/proc/snip_flow_runtime_in_callee_caught()
    try
        flow_boom()
    catch(var/e)
        world.log << "caught"
    world.log << "after"
/proc/flow_boom()
    var/x
    return x:name
/proc/snip_flow_spawn_order()
    spawn(0)
        world.log << "s0"
    spawn(1)
        world.log << "s1"
    world.log << "main"
    sleep(2)
    world.log << "end"
/proc/snip_flow_spawn_vars()
    var/x = 1
    spawn(1)
        x = 2
        world.log << "child [x]"
    x = 3
    sleep(3)
    world.log << "main [x]"
/proc/snip_flow_sleep_ordering()
    spawn(3)
        world.log << "c"
    spawn(1)
        world.log << "a"
    spawn(2)
        world.log << "b"
    sleep(5)
    world.log << "z"
/proc/snip_flow_spawn_same_tick_order()
    spawn(1)
        world.log << "1"
    spawn(1)
        world.log << "2"
    spawn(1)
        world.log << "3"
    sleep(3)
/proc/snip_flow_sleep_zero()
    spawn(0)
        world.log << "child"
    world.log << "before"
    sleep(0)
    world.log << "after"
/proc/snip_flow_sleep_fractional()
    var/t0 = world.time
    sleep(0.5)
    world.log << "[world.time - t0 >= 0]"
/proc/snip_flow_spawn_return()
    // conf-wait: 3
    world.log << flow_spawn_ret()
/proc/flow_spawn_ret()
    spawn(1)
        world.log << "late"
    return "ret"
/proc/snip_flow_spawn_inside_spawn()
    spawn(1)
        world.log << "a"
        spawn(1)
            world.log << "b"
    sleep(4)
/proc/snip_flow_spawn_arg_expression()
    var/n = 2
    spawn(n)
        world.log << "later"
    sleep(3)
/proc/snip_flow_world_time_advance()
    var/t0 = world.time
    sleep(3)
    world.log << (world.time - t0)
/proc/snip_flow_world_tick_lag()
    world.log << world.tick_lag
/proc/snip_flow_timeofday_type()
    world.log << "[isnum(world.timeofday)] [isnum(world.realtime)]"
/proc/snip_flow_global_init_order()
    world.log << "[flow_g1] [flow_g2] [flow_g3]"
/var/flow_g1 = 5
/var/flow_g2 = flow_g1 + 1
/var/flow_g3 = flow_g_fn()
/proc/flow_g_fn()
    return flow_g2 * 2
/proc/snip_flow_global_list_init()
    flow_gl += 1
    world.log << "[flow_gl.len] [flow_gl[1]]"
/var/list/flow_gl = list()
/proc/snip_flow_static_proc_var()
    flow_st()
    flow_st()
    world.log << flow_st()
/proc/flow_st()
    var/static/n = 10
    n++
    return n
/proc/snip_flow_static_list()
    flow_st_l(1)
    world.log << flow_st_l(2)
/proc/flow_st_l(x)
    var/static/list/L = list()
    L += x
    return L.len
/proc/snip_flow_const_expr()
    var/const/K = 3 * 4
    world.log << K
/proc/snip_flow_define_like()
    world.log << (TRUE + FALSE + 5)
/proc/snip_flow_operator_precedence()
    world.log << "[2 + 3 * 4 ** 2] [10 - 4 - 3] [2 ** 3 ** 2] [100 / 10 / 5] [7 % 4 * 2] [1 + 2 << 1] [6 & 3 | 8] [!1 + 1] [-2 ** 2] [5 > 3 == 1]"
/proc/snip_flow_unary_ops()
    var/x = 5
    world.log << "[-x] [~x & 255] [!x] [+x]"
