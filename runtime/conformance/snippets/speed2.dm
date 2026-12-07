// Frames, calls and the decoded instruction forms (runtime_speed_2): what a loop, frame or dispatch rewrite can break.
/datum/sp2_a
    var/n = 1
/datum/sp2_a/proc/chain(x, y = 5)
    return "a[x][y]"
/datum/sp2_a/sp2_b/chain(x, y = 6)
    return "b" + ..(x + 1)
/datum/sp2_a/sp2_b/sp2_c/chain(x, y)
    return "c[y]" + ..()
/proc/sp2_named(a = 1, b = 2, c = 3)
    return "[a],[b],[c]"
/proc/sp2_recurse(n)
    if(n <= 0)
        return 0
    return n + sp2_recurse(n - 1)
/proc/sp2_thrower(depth)
    var/local = "keep[depth]"
    if(depth <= 0)
        var/list/L = list(1)
        return L[5]
    return local + sp2_thrower(depth - 1)
/proc/sp2_sleeper(x)
    var/a = x * 2
    sleep(1)
    return a + 1
/proc/sp2_nowait(list/out)
    set waitfor = FALSE
    out += "start"
    sleep(1)
    out += "woke"
// `..()` without arguments passes the caller's own; a default fills a gap; a three-level chain.
/proc/snip_sp2_parent_chain()
    var/datum/sp2_a/sp2_b/sp2_c/c = new
    var/datum/sp2_a/sp2_b/b = new
    world.log << c.chain(1, 9)
    world.log << b.chain(1)
// Named arguments in any order, gaps take defaults; arglist() with names and positions.
/proc/snip_sp2_named_args()
    world.log << sp2_named(c = 9, a = 7)
    world.log << sp2_named(4, c = 8)
    world.log << sp2_named(arglist(list(5, "c" = 6)))
    world.log << sp2_named(arglist(list()))
// Deep recursion returns through every frame (frames are reused after returns).
/proc/snip_sp2_recursion()
    world.log << sp2_recurse(150)
    world.log << sp2_recurse(150)
// How deep a new thread (`spawn`) can call itself before the recursion limit stops it: the limit counts that thread's frames
// (200 on DreamDaemon 516.1687, the spawned frame included). The main-thread probe is the host corpus's `sp2h_recursion_limit`.
var/global/sp2_deepest = 0
/proc/sp2_dive(n)
    sp2_deepest = max(sp2_deepest, n)
    sp2_dive(n + 1)
// A runtime error three frames down unwinds to the catch; the catching frame's locals survive; the next call still works.
/proc/snip_sp2_try_across_frames()
    var/before = "b"
    try
        world.log << sp2_thrower(3)
    catch(var/exception/e)
        world.log << "caught [e.name] [before]"
    world.log << sp2_named()
// A proc sleeps in the middle and keeps its locals; a caller waits for it.
/proc/snip_sp2_sleep_mid_proc() // conf-wait: 3
    var/total = 0
    for(var/i in 1 to 3)
        total += sp2_sleeper(i)
    world.log << total
// `set waitfor = FALSE`: the caller carries on at once.
/proc/snip_sp2_waitfor_false() // conf-wait: 3
    var/list/out = list()
    var/r = sp2_nowait(out)
    out += "caller"
    world.log << "[r] [jointext(out, ",")]"
    sleep(2)
    world.log << jointext(out, ",")
// The number forms of the decoded loop beside their other operands: text, null, mixed.
/proc/snip_sp2_number_forms()
    var/x = null
    x++
    var/y = "a"
    var/z = 2
    z += 3
    z -= 0.5
    var/t = "p"
    t += "q"
    world.log << "[x] [y < "b"] [z] [t] [3 / 2] [null < 1] [2 <= 2] [5 - 7] [2 * 1.5]"
    var/n = 1
    world.log << "[n++] [n] [++n] [n--] [--n]"
    var/zero = 0
    try
        world.log << 1 / zero
    catch(var/exception/e)
        world.log << "div [e.name]"
// `for (x in a to b)` with a float bound, an empty range, and the loop variable changed in the body.
/proc/snip_sp2_for_range()
    var/s = ""
    for(var/i in 1 to 3.5)
        s += "[i]"
    for(var/i in 5 to 1)
        s += "x"
    for(var/i in 1 to 6)
        s += "<[i]>"
        i += 2
    world.log << s
// A global written and read through the decoded forms.
var/global/sp2_counter = 0
/proc/snip_sp2_global()
    for(var/i in 1 to 4)
        sp2_counter += i
    . = sp2_counter
    world.log << "[.] [sp2_counter]"
/proc/snip_sp2_recursion_limit_spawned() // conf-wait: 2
    sp2_deepest = 0
    spawn(0)
        try
            sp2_dive(1)
        catch(var/exception/e)
            world.log << "spawned [sp2_deepest] [e.name]"
