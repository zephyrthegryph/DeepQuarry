//making this separate from /obj/effect/landmark until that mess can be dealt with
/obj/effect/shuttle_landmark
	name = "Nav Point"
	icon = 'icons/effects/effects.dmi'
	icon_state = "energynet"
	anchored = TRUE
	invisibility = INVISIBILITY_ABSTRACT
	flags = SLANDMARK_FLAG_AUTOSET // We generally want to use current area/turf as base.

	//ID of the landmark
	var/landmark_tag //: text|null
	//ID of the controller on the dock side (intialize to id_tag, becomes reference)
	var/tmp/datum/docking_port/docking_controller
	var/docking_controller_tag as text|null	// the tag it starts as; resolved into docking_controller at init
	//Map of shuttle names to ID of controller used for this landmark for shuttles with multiple ones.
	var/list/special_dock_targets //: list(text = text)

	//When the shuttle leaves this landmark, it will leave behind the base area
	//also used to determine if the shuttle can arrive here without obstruction
	var/base_area /* the area type (or area) configured; Initialize() resolves it into landing_area() */ //: path|null
	/// The resolved area (a plain area var, set at Initialize()).
	var/tmp/area/landing_area
	//Will also leave this type of turf behind if set.
	var/base_turf //: path /turf|null
	//Name of the shuttle, null for generic waypoint
	var/shuttle_restricted as text|null
	//does it use docking codes?
	var/use_docking_codes = TRUE as num

/// Works out the area and turf it lands on and registers under its tag.
/obj/effect/shuttle_landmark/proc/register_landing() as null
	// Even if this flag is set, hardcoded values take precedence.
	if(flags & SLANDMARK_FLAG_AUTOSET)
		if(ispath(base_area))
			var/area/A = locate(base_area)
			if(!istype(A))
				CRASH("Shuttle landmark \"[landmark_tag]\" couldn't locate area [base_area].")
			landing_area = A
		else
			landing_area = get_area(src)
		var/turf/T = get_turf(src)
		if(T && !base_turf)
			base_turf = T.type
	else
		var/area/configured_area = isarea(base_area) ? base_area : locate(base_area || world.area)
		landing_area = configured_area
	SSshuttles.register_landmark(landmark_tag, src)

/// Put back on the map by the exterior route (its page restored, mapping_streaming.dm): the area it lands in is read again from where it is.
/obj/effect/shuttle_landmark/proc/landed_again() as null
	if((flags & SLANDMARK_FLAG_AUTOSET) && !ispath(base_area))
		landing_area = get_area(src)
	if(!base_turf)
		var/turf/T = get_turf(src)
		set_base_turf(T?.type)
	if(landmark_tag)
		SSshuttles.reregister_landmark(src) // one made again from a file: its saved tag, written after its setup registered it

CAPABILITIES(/obj/effect/shuttle_landmark)
	configure(movable_motion(unacidable = TRUE))
	configure(atom_rules(simulated = FALSE))
	setup(PROC_REF(register_landing))
	after_init(0, then(PROC_REF(find_docking_controller)))
	ref_one(nameof(docking_controller))

/// Finds the docking controller its tag names, once the map has made it.
/obj/effect/shuttle_landmark/proc/find_docking_controller(datum/act/timer/A) as null
	resolve_docking_controller()

/// Resolves docking_controller from its tag. Run after the map loads, and by a shuttle that starts here before that timer fires (the Shuttles
/// system boots first); it does nothing once the controller is found.
/obj/effect/shuttle_landmark/proc/resolve_docking_controller() as null
	if(!docking_controller_tag || docking_controller())
		return
	var/docking_tag = docking_controller_tag
	rel_set(src, nameof(docking_controller), SSshuttles.docking_port(docking_tag))
	if(!istype(docking_controller(), /datum/docking_port))
		log_mapping("Could not find docking controller for shuttle waypoint '[name]', docking tag was '[docking_tag]'.")
	// No QDELETING registration: docking_controller is a relation view, cleared when the controller dies.
	if(using_map.use_overmap)
		var/obj/effect/overmap/visitable/location = get_overmap_sector(z)
		if(location && location.docking_codes && use_docking_codes && docking_controller())
			docking_controller().set_docking_codes(location.docking_codes)

/obj/effect/shuttle_landmark/forceMove(atom/destination, direction as num, movetime as num)
	var/obj/effect/overmap/visitable/map_origin = get_overmap_sector(z)
	. = ..()
	var/obj/effect/overmap/visitable/map_destination = get_overmap_sector(z)
	if(map_origin != map_destination)
		if(map_origin)
			map_origin.remove_landmark(src, shuttle_restricted)
		if(map_destination)
			map_destination.add_landmark(src, shuttle_restricted)

//Called when the landmark is added to an overmap sector.
/obj/effect/shuttle_landmark/proc/sector_set(obj/effect/overmap/visitable/O, shuttle_name as text) as null
	shuttle_restricted = shuttle_name

/obj/effect/shuttle_landmark/proc/is_valid(datum/shuttle/shuttle) as num
	if(shuttle.current_location() == src)
		return FALSE
	// On the exterior route the pages under the ship's footprint must be resident (leased by its flight plan) and the footprint must not cross
	// a seam (mapping_exterior.dm, Ships). A landmark set aside with its page is the route's too: its page is asked for here.
	var/exterior_refusal = exterior_ship_arrival_refusal(shuttle, src)
	if(exterior_refusal)
		log_shuttle("Shuttle [shuttle] cannot arrive at [src] ([landmark_tag]) yet: [exterior_refusal]")
		return FALSE
	if(!loc)
		return FALSE // out of the world (set aside with a page that is not the route's any more): nowhere to land
	if(SHUTTLE_GRIDS_ENABLED && shuttle.interior_origin() == get_turf(src))
		return TRUE // Home still holds our cabin. Native reservation verifies ownership.
	for(var/area/A in shuttle.shuttle_area)
		var/list/translation /*: list(/turf = /turf) */ = get_turf_translation(shuttle.interior_origin(), get_turf(src), A.contents)
		if(check_collision(landing_area(), list_values(translation)))
			return FALSE
	var/conn = GetConnectedZlevels(z)
	for(var/w in (z - shuttle.multiz) to z)
		if(!(w in conn))
			return FALSE
	return TRUE

// This creates a graphical warning to where the shuttle is about to land in approximately five seconds.
/obj/effect/shuttle_landmark/proc/create_warning_effect(datum/shuttle/shuttle) as null
	if(shuttle.current_location() == src)
		return // TOO LATE!
	for(var/area/A in shuttle.shuttle_area)
		var/list/translation /*: list(/turf = /turf) */ = get_turf_translation(shuttle.interior_origin(), get_turf(src), A.contents)
		for(var/T in list_values(translation))
			new /obj/effect/temporary_effect/shuttle_landing(T) // It'll delete itself when needed.
	return

// Should return a readable description of why not if it can't depart.
/obj/effect/shuttle_landmark/proc/cannot_depart(datum/shuttle/shuttle) as num|text
	return FALSE

/obj/effect/shuttle_landmark/proc/shuttle_departed(datum/shuttle/shuttle) as null
	return

/obj/effect/shuttle_landmark/proc/shuttle_arrived(datum/shuttle/shuttle) as null
	return

/proc/check_collision(area/target_area, list/target_turfs /*: list(/turf) */) as num
	for(var/target_turf in target_turfs)
		var/turf/target = target_turf
		if(!target)
			return TRUE //collides with edge of map
		if(target.loc != target_area)
			return TRUE //collides with another area
		if(target.density)
			return TRUE //dense turf
	return FALSE

//
//Self-naming/numbering ones.
//
/obj/effect/shuttle_landmark/automatic
	name = "Navpoint"
	landmark_tag = "navpoint"
	flags = SLANDMARK_FLAG_AUTOSET
	var/original_name = null /* Save our mapped-in name so we can rebuild our name when moving sectors. */ //: text|null

CAPABILITIES(/obj/effect/shuttle_landmark/automatic)
	preset(nameof(original_name), PROC_REF(mapped_name))

/// The name the map gave, saved so the name can be rebuilt when the landmark moves sectors.
/obj/effect/shuttle_landmark/automatic/proc/mapped_name(target) as text
	return name

/// An automatic landmark tags itself with its coordinates and a random id, then registers under that tag (the setup hook, once the init chain has returned).
/// One made again from a saved page (mapping_exterior_disk.dm) already carries its tag: it keeps it, so a ship that names it still finds it.
/obj/effect/shuttle_landmark/automatic/register_landing()
	var/static/regex/tagged = regex(@"-\d+-\d+-\d+-\d+$")
	if(!tagged.Find(landmark_tag))
		landmark_tag += "-[x]-[y]-[z]-[random_id("landmarks",1,9999)]"
	return ..()

/obj/effect/shuttle_landmark/automatic/sector_set(obj/effect/overmap/visitable/O)
	..()
	name = ("[O.name] - [original_name] ([x],[y])")

//Subtype that calls explosion on init to clear space for shuttles
/obj/effect/shuttle_landmark/automatic/clearing
	var/radius = 10 as num

/// A clearing landmark also clears the dense turfs around it.
/obj/effect/shuttle_landmark/automatic/clearing/find_docking_controller(datum/act/timer/A)
	..()
	var/list/types /*: list(/turf = null|path) */ = list()
	for(var/turf/T in exterior_range(radius, src))
		if(T.density)
			types[T] = get_base_turf_by_area(T)
	if(length(types))
		place_turfs(types, clear = FALSE, label = "shuttle landmark clearing")

//
// Bluespace flare landmark beacon
//
/obj/item/spaceflare
	name = "bluespace flare"
	desc = "Burst transmitter used to broadcast all needed information for shuttle navigation systems. Has a flare attached for marking the spot where you probably shouldn't be standing."
	icon = 'icons/obj/device.dmi'
	icon_state = "bluflare"
	var/active as num|null

CAPABILITIES(/obj/item/spaceflare)
	configure(light_glow(color = "#3728ff"))
	op("self", in_hand(), then(PROC_REF(interaction_self)))

/// Old attack_self.
/obj/item/spaceflare/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!active)
		act_message(user, src, others = span_notice("%U% pulls the cord, activating %T%."))
		activate()
	return TRUE

/obj/item/spaceflare/proc/activate() as null
	if(active)
		return
	var/turf/T = get_turf(src)
	var/atom/container_atom = loc
	if(istype(container_atom, /mob))
		var/mob/M = container_atom
		if(!M.unEquip(src, T))
			return

	set_active(1)
	set_anchored(TRUE)

	var/obj/effect/shuttle_landmark/automatic/mark = new(T)
	mark.name = ("Beacon signal ([T.x],[T.y])")
	T.hotspot_expose(1500, 5)

/obj/item/spaceflare/draw(datum/look/look)
	..()
	if(active)
		look.state("bluflare_on")
		look.glow(0.3, 0.1, 6)

/// Accessor for the docking_controller var.
/obj/effect/shuttle_landmark/proc/docking_controller() as /datum/docking_port
	return docking_controller

/// The area this landmark leaves behind when a shuttle departs (resolved from base_area at Initialize()).
/obj/effect/shuttle_landmark/proc/landing_area() as /area
	return landing_area
