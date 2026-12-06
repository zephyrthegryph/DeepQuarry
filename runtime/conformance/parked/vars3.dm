// Dynamic var access (vars list of objects, global vars) and refs.
/datum/v3
    var/a = 1
    var/b = "x"
    var/list/l
    var/datum/v3/ref
/datum/v3/sub
    a = 5
    var/c = 3
/var/g_probe3 = 5
/proc/snip_vars_len_datum()
    var/datum/v3/d = new
    world.log << "[d.vars.len]"
/proc/snip_vars_names_datum()
    var/datum/v3/d = new
    var/s = ""
    for(var/v in d.vars)
        s += "[v],"
    world.log << s
/proc/snip_vars_names_sub()
    var/datum/v3/sub/d = new
    var/s = ""
    for(var/v in d.vars)
        s += "[v],"
    world.log << s
/proc/snip_vars_read_all()
    var/datum/v3/sub/d = new
    world.log << "[d.vars["a"]] [d.vars["b"]] [d.vars["c"]] [isnull(d.vars["l"])] [d.vars["type"]]"
/proc/snip_vars_assoc_view()
    var/datum/v3/d = new
    d.a = 9
    world.log << "[d.vars[1]] [d.vars[2]]"
/proc/snip_vars_write_new_key()
    var/datum/v3/d = new
    try
        d.vars["zz"] = 1
        world.log << "ok"
    catch(var/e)
        world.log << "err [e:name]"
/proc/snip_vars_write_list_var()
    var/datum/v3/d = new
    d.vars["l"] = list(1, 2)
    world.log << "[d.l.len]"
/proc/snip_vars_write_ref()
    var/datum/v3/d = new
    var/datum/v3/e = new
    d.vars["ref"] = e
    world.log << "[d.ref == e]"
/proc/snip_vars_in_test()
    var/datum/v3/d = new
    world.log << "[("a" in d.vars)] [("zz" in d.vars)]"
/proc/snip_vars_independent()
    var/datum/v3/d = new
    var/datum/v3/e = new
    d.vars["a"] = 2
    world.log << "[d.a] [e.a]"
/proc/snip_vars_global_read()
    world.log << "[global.vars["g_probe3"]]"
/proc/snip_vars_global_write()
    global.vars["g_probe3"] = 9
    world.log << "[g_probe3]"
/proc/snip_vars_global_missing()
    world.log << "[isnull(global.vars["zz_none"])]"
/proc/snip_vars_world_read()
    world.log << "[world.vars["name"] == world.name]"
/proc/snip_vars_proc_arg()
    world.log << vars_probe_proc(new /datum/v3)
/proc/vars_probe_proc(datum/v3/d)
    return "[d.vars["b"]]"
/proc/snip_vars_list_object()
    var/datum/v3/d = new
    var/list/L = d.vars
    d.a = 4
    world.log << "[L["a"]]"
/proc/snip_vars_list_write_through()
    var/datum/v3/d = new
    var/list/L = d.vars
    L["a"] = 8
    world.log << "[d.a]"
/proc/snip_vars_numeric_oob()
    var/datum/v3/d = new
    try
        world.log << "[d.vars[999]]"
    catch(var/e)
        world.log << "err [e:name]"
/proc/snip_vars_ref_text_list()
    var/list/L = list()
    var/t = "\ref[L]"
    world.log << "[copytext(t, 1, 5)] [length(t) > 4]"
/proc/snip_vars_ref_text_datum()
    var/datum/v3/d = new
    var/t = "\ref[d]"
    world.log << "[copytext(t, 1, 5)] [length(t) > 4] [t == "[ref(d)]"]"
/proc/snip_vars_ref_null()
    world.log << "\ref[null] [ref(null)]"
/proc/snip_vars_ref_roundtrip()
    var/datum/v3/d = new
    var/t = ref(d)
    world.log << "[locate(t) == d]"
/proc/snip_vars_ref_two_objects()
    var/datum/v3/d = new
    var/datum/v3/e = new
    world.log << "[ref(d) != ref(e)] [ref(d) == ref(d)]"
/proc/snip_vars_icon_macro_obj()
    var/datum/v3/d = new
    var/t = "\icon[d]"
    world.log << "[copytext(t, 1, 22)] [findtext(t, "SRC=[0x0]") != 0]"
/proc/snip_vars_icon_macro_num()
    world.log << "\icon[5]"
/proc/snip_vars_icon_macro_text()
    world.log << "\icon["abc"]"
/proc/snip_vars_th_vars()
    var/n = 3
    world.log << "[n]\th [n+1]\th [100]\th [112]\th [0]\th"
/proc/snip_vars_th_float()
    world.log << "[2.5]\th [-1]\th"
/proc/snip_vars_th_big()
    world.log << "[1000001]\th [111]\th [12]\th [13]\th [22]\th"
