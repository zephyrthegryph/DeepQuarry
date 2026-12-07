// Speed lane 4: which datums `for(var/datum/D)` enumerates (the live-object census counts images, matrices and mutable
// appearances on our side; does DreamDaemon list them at all?).

/proc/s4_count(kind)
    var/n = 0
    for(var/datum/D)
        if(kind == "image" && istype(D, /image))
            n++
        else if(kind == "matrix" && istype(D, /matrix))
            n++
        else if(kind == "mutable" && istype(D, /mutable_appearance))
            n++
    return n

/proc/snip_s4_enumerated_kinds()
    var/i0 = s4_count("image")
    var/m0 = s4_count("matrix")
    var/a0 = s4_count("mutable")
    var/list/held = list()
    for(var/k in 1 to 3)
        held += image('conf_icon.dmi')
        held += matrix()
        held += new /mutable_appearance()
    world.log << "image +[s4_count("image") - i0]"
    world.log << "matrix +[s4_count("matrix") - m0]"
    world.log << "mutable +[s4_count("mutable") - a0]"
    var/n = 0
    for(var/datum/D in held)
        n++
    world.log << "in held [n] of [held.len]"
    var/t = 0
    for(var/image/I)
        t++
    world.log << "typed image loop [t >= 3 ? "sees them" : "misses them"]"
