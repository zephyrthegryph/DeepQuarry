/turf
	///Lumcount added by sources other than lighting datum objects, such as the overlay lighting component.
	var/dynamic_lumcount = 0 as num

	var/dynamic_lighting = TRUE as num

	var/tmp/outdoors_adjacent = FALSE as num

	///Which directions does this turf block the vision of, taking into account both the turf's opacity and the movable opacity_sources.
	var/directional_opacity = NONE as num
	///Lazylist of movable atoms providing opacity sources.
	/// A relation list view (REL_LIST below): each opaque movable adds and removes itself on move, and a deleted one leaves it.
	var/list/atom/movable/opacity_sources

// Opacity changed on this turf (a door opened, a wall built): the glowing lights whose reach covers it walk their reach again, and the corner layer samples it again.
/turf/proc/reconsider_lights() as null
	client_glow_reconsider(src) // the lights in reach recompute their reach at the next lighting step (client_shadow.dm)
	lighting_smooth_dirty_turf(src) // this turf is sampled again (a wall takes no light, an opened door takes it)

/// This turf's lighting tiles among its underlays (its corner gradient, its walls tile, its white tile): what a snapshot of the turf's appearance leaves out.
/turf/proc/lighting_underlays() as /list /*returns: list(/mutable_appearance)*/
	. = list()
	for(var/mutable_appearance/U as anything in underlays)
		if(U.icon == LIGHTING_ICON)
			. += U

/// A copy of this turf's underlays without its lighting tiles: what a snapshot of the turf's appearance keeps (a gradient kept in it would come back stale).
/turf/proc/underlays_without_lighting() as /list /*returns: list(/image|/mutable_appearance)*/
	return underlays - lighting_underlays()

/// Replaces this turf's underlays with a snapshot, keeping its own lighting tiles.
/turf/proc/set_underlays_keeping_lighting(list/snapshot) as null
	var/list/lit /*: list(/mutable_appearance) */ = lighting_underlays()
	underlays = snapshot.Copy()
	underlays += lit

// Used to get a scaled lumcount: the light on the turf from the lights whose reach covers it and the sun (client_light_level.dm), plus dynamic_lumcount. A turf outside
// dynamic lighting, or any turf before the lighting system is up, is fully lit.
/turf/proc/get_lumcount(minlum = 0 as num, maxlum = 1 as num) as num
	if(!SSlighting.is_initialized() || !has_dynamic_lighting())
		return 1
	return CLAMP01((client_light_level(src) - minlum) / (maxlum - minlum) + dynamic_lumcount)

///Proc to add movable sources of opacity on the turf and let it handle lighting code.
/turf/proc/add_opacity_source(atom/movable/new_source) as null
	rel_add(src, nameof(opacity_sources), new_source)
	if(opacity)
		return
	recalculate_directional_opacity()


///Proc to remove movable sources of opacity on the turf and let it handle lighting code.
/turf/proc/remove_opacity_source(atom/movable/old_source) as null
	rel_remove(src, nameof(opacity_sources), old_source)
	if(opacity) //Still opaque, no need to worry on updating.
		return
	recalculate_directional_opacity()

///Setter for the byond luminosity var
/turf/proc/set_luminosity(new_luminosity as num, force as num) as null
	if(((is_outdoors() && !force) || outdoors_adjacent) && (z in GLOB.fake_sunlight_zs)) //Special exception for fakesun lit tiles
		return

	luminosity = new_luminosity

///Calculate on which directions this turfs block view.
/turf/proc/recalculate_directional_opacity() as num
	. = directional_opacity
	if(opacity)
		directional_opacity = ALL_CARDINALS
		if(. != directional_opacity)
			sight_opacity_changed(src)
			reconsider_lights()
			client_glow_wall_sync()
		return
	directional_opacity = NONE
	for(var/atom/movable/opacity_source as anything in opacity_sources)
		if(opacity_source && opacity_source.flags & ON_BORDER)
			directional_opacity |= opacity_source.dir
		else //If fulltile and opaque, then the whole tile blocks view, no need to continue checking.
			directional_opacity = ALL_CARDINALS
			break
	if(. != directional_opacity)
		sight_opacity_changed(src)
		client_glow_wall_sync()
	if(. != directional_opacity && (. == ALL_CARDINALS || directional_opacity == ALL_CARDINALS))
		reconsider_lights() //The lighting system only cares whether the tile is fully concealed from all directions or not.


/turf/proc/change_area(area/old_area, area/new_area) as null
	reactor_area_changed()
	if(SSlighting.is_initialized() && new_area.dynamic_lighting != old_area.dynamic_lighting && !new_area.dynamic_lighting)
		set_luminosity(1) // outside dynamic lighting BYOND shows the turf whole

/turf/proc/has_dynamic_lighting() as num
	var/area/A = loc
	return (IS_DYNAMIC_LIGHTING(src) && IS_DYNAMIC_LIGHTING(A))

/// The turf moved to another area: lights on it follow the new area's power key
/// (KEY_AREA_POWER). Paths that move turfs with a bare `area.contents +=` skip this
/// until M3's area channel event replaces the key.
/turf/proc/reactor_area_changed() as null
	for(var/obj/machinery/light/L in turf_contents_of_type(src, /obj/machinery/light))
		L.refresh_area()




