/obj/effect/decal/warning_stripes
	icon = 'icons/effects/warning_stripes.dmi'

CAPABILITIES(/obj/effect/decal/warning_stripes)
	map_resolver(GLOBAL_PROC_REF(resolve_warning_stripes))

/// The map resolver of warning stripes: a decal of the turf.
/proc/resolve_warning_stripes(atom/loc, path /*: path */, list/varedits /*: record(icon = /file|/icon|null, icon_state = text|null, dir = num|null, color = text|list(num)|null) */) as num
	var/obj/effect/decal/warning_stripes/P /*: path /obj/effect/decal/warning_stripes */ = path
	var/turf/T = get_turf(loc)
	if(!T)
		return TRUE
	var/image/I = image(MAP_VAR(P, varedits, icon), icon_state = MAP_VAR(P, varedits, icon_state), dir = MAP_VAR(P, varedits, dir))
	I.color = MAP_VAR(P, varedits, color)
	T.set_decals(T.decals ? T.decals + I : list(I)) // the floor's draw shows its decals
	return TRUE
