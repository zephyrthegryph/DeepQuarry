// Object storage and field access (runtime_speed_1): objects share their type's defaults until written, and one read site
// sees many types (the field cache's guards). Each snippet reads through one site in a loop, so a cached slot is reused.
/datum/speed1_base
    var/a = 1
    var/b = "base"
    var/list/l = list(1, 2)
/datum/speed1_base/child
    var/c = 3
    b = "child"
/datum/speed1_base/child/grand
    var/d = 4
/datum/speed1_other
    var/z = 0
    var/a = "other"
    var/b = 9
// A list default is a fresh list per instance: editing one object's list leaves the other's and the type's alone.
/proc/snip_speed1_list_default_per_instance()
    var/datum/speed1_base/x = new
    var/datum/speed1_base/y = new
    x.l += 3
    world.log << "[length(x.l)] [length(y.l)] [x.l == y.l] [length(initial(x.l))]"
// A write changes only that object; initial() still reads the type's default; an unwritten object keeps it.
/proc/snip_speed1_write_is_per_object()
    var/datum/speed1_base/child/x = new
    var/datum/speed1_base/child/y = new
    x.a = 10
    x.b = "x"
    world.log << "[x.a] [y.a] [x.b] [y.b] [initial(x.a)] [initial(x.b)]"
// One site, many types: a parent's variable on its subtypes, the same name at another slot on an unrelated type.
/proc/snip_speed1_one_site_many_types()
    var/list/objs = list(new /datum/speed1_base, new /datum/speed1_base/child, new /datum/speed1_other, new /datum/speed1_base/child/grand, new /datum/speed1_other, new /datum/speed1_base)
    var/s = ""
    for(var/i in 1 to 3)
        for(var/datum/D in objs)
            var/datum/speed1_base/B = D
            s += "[B.a]:[B.b],"
    world.log << s
// The same site writes then reads across types; a write to one never shows on another.
/proc/snip_speed1_site_writes_many_types()
    var/list/objs = list(new /datum/speed1_base/child/grand, new /datum/speed1_other, new /datum/speed1_base/child)
    var/n = 0
    for(var/datum/D in objs)
        var/datum/speed1_base/B = D
        n++
        B.a = n * 10
    var/s = ""
    for(var/datum/D in objs)
        var/datum/speed1_base/B = D
        s += "[B.a],"
    var/datum/speed1_base/child/grand/fresh = new
    world.log << "[s] [fresh.a] [fresh.d]"
// A /regex's name through a site that also reads a datum's name (the regex keeps its variables apart).
/datum/speed1_named
    var/name = "named"
/proc/snip_speed1_regex_and_datum_name()
    var/list/objs = list(new /datum/speed1_named, regex("ab+", "g"), new /datum/speed1_named)
    var/s = ""
    for(var/i in 1 to 2)
        for(var/datum/D in objs)
            s += "[D:name]|"
    world.log << s
// A turf replaced in place reads its new type's defaults through a site that cached the old type.
/turf/speed1_a
    var/speed1_v = "a"
/turf/speed1_b
    var/speed1_w = 0
    var/speed1_v = "b"
/proc/speed1_turf_v(turf/T)
    var/turf/speed1_a/A = T
    return A.speed1_v
/proc/snip_speed1_turf_replaced_reads_new_defaults()
    var/turf/T = locate(5, 5, 1)
    new /turf/speed1_a(T)
    T = locate(5, 5, 1)
    var/s = "[speed1_turf_v(T)],"
    T:speed1_v = "written"
    s += "[speed1_turf_v(T)],"
    new /turf/speed1_b(T)
    T = locate(5, 5, 1)
    s += "[speed1_turf_v(T)],"
    new /turf/speed1_a(T)
    T = locate(5, 5, 1)
    s += "[speed1_turf_v(T)]"
    new /turf(T)
    world.log << s
// Built-in variables through a site that also reads declared ones (loc, x, type, name on objs and turfs).
/obj/speed1_thing
    name = "thing"
/proc/snip_speed1_builtins_through_a_site()
    var/turf/T = locate(5, 4, 1)
    var/list/objs = list(new /obj/speed1_thing(T), T, new /obj/speed1_thing(T))
    var/s = ""
    for(var/i in 1 to 2)
        for(var/atom/A in objs)
            s += "[A.x],[A.y],[A.type],[A.name];"
    del(objs[1])
    del(objs[3])
    world.log << s
