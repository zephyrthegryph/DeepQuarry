/proc/note(t)
    world.log << t
/proc/tc()
    try
        throw "boom"
    catch(var/e)
        return e
/proc/tc_noerr()
    try
        return 1
    catch
        return 2
/proc/tc_resume()
    var/r = 0
    try
        r = 1
        throw 5
        r = 2
    catch(var/e)
        r += e
    return r
/proc/thrower()
    throw 7
/proc/tc_across()
    try
        thrower()
    catch(var/e)
        return e * 2
/proc/tc_nested()
    try
        try
            throw 1
        catch(var/a)
            throw a + 1
    catch(var/b)
        return b
/proc/tc_after()
    try
        throw 1
    catch
        note("caught")
    return 5
/proc/tc_in_loop()
    var/s = 0
    for(var/i in 1 to 4)
        try
            if(i % 2)
                throw i
            s += 100
        catch(var/e)
            s += e
    return s
/proc/sp_zero()
    spawn(0)
        note("child")
    note("parent")
/proc/sp_delays()
    spawn(10)
        note("late")
    spawn(5)
        note("mid")
    note("first")
/proc/worker(name, d)
    sleep(d)
    note(name)
/proc/sp_workers()
    spawn()
        worker("a", 30)
    spawn()
        worker("b", 10)
    sleep(50)
    note("main")
/proc/sl_one()
    note("1")
    sleep(5)
    note("2")
/proc/sl_interleave()
    spawn(0)
        note("c1")
        sleep(2)
        note("c2")
    note("p1")
    sleep(1)
    note("p2")
    sleep(5)
    note("p3")
/proc/sp_ret()
    spawn(0)
        note("x")
    return 4
/proc/sl_zero()
    spawn(0)
        note("b")
    sleep(0)
    note("a")
/proc/sp_copy()
    var/x = 1
    spawn(0)
        x = 2
        note("[x]")
    x = 3
    sleep(1)
    note("[x]")
/proc/snip_flow_catch_gets_thrown_value()
    world.log << tc()
/proc/snip_flow_try_without_throw()
    world.log << tc_noerr()
/proc/snip_flow_code_after_throw_is_skipped()
    world.log << tc_resume()
/proc/snip_flow_throw_crosses_procs()
    world.log << tc_across()
/proc/snip_flow_nested_try_rethrow()
    world.log << tc_nested()
/proc/snip_flow_catch_inside_a_loop()
    world.log << tc_in_loop()
/proc/snip_flow_spawn_does_not_delay_the_return()
    world.log << sp_ret()
/proc/snip_flow_execution_continues_after_catch()
    tc_after()
/proc/snip_flow_spawn_zero_runs_after_the_parent_yields()
    sp_zero()
/proc/snip_flow_spawn_delays_order_by_time()
    sp_delays()
/proc/snip_flow_sleeping_workers_wake_in_time_order()
    sp_workers()
/proc/snip_flow_sleep_pauses_only_the_sleeper()
    sl_one()
/proc/snip_flow_parent_and_child_interleave_by_wake_time()
    sl_interleave()
/proc/snip_flow_sleep_zero_lets_the_spawned_proc_run()
    sl_zero()
/proc/snip_flow_spawn_local_variable_semantics()
    sp_copy()
