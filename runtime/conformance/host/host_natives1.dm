// Natives-direct lane 1 (runtime/docs/STATUS.md): loops whose variable's type keeps one category, and `vars` lists of one type.

// `for(var/turf/T in area)` visits the area's turfs only; obj, mob and area loops over an area and over `world` find what they did.
/area/nat1_loop
/obj/nat1_thing
/mob/nat1_mob
/proc/snip_area_loop_categories()
    var/area/nat1_loop/A = new
    var/turf/T1 = locate(4, 5, 1)
    var/turf/T2 = locate(5, 5, 1)
    var/area/old1 = T1.loc
    var/area/old2 = T2.loc
    A.contents += T1
    A.contents += T2
    var/obj/nat1_thing/O = new(T1)
    var/mob/nat1_mob/M = new(T2)
    var/list/names = list()
    for(var/turf/T in A)
        names += (T == T1 ? "T1" : (T == T2 ? "T2" : "?"))
    world.log << "turfs [jointext(names, ",")]"
    names = list()
    for(var/obj/X in A)
        names += (X == O ? "o" : "?")
    world.log << "objs [jointext(names, ",")]"
    names = list()
    for(var/mob/X in A)
        names += (X == M ? "m" : "?")
    world.log << "mobs [jointext(names, ",")]"
    names = list()
    for(var/atom/movable/X in A)
        names += (X == O ? "o" : (X == M ? "m" : "?"))
    world.log << "movables [jointext(names, ",")]"
    var/n = 0
    for(var/area/X in A)
        n++
    world.log << "areas in area [n]"
    var/found = 0
    for(var/area/X in world)
        if(X == A)
            found++
    world.log << "area in world [found]"
    var/turfs = 0
    for(var/turf/T in world)
        turfs++
    world.log << "turfs in world [turfs == world.maxx * world.maxy * world.maxz]"
    var/objs = 0
    for(var/obj/nat1_thing/X in world)
        objs++
    world.log << "objs in world [objs]"
    del(O)
    del(M)
    old1.contents += T1
    old2.contents += T2

// Two objects of one type: each `vars` list reads its own object, by name and by position, past the lookup index's thresholds.
/datum/nat1_vars
    var/v1 = 1
    var/v2 = 2
    var/v3 = 3
    var/v4 = 4
    var/v5 = 5
    var/v6 = 6
    var/v7 = 7
    var/v8 = 8
    var/v9 = 9
    var/v10 = 10
    var/v11 = 11
    var/v12 = 12
    var/v13 = 13
    var/v14 = 14
    var/v15 = 15
    var/v16 = 16
    var/v17 = 17
    var/v18 = 18
    var/v19 = 19
    var/v20 = 20
    var/v21 = 21
    var/v22 = 22
    var/v23 = 23
    var/v24 = 24
    var/v25 = 25
    var/v26 = 26
    var/v27 = 27
    var/v28 = 28
    var/v29 = 29
    var/v30 = 30
/proc/snip_vars_index_shared()
    var/datum/nat1_vars/D = new
    var/datum/nat1_vars/E = new
    E.v7 = 70
    var/list/V = D.vars
    var/list/W = E.vars
    var/list/seen = list()
    for(var/i in 1 to 8)
        seen += "[V["v[i]"]]/[W["v[i]"]]"
    world.log << "reads [jointext(seen, " ")]"
    world.log << "find [V.Find("v12") == W.Find("v12")] [V.Find("v12") > 0] [V.Find("nope")]"
    V["v3"] = 33
    world.log << "write [D.v3] [E.v3] [V["v3"]]"
    world.log << "len [length(V) == length(W)]"
    try
        world.log << "unknown [V["nope"]]"
    catch(var/exception/e)
        world.log << "unknown error [findtext(e.name, "nope") > 0]"
