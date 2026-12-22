/obj/effect/wire_deleter
	name = "wire deleter"
	icon = 'icons/mob/screen1.dmi'
	icon_state = "x2"
	anchored = TRUE
	invisibility = INVISIBILITY_MAXIMUM

CAPABILITIES(/obj/effect/wire_deleter)
	configure(movable_motion(unacidable = TRUE))
	configure(atom_rules(simulated = FALSE))
	map_resolver(GLOBAL_PROC_REF(resolve_wire_deleter))

/// The map resolver of wire deleters: once the load is in place, a third of the tile's cables go.
/proc/resolve_wire_deleter(atom/loc, path /*: path */, list/varedits /*: list(text = json|path|/file|/icon|/datum) */) as num
	map_resolve_later(GLOBAL_PROC_REF(wire_deleter_cut), get_turf(loc), path, varedits)
	return TRUE

/proc/wire_deleter_cut(turf/T, path, list/varedits /*: list(text = json|path|/file|/icon|/datum) */) as null
	for(var/c in contents_of(T))
		if(istype(c, /obj/structure/cable))
			if(prob(33))
				spent(c)
