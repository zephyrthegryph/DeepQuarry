// Object lifetime (runtime_speed_3): when DreamDaemon destroys an object, what holds one, del(), ref reuse, refcount().
// Del() of the probe types logs, so the transcript shows when each object went and in which order.
/datum/lt_a
    var/name_ = ""
    var/datum/other
/datum/lt_a/New(n)
    name_ = n
/datum/lt_a/Del()
    world.log << "Del [name_]"
    ..()

/datum/lt_b
    var/datum/held

/obj/lt_o/Del()
    world.log << "Del obj [name]"
    ..()

// An object only a local holds: overwriting the local destroys it at once (Del runs before the next statement).
/proc/snip_lt_local_overwrite()
    var/datum/lt_a/x = new("a")
    world.log << "made"
    x = null
    world.log << "after null"
    x = new("b")
    x = new("c")
    world.log << "after replace"

/proc/lt_scope_inner()
    var/datum/lt_a/x = new("scoped")
    world.log << "inner end [x.name_]"

// A local going out of scope at proc return.
/proc/snip_lt_scope_return()
    lt_scope_inner()
    world.log << "caller"

// A value made and dropped inside one statement.
/proc/snip_lt_temporary()
    new /datum/lt_a("temp")
    world.log << "after statement"
    var/datum/lt_a/t = new("expr")
    world.log << "[t.name_] in expr"
    t = null
    world.log << "[lt_make_name("call")] from call"
    world.log << "after call"

/proc/lt_make_name(n)
    var/datum/lt_a/d = new(n)
    return d.name_

/proc/lt_rc_arg(datum/d)
    world.log << "arg [refcount(d)]"

/datum/lt_a/proc/lt_rc_src()
    return refcount(src)

// refcount() in fixed situations: locals, list items, keys and values, vars, tag, args, src, lists, vars lists.
/proc/snip_lt_refcount_places()
    var/datum/lt_a/x = new("rc")
    world.log << "local [refcount(x)]"
    var/datum/lt_a/y = x
    world.log << "two locals [refcount(x)]"
    y = null
    var/list/L = list(x)
    world.log << "in list [refcount(x)]"
    L[x] = x
    world.log << "key and value [refcount(x)]"
    L.Cut()
    world.log << "cut [refcount(x)]"
    var/datum/lt_b/b = new
    b.held = x
    world.log << "in var [refcount(x)]"
    b.held = null
    x.tag = "lt_tagged"
    world.log << "tagged [refcount(x)]"
    x.tag = null
    world.log << "untagged [refcount(x)]"
    lt_rc_arg(x)
    world.log << "src [x.lt_rc_src()]"
    world.log << "list [refcount(L)]"
    var/list/M = L
    world.log << "list two locals [refcount(L)] [length(M)]"
    var/list/V = x.vars
    world.log << "vars list [refcount(V)] holder [refcount(x)]"
    V = null
    world.log << "end [refcount(x)]"

// The pattern of the game's garbage check (code/world/systems/garbage.dm): one reference from the queue, one from the local.
/proc/snip_lt_gc_pattern()
    var/list/queue = list()
    var/datum/lt_a/d = new("queued")
    queue += list(list(1, d))
    d = null
    var/list/L = queue[1]
    var/datum/D = L[2]
    world.log << "expect [refcount(D)]"
    queue.Cut()
    L = null
    world.log << "after cut [refcount(D)]"
    D = null
    world.log << "end"

// Atoms: one on the map is held by its turf; one in null is not.
/proc/snip_lt_atom_loc()
    var/turf/T = locate(1, 1, 1)
    var/obj/lt_o/o = new(T)
    o.name = "onmap"
    world.log << "onmap [refcount(o)]"
    o = null
    world.log << "dropped onmap"
    var/obj/lt_o/p = new(null)
    p.name = "nowhere"
    world.log << "nowhere [refcount(p)]"
    p = null
    world.log << "dropped nowhere"
    var/obj/lt_o/q = new(T)
    q.name = "moved"
    q = null
    for(var/obj/lt_o/z in T)
        if(z.name == "moved")
            z.loc = null
    world.log << "moved off map"
    for(var/obj/lt_o/z in T)
        del(z)
    world.log << "cleaned"

// del(): Del() runs first, then every reference reads null.
/proc/snip_lt_del_nulls()
    var/datum/lt_a/x = new("victim")
    var/datum/lt_a/y = x
    var/list/L = list(x)
    var/list/A = list()
    A[x] = 1
    A["v"] = x
    var/datum/lt_b/b = new
    b.held = x
    del(x)
    world.log << "after del"
    world.log << "[isnull(x)] [isnull(y)] [length(L)] [isnull(L[1])] [isnull(b.held)] [length(A)] [isnull(A["v"])]"

/datum/lt_c
    var/n = 0
/datum/lt_c/proc/loop()
    set waitfor = 0
    while(1)
        n++
        world.log << "loop [n]"
        sleep(1)
/datum/lt_c/proc/self_del()
    world.log << "before self del"
    del(src)
    world.log << "after self del"
/datum/lt_c/proc/self_del_outer()
    self_del()
    world.log << "outer after self del"

// del() stops the procs running on the object (a sleeping one, the one that deleted it, and that one's caller on src).
/proc/snip_lt_del_stops_procs()
    // conf-wait: 3
    var/datum/lt_c/c = new
    c.loop()
    sleep(1)
    del(c)
    world.log << "deleted"
    var/datum/lt_c/d = new
    d.self_del()
    world.log << "returned"
    var/datum/lt_c/e = new
    e.self_del_outer()
    world.log << "returned outer"

// ref() text and locate() after an object is gone, and whether the next object takes the same id.
/proc/snip_lt_ref_reuse()
    var/datum/lt_a/x = new("r1")
    var/r = ref(x)
    x = null
    world.log << "locate gone [isnull(locate(r))]"
    var/datum/lt_a/y = new("r2")
    world.log << "same ref [ref(y) == r] locate [locate(r) == y]"
    var/r2 = ref(y)
    del(y)
    world.log << "locate deleted [isnull(locate(r2))]"
    var/datum/lt_a/z = new("r3")
    world.log << "after del same [ref(z) == r2] locate [locate(r2) == z]"
    var/list/L = list()
    var/lr = ref(L)
    L = null
    var/list/L2 = list()
    world.log << "list same ref [ref(L2) == lr]"

var/global/datum/lt_saved
/datum/lt_res/Del()
    world.log << "res Del"
    lt_saved = src
    ..()

// Del() storing src: is the object kept, and does Del() run again when it is dropped again?
/proc/snip_lt_resurrect()
    var/datum/lt_res/x = new
    x = null
    world.log << "saved [isnull(lt_saved) ? "null" : "kept"]"
    lt_saved = null
    world.log << "dropped again [isnull(lt_saved) ? "null" : "kept"]"
    lt_saved = null

/datum/lt_nosuper/Del()
    world.log << "nosuper Del"

// Del() that does not call ..(): del() and the collector still destroy the object.
/proc/snip_lt_del_no_parent()
    var/datum/lt_nosuper/x = new
    var/datum/lt_nosuper/y = x
    del(x)
    world.log << "y [isnull(y)]"
    var/datum/lt_nosuper/z = new
    z = null
    world.log << "gc no parent"

// Two objects holding each other are not collected.
/proc/snip_lt_cycle()
    var/datum/lt_a/a = new("cyc1")
    var/datum/lt_a/b = new("cyc2")
    a.other = b
    b.other = a
    a = null
    b = null
    world.log << "cycle dropped"

// Dropping a holder drops what it held, in order.
/proc/snip_lt_chain()
    var/datum/lt_a/a = new("outer")
    a.other = new /datum/lt_a("inner")
    a = null
    world.log << "chain dropped"
    var/list/L = list(new /datum/lt_a("inlist1"), new /datum/lt_a("inlist2"))
    L = null
    world.log << "list dropped"
    var/list/A = list()
    A[new /datum/lt_a("askey")] = new /datum/lt_a("asvalue")
    A = null
    world.log << "assoc dropped"

/proc/lt_sleeper()
    set waitfor = 0
    var/datum/lt_a/x = new("sleeper")
    sleep(2)
    world.log << "sleeper woke [x.name_]"

// A sleeping proc's local holds its object until the proc ends.
/proc/snip_lt_sleeping_local()
    // conf-wait: 4
    lt_sleeper()
    world.log << "sleeper started"

// spawn() copies the locals: the spawned block holds the object after the spawner drops it.
/proc/snip_lt_spawn_capture()
    // conf-wait: 3
    var/datum/lt_a/x = new("spawned")
    spawn(1)
        world.log << "in spawn [x.name_]"
    x = null
    world.log << "spawner nulled"

/datum/lt_a/proc/nap()
    set waitfor = 0
    sleep(2)
    world.log << "nap woke [name_]"

// A sleeping proc's src holds its object.
/proc/snip_lt_src_holds()
    // conf-wait: 4
    var/datum/lt_a/x = new("napper")
    x.nap()
    x = null
    world.log << "napper dropped"

// A tagged object nobody else holds.
/proc/snip_lt_tag_holds()
    var/datum/lt_a/x = new("tagged")
    x.tag = "lt_tag_probe"
    x = null
    world.log << "tag dropped [isnull(locate("lt_tag_probe")) ? "gone" : "kept"]"
    var/datum/lt_a/k = locate("lt_tag_probe")
    if(k)
        k.tag = null
    k = null
    world.log << "untagged"

// Images and objects in overlays are appearance copies; vis_contents holds the object.
/proc/snip_lt_overlays()
    var/obj/lt_o/o = new
    o.name = "holder"
    var/image/I = new
    world.log << "image [refcount(I)]"
    o.overlays += I
    world.log << "image in overlays [refcount(I)]"
    var/obj/lt_o/p = new
    p.name = "overlay obj"
    o.overlays += p
    world.log << "obj in overlays [refcount(p)]"
    o.vis_contents += p
    world.log << "vis_contents [refcount(p)]"
    p = null
    world.log << "dropped in vis_contents"
    o.vis_contents.Cut()
    world.log << "vis cut"
    o = null
    world.log << "holder dropped"

// The vars and contents lists: live views or copies?
/proc/snip_lt_views()
    var/datum/lt_a/x = new("view")
    var/list/V = x.vars
    var/list/V2 = x.vars
    world.log << "vars same [V == V2]"
    x.name_ = "changed"
    world.log << "vars live [V["name_"]]"
    x = null
    world.log << "vars holds [V["name_"]]"
    V = null
    V2 = null
    world.log << "vars dropped"
    var/turf/T = locate(1, 1, 1)
    var/list/C = T.contents
    var/n = length(C)
    var/obj/lt_o/o = new(T)
    o.name = "viewed"
    world.log << "contents live [length(C) - n] same [C == T.contents]"
    for(var/obj/lt_o/z in C)
        world.log << "iter [z.name]"
    del(o)
    world.log << "after del [length(C) - n]"

// Associated keys: BYOND keeps a key that has an associated value in a second structure, which holds it again.
/proc/snip_lt_assoc_counts()
    var/datum/lt_a/x = new("ak")
    var/list/A = list()
    A[x] = 1
    world.log << "key with value [refcount(x)]"
    A[x] = null
    world.log << "key value nulled [refcount(x)]"
    var/list/B = list()
    B[x] = null
    world.log << "new key null value [refcount(x)]"
    var/list/C = list(x)
    world.log << "plain item [refcount(x)]"
    C["v"] = 2
    world.log << "list made assoc [refcount(x)]"
    var/list/D = list("k" = x)
    world.log << "as value [refcount(x)]"
    var/list/E = list()
    E[x] = x
    world.log << "key and value [refcount(x)]"
    E -= x
    world.log << "removed [refcount(x)]"
    A.Cut()
    B.Cut()
    C.Cut()
    D.Cut()
    world.log << "cut [refcount(x)]"

// The proc's return value `.` and a list held by a frame's args.
/proc/lt_dot_holder()
    . = new /datum/lt_a("dot")
    var/datum/lt_a/x = .
    world.log << "dot [refcount(x)]"
    x = null
    world.log << "dot only"

/proc/snip_lt_dot()
    lt_dot_holder()
    world.log << "returned"

/datum/lt_a/proc/lt_sleep_on_self()
    set waitfor = 0
    sleep(1)
    world.log << "woke [name_] [refcount(src)]"

// A list nobody holds is freed with what it holds; a datum held only by a sleeping proc's src.
/proc/snip_lt_list_drop()
    // conf-wait: 3
    var/list/L = list()
    L += new /datum/lt_a("first")
    L.len = 0
    world.log << "len zeroed"
    L += new /datum/lt_a("second")
    L.Remove(L[1])
    world.log << "removed"
    L += new /datum/lt_a("third")
    L[1] = null
    world.log << "replaced"
    var/datum/lt_a/s = new("sleepy")
    s.lt_sleep_on_self()
    s = null
    world.log << "sleepy dropped"

// Deferred counting (runtime_speed_4): Del() of a dropped object runs before the statement after the drop, wherever the last
// reference was (a local, an argument, a field, a list item, a return value, a discarded call result).
/proc/lt_order_take(datum/lt_a/a)
    var/datum/lt_a/b = a
    world.log << "took [b.name_]"

/proc/snip_lt_order_arg()
    lt_order_take(new /datum/lt_a("ordarg"))
    world.log << "after call"

/proc/snip_lt_order_loop()
    var/datum/lt_a/x
    for(var/i in 1 to 3)
        x = new /datum/lt_a("loop[i]")
        world.log << "made [i]"
    x = null
    world.log << "loop done"

/proc/snip_lt_order_field()
    var/datum/lt_a/h = new("holder")
    h.other = new /datum/lt_a("held")
    world.log << "field set"
    h.other = null
    world.log << "field dropped"
    h = null
    world.log << "holder dropped"

/proc/lt_order_inner(datum/lt_a/a)
    world.log << "inner [a.name_]"
    return a

/proc/snip_lt_order_outer()
    var/datum/lt_a/x = new("outer")
    lt_order_inner(x)
    world.log << "inner returned"
    lt_order_inner(lt_order_inner(x))
    world.log << "nested returned"
    x = null
    world.log << "outer dropped"

/proc/lt_order_make(n)
    var/datum/lt_a/made = new(n)
    return made

/proc/snip_lt_order_return()
    var/datum/lt_a/x = lt_order_make("kept")
    world.log << "got [x.name_]"
    lt_order_make("discarded")
    world.log << "discarded call"
    world.log << "inline [lt_order_make("inline").name_]"
    world.log << "after inline"
    x = null
    world.log << "returned dropped"

/proc/snip_lt_order_list()
    var/list/L = list(new /datum/lt_a("item1"), new /datum/lt_a("item2"))
    var/datum/lt_a/first = L[1]
    L.Cut()
    world.log << "cut, first [first.name_]"
    first = null
    world.log << "first dropped"
    L = list(new /datum/lt_a("item3"))
    world.log << "list replaced"
    L = null
    world.log << "list dropped"
