/proc/snip_err_null_read()
    var/d
    world.log << d:name
/proc/snip_err_null_call()
    var/d
    call(d, "nosuch")()
/proc/snip_err_null_var_write()
    var/d
    d:name = "x"
/proc/snip_err_undefined_proc()
    call("nosuch_proc_zz")()
/proc/snip_err_text_minus_num()
    var/t = "abc"
    world.log << (t - 1)
/proc/snip_err_num_plus_text()
    var/t = "abc"
    world.log << (5 + t)
/proc/snip_err_text_plus_num_var()
    var/t = "abc"
    var/n = 5
    world.log << (t + n)
/proc/snip_err_text_times()
    var/t = "abc"
    world.log << (t * 2)
/proc/snip_err_null_plus_text()
    var/x
    var/t = "abc"
    world.log << (x + t)
/proc/snip_err_list_index_oob()
    var/list/L = list(1, 2)
    world.log << L[3]
/proc/snip_err_list_index_zero()
    var/list/L = list(1, 2)
    world.log << L[0]
/proc/snip_err_list_index_write_oob()
    var/list/L = list(1, 2)
    L[5] = 1
    world.log << L.len
/proc/snip_err_list_null_index()
    var/list/L
    world.log << L[1]
/proc/snip_err_list_text_index()
    var/list/L = list(1, 2)
    world.log << L["a"]
/proc/snip_err_div_zero()
    var/x = 0
    world.log << (5 / x)
/proc/snip_err_mod_zero()
    var/x = 0
    world.log << (5 % x)
/proc/snip_err_pow_zero_neg()
    var/x = 0
    world.log << (x ** -1)
/proc/snip_err_new_null()
    var/p
    var/x = new p()
    world.log << x
/proc/snip_err_copytext_neg()
    world.log << copytext("hello", -3)
/proc/snip_err_copytext_oob()
    world.log << copytext("hello", 10)
/proc/snip_err_copytext_range()
    world.log << copytext("hello", 2, 100)
/proc/snip_err_text_index_call()
    var/t = "x"
    call(t, "foo")()
/proc/snip_err_num_dot()
    var/n = 5
    world.log << n:name
/proc/snip_err_throw_text()
    throw "plain"
/proc/snip_err_throw_num()
    throw 42
/proc/snip_err_throw_list()
    throw list(1)
/proc/snip_err_catch_exception_vars()
    try
        var/d
        d:x = 1
    catch(var/exception/e)
        world.log << "[e.name]|[istype(e, /exception)]"
/proc/snip_err_catch_runtime_text()
    try
        var/x = 0
        var/y = 1 / x
    catch(var/e)
        world.log << "[istext(e)]|[istype(e, /exception)]|[e:name]"
/proc/snip_err_nested_proc()
    err_helper()
/proc/err_helper()
    var/d
    d:v = 1
/proc/snip_err_abs_text()
    var/t = "a"
    world.log << abs(t)
/proc/snip_err_round_text()
    var/t = "a"
    world.log << round(t)
/proc/snip_err_sqrt_text()
    var/t = "a"
    world.log << sqrt(t)
/proc/snip_err_length_num()
    var/t = 5
    world.log << length(t)
/proc/snip_err_uppertext_num()
    world.log << uppertext(5)
/proc/snip_err_lowertext_null()
    var/x
    world.log << "[lowertext(x)]|"
/proc/snip_err_text2num_null()
    var/x
    world.log << text2num(x)
/proc/snip_err_findtext_num()
    world.log << findtext(12345, 3)
/proc/snip_err_splittext_null()
    var/x
    var/list/L = splittext(x, ",")
    world.log << L.len
/proc/snip_err_jointext_nonlist()
    world.log << jointext("a", ",")
/proc/snip_err_list_add_to_null()
    var/list/L
    L += 1
    world.log << L
/proc/snip_err_list_len_null()
    var/list/L
    world.log << L.len
/proc/snip_err_bit_text()
    var/t = "a"
    world.log << (t & 1)
/proc/snip_err_neg_text()
    var/t = "a"
    world.log << -t
/proc/snip_err_istype_null()
    var/x
    world.log << istype(x, /datum)
/proc/snip_err_call_null_proc()
    var/x
    call(x)()
/proc/snip_err_goto_free()
    world.log << "ok"
/proc/snip_err_continue_after_uncaught()
    world.log << "a1"
    err_b()
    world.log << "a2"
/proc/err_b()
    var/d
    d:v = 1
    world.log << "b-after"
/proc/snip_err_uncaught_value_of_call()
    var/r = err_c()
    world.log << "r=[isnull(r)]"
/proc/err_c()
    var/d
    d:v = 1
    return 5
/proc/snip_err_uncaught_in_expression()
    var/r = 1 + err_c()
    world.log << "r=[r]"
/proc/snip_err_uncaught_in_loop()
    for(var/i in 1 to 3)
        err_b()
        world.log << "i[i]"
/proc/snip_err_uncaught_in_spawn()
    spawn(0)
        err_b()
        world.log << "spawn-after"
    sleep(1)
    world.log << "main-after"
/proc/snip_err_dot_value_after_error()
    world.log << "[err_dot()]"
/proc/err_dot()
    . = 7
    var/d
    d:v = 1
    return 9
/proc/snip_err_spawn_depth()
    spawn(0)
        err_mid()
        world.log << "spawn-after"
    sleep(1)
/proc/err_mid()
    err_b()
    world.log << "mid-after"
/proc/snip_err_throw_uncaught_in_spawn()
    spawn(0)
        throw "oops"
    sleep(1)
    world.log << "main"
/proc/snip_err_runtime_in_new()
    spawn(0)
        var/datum/errnew/e = new
        world.log << "created [e.x]"
    sleep(1)
/datum/errnew
    var/x = 1
/datum/errnew/New()
    var/d
    d:v = 1
    x = 2
