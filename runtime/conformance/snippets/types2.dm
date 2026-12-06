/datum/t2a
    var/x = 1
    var/y = "s"
    var/list/l
    var/datum/t2a/ref
/datum/t2a/proc/hello(n = 3)
    return "hello [n]"
/datum/t2a/proc/self()
    return src
/datum/t2a/proc/getx()
    return x
/datum/t2a/proc/setx(v)
    x = v
    return x
/datum/t2a/New(a)
    if(a)
        x = a
/datum/t2b
    parent_type = /datum/t2a
    x = 5
/datum/t2b/hello(n = 4)
    return "b" + ..()
/datum/t2c
    parent_type = /datum/t2b
/datum/t2c/hello()
    return "c" + ..()
/datum/t2d
    var/static/count = 0
    var/id
/datum/t2d/New()
    count++
    id = count
/datum/t2e
    var/const/K = 7
    var/tmp/scratch = 3
/datum/t2f
    var/a = 1
    var/b = 2
/datum/t2f/New()
    a = b * 10
/datum/t2g
    var/v = 100
/datum/t2g/proc/ctor_probe()
    return v
/datum/t2h
    var/n
/datum/t2h/New(a, b)
    n = "[a]-[b]"
/datum/t2h/Del()
    world.log << "del [n]"
    ..()
/proc/snip_types_basic_new()
    var/datum/t2a/a = new
    world.log << "[a.x] [a.y] [isnull(a.l)] [isnull(a.ref)]"
/proc/snip_types_new_arg()
    var/datum/t2a/a = new(9)
    world.log << a.x
/proc/snip_types_new_path_var()
    var/p = /datum/t2b
    var/datum/t2a/a = new p
    world.log << "[a.x] [a.type]"
/proc/snip_types_new_args_path()
    var/p = /datum/t2a
    var/datum/t2a/a = new p(4)
    world.log << a.x
/proc/snip_types_default_arg()
    var/datum/t2a/a = new
    world.log << "[a.hello()] [a.hello(1)]"
/proc/snip_types_parent_type_chain()
    var/datum/t2c/c = new
    world.log << c.hello()
/proc/snip_types_parent_type_vars()
    var/datum/t2c/c = new
    world.log << "[c.x] [c.y]"
/proc/snip_types_parent_proc_inherited()
    var/datum/t2c/c = new
    world.log << "[c.getx()] [c.setx(8)] [c.getx()]"
/proc/snip_types_istype_chain()
    var/datum/t2c/c = new
    world.log << "[istype(c, /datum/t2a)][istype(c, /datum/t2b)][istype(c, /datum/t2c)][istype(c, /datum/t2d)][istype(c)][istype(c, /datum)]"
/proc/snip_types_ispath_forms()
    world.log << "[ispath(/datum/t2c, /datum/t2a)][ispath(/datum/t2a, /datum/t2c)][ispath(/datum/t2c)][ispath(/datum/t2a, /datum)]"
/proc/snip_types_typesof()
    var/list/L = typesof(/datum/t2a)
    world.log << "[L.len] [L[1]]"
/proc/snip_types_type_text()
    var/datum/t2c/c = new
    world.log << "[c.type] [c.parent_type] [/datum/t2c] [c.type == /datum/t2c]"
/proc/snip_types_static_var()
    var/datum/t2d/a = new
    var/datum/t2d/b = new
    world.log << "[a.id] [b.id] [a.count] [b.count]"
/proc/snip_types_const_tmp()
    var/datum/t2e/e = new
    world.log << "[e.K] [e.scratch]"
/proc/snip_types_new_runs_after_defaults()
    var/datum/t2f/f = new
    world.log << "[f.a] [f.b]"
/proc/snip_types_initial()
    var/datum/t2a/a = new
    a.x = 50
    world.log << "[initial(a.x)] [a.x] [initial(a.y)]"
/proc/snip_types_vars_list()
    var/datum/t2a/a = new
    world.log << "[a.vars["x"]] [a.vars.len > 3]"
/proc/snip_types_vars_write()
    var/datum/t2a/a = new
    a.vars["x"] = 77
    world.log << a.x
/proc/snip_types_vars_names()
    var/datum/t2f/f = new
    var/s = ""
    for(var/v in f.vars)
        if(v == "a" || v == "b")
            s += "[v]"
    world.log << s
/proc/snip_types_dynamic_var_read()
    var/datum/t2a/a = new
    var/name = "x"
    world.log << a.vars[name]
/proc/snip_types_dynamic_var_missing()
    var/datum/t2a/a = new
    world.log << "[isnull(a.vars["nosuch"])]"
/proc/snip_types_dynamic_call()
    var/datum/t2a/a = new
    world.log << call(a, "hello")(2)
/proc/snip_types_call_proc_path()
    var/datum/t2a/a = new
    world.log << call(a, /datum/t2a/proc/getx)()
/proc/snip_types_call_global()
    world.log << call("/proc/snip_helper_add")(2, 3)
/proc/snip_helper_add(a, b)
    return a + b
/proc/snip_types_call_global_path()
    world.log << call(/proc/snip_helper_add)(4, 5)
/proc/snip_types_hascall()
    var/datum/t2a/a = new
    world.log << "[hascall(a, "hello")] [hascall(a, "nosuch")]"
/proc/snip_types_src_self()
    var/datum/t2a/a = new
    world.log << (a.self() == a)
/proc/snip_types_del()
    var/datum/t2g/g = new
    del(g)
    world.log << isnull(g)
/proc/snip_types_del_hook()
    var/datum/t2h/h = new(1, 2)
    del(h)
    world.log << "after"
/proc/snip_types_new_args_order()
    var/datum/t2h/h = new(1, 2)
    world.log << h.n
/proc/snip_types_new_named_args()
    var/datum/t2h/h = new(b = 5, a = 6)
    world.log << h.n
/proc/snip_types_istype_null()
    world.log << "[istype(null, /datum)]"
/proc/snip_types_istype_text()
    world.log << "[istype("a", /datum)] [istype(list(), /list)] [istype(/datum, /datum)]"
/proc/snip_types_type_compare()
    var/datum/t2a/a = new
    var/datum/t2b/b = new
    world.log << "[a.type == b.type] [a.type == /datum/t2a]"
/proc/snip_types_type_as_text()
    var/datum/t2a/a = new
    world.log << "[a]"
/proc/snip_types_tag()
    var/datum/t2a/a = new
    world.log << "[isnull(a.tag)]"
/proc/snip_types_list_typed_var()
    var/list/L = list()
    L += new /datum/t2a
    var/datum/t2a/a = L[1]
    world.log << a.x
/proc/snip_types_new_on_text_path()
    var/datum/t2a/a = new /datum/t2a
    world.log << a.x
/proc/snip_types_proc_on_subtype_override_args()
    var/datum/t2b/b = new
    world.log << b.hello()
/proc/snip_types_path_ops()
    world.log << "[/datum/t2a/proc/getx] [/datum/t2a == /datum/t2a]"
/proc/snip_types_path_parent()
    var/p = /datum/t2c
    world.log << "[p:parent_type]"
/proc/snip_types_assign_typed_wrong()
    var/datum/t2a/a = "text"
    world.log << a
/proc/snip_types_proc_args_named()
    var/datum/t2a/a = new
    world.log << a.hello(n = 9)
/proc/snip_types_pass_args_list()
    var/datum/t2a/a = new
    world.log << a.hello(arglist(list(6)))
/proc/snip_types_chain_set()
    var/datum/t2a/a = new
    var/datum/t2a/b = new
    a.ref = b
    a.ref.x = 12
    world.log << "[b.x] [a.ref.getx()]"
/proc/snip_types_null_chain_read()
    var/datum/t2a/a = new
    world.log << "[a.ref?.x]|"
/proc/snip_types_safe_call()
    var/datum/t2a/a = new
    world.log << "[a.ref?.getx()]|[a?.getx()]"
