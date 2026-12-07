// The interpreter micro-benchmark (runtime_speed_2, step 0): one statement in a counted loop, timed on DreamDaemon and on
// bworld from the same `.dmb` (`runtime/tools/bench_micro.sh`). Each `snip_*` entry times one `bench_*` proc: it calibrates
// the iteration count to about BENCH_TARGET_DS of real time, waits for `world.timeofday` to change (DreamDaemon's clock moves
// in whole deciseconds), runs, and prints `bench <name> <ns per iteration> <iterations> <ds>`. Rows include the loop; the
// tool also prints each row less the empty loop.
#define BENCH_TARGET_DS 20
// Loop counters are 32-bit floats on both sides: past 2**24 an increment is lost and the loop never ends.
#define BENCH_MAX_N 16000000
/datum/bench_d
    var/a = 1
    var/b = 2
/datum/bench_d/proc/m0()
    return 1
/proc/bench_f0()
    return 1
/proc/bench_f3(a, b, c)
    return a
/proc/bench_time(p, n)
    var/t0 = world.timeofday
    while(world.timeofday == t0)
        t0 = t0
    var/t1 = world.timeofday
    call(p)(n)
    return world.timeofday - t1
/proc/bench_run(name, p)
    var/n = 10000
    var/dt = bench_time(p, n)
    while(dt < 5 && n < BENCH_MAX_N)
        n = min(n * 4, BENCH_MAX_N)
        dt = bench_time(p, n)
    n = min(round(n * BENCH_TARGET_DS / max(dt, 1)), BENCH_MAX_N)
    dt = bench_time(p, n)
    world.log << "bench [name] [dt * 100000000 / n] [n] [dt]"

/proc/bench_empty(n)
    for(var/i = 1; i <= n; i++)
        ;
/proc/bench_empty_in(n)
    for(var/i in 1 to n)
        ;
/proc/bench_set_const(n)
    var/x
    for(var/i = 1; i <= n; i++)
        x = 5
    return x
/proc/bench_set_local(n)
    var/x
    var/y = 3
    for(var/i = 1; i <= n; i++)
        x = y
    return x
/proc/bench_add(n)
    var/x = 0
    var/y = 3
    for(var/i = 1; i <= n; i++)
        x = y + i
    return x
/proc/bench_field_read(n)
    var/x
    var/datum/bench_d/D = new
    for(var/i = 1; i <= n; i++)
        x = D.a
    return x
/proc/bench_field_write(n)
    var/datum/bench_d/D = new
    for(var/i = 1; i <= n; i++)
        D.b = i
    return D
/proc/bench_call0(n)
    for(var/i = 1; i <= n; i++)
        bench_f0()
/proc/bench_call3(n)
    for(var/i = 1; i <= n; i++)
        bench_f3(i, 2, 3)
/proc/bench_method0(n)
    var/datum/bench_d/D = new
    for(var/i = 1; i <= n; i++)
        D.m0()
/proc/bench_for_in_list(n)
    var/list/L = list()
    for(var/k = 1; k <= 1000; k++)
        L += k
    var/x
    for(var/j = 1; j <= n; j += 1000)
        for(var/y in L)
            x = y
    return x
/proc/bench_list_read(n)
    var/list/L = list(1, 2, 3, 4, 5, 6, 7, 8)
    var/x
    for(var/i = 1; i <= n; i++)
        x = L[3]
    return x
/proc/bench_list_write(n)
    var/list/L = list(1, 2, 3, 4, 5, 6, 7, 8)
    for(var/i = 1; i <= n; i++)
        L[3] = i
    return L
/proc/bench_list_add(n)
    var/list/L = list()
    for(var/i = 1; i <= n; i++)
        L += i
        if(L.len >= 1000)
            L.len = 0
    return L
/proc/bench_concat(n)
    var/a = "abc"
    var/b = "def"
    var/s
    for(var/i = 1; i <= n; i++)
        s = a + b
    return s
/proc/bench_format(n)
    var/a = "abc"
    var/s
    for(var/i = 1; i <= n; i++)
        s = "[a]:[i]"
    return s
/proc/bench_istype(n)
    var/datum/bench_d/D = new
    var/x
    for(var/i = 1; i <= n; i++)
        x = istype(D, /datum/bench_d)
    return x
/proc/bench_new_drop(n)
    var/datum/bench_d/D
    for(var/i = 1; i <= n; i++)
        D = new /datum/bench_d
    return D
/proc/bench_new_del(n)
    var/datum/bench_d/D
    for(var/i = 1; i <= n; i++)
        D = new /datum/bench_d
        del(D)
    return D

/proc/snip_b00_empty()
    bench_run("empty_loop", /proc/bench_empty)
/proc/snip_b01_empty_in()
    bench_run("empty_loop_in_to", /proc/bench_empty_in)
/proc/snip_b02_set_const()
    bench_run("x=5", /proc/bench_set_const)
/proc/snip_b03_set_local()
    bench_run("x=y", /proc/bench_set_local)
/proc/snip_b04_add()
    bench_run("x=y+i", /proc/bench_add)
/proc/snip_b05_field_read()
    bench_run("x=D.a", /proc/bench_field_read)
/proc/snip_b06_field_write()
    bench_run("D.b=i", /proc/bench_field_write)
/proc/snip_b07_call0()
    bench_run("call_0_args", /proc/bench_call0)
/proc/snip_b08_call3()
    bench_run("call_3_args", /proc/bench_call3)
/proc/snip_b09_method0()
    bench_run("D.m0()", /proc/bench_method0)
/proc/snip_b10_for_in_list()
    bench_run("for_in_list_per_item", /proc/bench_for_in_list)
/proc/snip_b11_list_read()
    bench_run("x=L.3", /proc/bench_list_read)
/proc/snip_b12_list_write()
    bench_run("L.3=i", /proc/bench_list_write)
/proc/snip_b13_list_add()
    bench_run("L+=i", /proc/bench_list_add)
/proc/snip_b14_concat()
    bench_run("s=a+b", /proc/bench_concat)
/proc/snip_b15_format()
    bench_run("s=format", /proc/bench_format)
/proc/snip_b16_istype()
    bench_run("istype", /proc/bench_istype)
/proc/snip_b17_new_drop()
    bench_run("new_datum_drop", /proc/bench_new_drop)
/proc/snip_b18_new_del()
    bench_run("new_datum_del", /proc/bench_new_del)
