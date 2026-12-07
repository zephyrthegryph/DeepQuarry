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
