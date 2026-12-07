// The vars list of each atom kind: every builtin BYOND lists, in its order (a variants() row that sets icon_state checks
// `"icon_state" in D.vars` first).
/obj/vars_atom_thing
    var/variant
    var/age = 0
/mob/vars_atom_mob
    var/m = 1
/proc/snip_vars_atom_obj()
    var/obj/vars_atom_thing/O = new
    world.log << jointext(O.vars, ",")
    world.log << "[("desc" in O.vars)] [("icon_state" in O.vars)] [("icon" in O.vars)] [("suffix" in O.vars)]"
    O.vars["icon_state"] = "s"
    O.vars["desc"] = "d"
    world.log << "[O.icon_state] [O.desc]"
    qdel_vars_atom(O)
/proc/snip_vars_atom_mob()
    var/mob/vars_atom_mob/M = new
    world.log << jointext(M.vars, ",")
    qdel_vars_atom(M)
/proc/snip_vars_atom_turf()
    var/turf/T = locate(1, 1, 1)
    world.log << jointext(T.vars, ",")
/proc/snip_vars_atom_area()
    var/area/A = locate(/area) in world
    world.log << jointext(A.vars, ",")
/proc/snip_vars_atom_image()
    var/image/I = image('conf_icon.dmi')
    world.log << jointext(I.vars, ",")
/proc/qdel_vars_atom(atom/movable/A)
    A.loc = null
