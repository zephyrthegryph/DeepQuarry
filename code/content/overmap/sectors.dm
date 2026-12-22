//===================================================================================
//Overmap object representing zlevel(s)
//===================================================================================
/obj/effect/overmap/visitable
	name = "map object"
	scannable = TRUE
	scanner_desc = "!! No Data Available !!"

	icon_state = "generic"

	/// Shows up on nav computers automatically
	var/known = TRUE as num
	/// Name prior to being scanned if !known
	var/unknown_name = "unknown sector" as text
	var/real_name as text|null // Used for late-load overmap ship distress beacons and scan_data for lateload/vvar'd scannable overmap objects
	var/real_desc //: text|null
	/// Icon_state prior to being scanned if !known
	var/unknown_state = "field" as text
	//Set to null. Exists only for admins/GMs when spawning overmap objects.
	//We need these as normal functionality relies on initial() which do not work at all with GM shenanigans.
	var/real_icon /* Holds the .dmi file for icon_state to pick from. Leave null if using standard overmap.dmi */ //: /icon|null
	var/real_icon_state /* actual icon name to be used. Find examples inside 'icons/obj/overmap.dmi' */ //: text|null
	var/real_color //: text|null

	var/list/map_z = list() /* ALLOW(instance_list): d: the sector's z-levels, filled when the sector registers */ //: list(num|text)
	var/list/extra_z_levels /* if you need to manually insist that these z-levels are part of this sector, for things like edge-of-map step trigger transitions rather than multi-z complexes */ //: list(num)

	var/list/initial_generic_waypoints /* store landmark_tag of landmarks that should be added to the actual lists below on init. */ //: list(text)
	var/list/initial_restricted_waypoints /* For use with non-automatic landmarks (automatic ones add themselves). */ //: list(text = list(text))

	var/list/generic_waypoints /* waypoints that any shuttle can use */ //: list(/obj/effect/shuttle_landmark)
	var/list/restricted_waypoints /* waypoints for specific shuttles (relation list; each landmark's shuttle_restricted names its shuttle) */ //: list(text = list(/obj/effect/shuttle_landmark))
	var/docking_codes //: text|null

	var/start_x as num|null			//Coordinates for self placing
	var/start_y as num|null			//will use random values if unset

	var/base = 0 as num		//starting sector, counts as station_levels
	var/in_space = 1 as num	//can be accessed via lucky EVA
	/// The player and sealed levels registering this sector added (the ones it takes back when it unregisters).
	var/list/added_player_levels //: list(num)
	var/list/added_sealed_levels //: list(num)


	var/has_distress_beacon as num|null
	var/list/levels_for_distress //: list(num|text)
	var/list/unowned_areas /* areas we don't own despite them being present on our z */ //: list(path)




CAPABILITIES(/obj/effect/overmap/visitable)
	setup(PROC_REF(register_sector))
	hover(PROC_REF(sector_hovered))
	rolls(nameof(docking_codes), PROC_REF(roll_docking_codes))
	ref_many(nameof(generic_waypoints))
	ref_many(nameof(restricted_waypoints))

REGISTRY_MEMBERSHIP(/obj/effect/overmap/visitable, REGISTRY_OVERMAP_VISITABLES)

/// Finds and registers its z-levels, joins the shuttle system's queue and shows itself as known or unknown.
/obj/effect/overmap/visitable/proc/register_sector() as null
	find_z_levels() // This populates map_z and assigns z levels to the ship.
	register_z_levels() // This makes external calls to update global z level information.

	// Celestial and docking positions live in SSflight. The object is
	// only an identity/z-ownership anchor and does not occupy a navigation grid.
	moveToNullspace()


	#ifdef TESTING
	testing("Located sector \"[name]\" at [start_x],[start_y], containing Z [english_list(map_z)]")
	#endif

	SSshuttles.queue_sector_init(src) //Queued for further init. Will populate the waypoint lists; waypoints not spawned yet will be added in as they spawn.

	if(known)
		plane = PLANE_LIGHTING_ABOVE
		for(var/obj/machinery/computer/ship/helm/H in REGISTRY_MEMBERS(REGISTRY_MACHINES))
			H.get_known_sectors()
	else
		real_appearance = image(icon, src, icon_state)
		real_appearance.override = TRUE
		real_name = name
		name = unknown_name
		icon_state = unknown_state
		color = null
		real_desc = desc
		desc = "Scan this to find out more information."
	//at the moment only used for the OM location renamer. Initializing here in case we want shuttles incl as well in future. Also proc definition convenience.

	for(var/i in 1 to length(levels_for_distress))
		var/current = levels_for_distress[i]
		if(isnum(current))
			continue
		levels_for_distress[i] = GLOB.map_templates_loaded[current]
	if(!levels_for_distress)
		levels_for_distress = list(1)

//To be used by GMs and calling through var edits for the overmap object
//It causes the overmap object to "reinitialize" its real_appearance for known = FALSE objects
//Includes an argument that allows GMs/Admins to set a previously known sector to unknown. Set to any value except 0/False/Null to activate
// You generally shouldn't destroy these.
// its z-levels are unregistered.
/obj/effect/overmap/visitable/lifecycle_dematerialize()
	testing("Deleting [src] overmap sector at [x],[y]")
	unregister_z_levels()
	return ..()

//This is called later in the init order by SSshuttles to populate sector objects. Importantly for subtypes, shuttles will be created by then.
/obj/effect/overmap/visitable/proc/populate_sector_objects() as null

/obj/effect/overmap/visitable/proc/get_areas() as /list /*returns: list(/area)*/
	. = list()
	for(var/area/A)
		if (A.z in map_z)
			. += A

/obj/effect/overmap/visitable/proc/find_z_levels() as null
	if(!LAZYLEN(map_z)) // If map_z is already populated use it as-is, otherwise start with connected z-levels.
		map_z = GetConnectedZlevels(z)

	// extra_z_levels may need to be resolved
	for(var/extra_z in extra_z_levels)
		if(isnum(extra_z))
			LAZYOR(map_z, extra_z)
			continue
		var/resolved_z = GLOB.map_templates_loaded[extra_z]
		if(resolved_z)
			LAZYOR(map_z, resolved_z)
		else
			admin_notice(span_danger("[src] could not find z_level [extra_z]!"), R_DEBUG)

/obj/effect/overmap/visitable/proc/register_z_levels() as null
	for(var/zlevel in map_z)
		rel_add(GLOB, nameof(GLOB.map_sectors), src, "[zlevel]")

	// Only the levels this sector made player or sealed are taken back at unregister: a level the map (or another sector) already had stays.
	added_player_levels = map_z - using_map.player_levels
	using_map.player_levels |= map_z
	if(!in_space)
		added_sealed_levels = map_z - using_map.sealed_levels
		using_map.sealed_levels |= map_z

/obj/effect/overmap/visitable/proc/unregister_z_levels() as null
	// map_sectors is keyed by the level as text ("[zlevel]"): removing the numbers of map_z left a dead sector there, which a later get_overmap_sector() handed out (a
	// dying stardog ship linked by the next test's nav console, J9).
	for(var/zlevel in map_z)
		if(GLOB.map_sectors["[zlevel]"] == src)
			rel_add(GLOB, nameof(GLOB.map_sectors), null, "[zlevel]")

	using_map.player_levels -= added_player_levels
	using_map.sealed_levels -= added_sealed_levels
	added_player_levels = null
	added_sealed_levels = null

/obj/effect/overmap/visitable/get_scan_data()
	if(!known)
		known = TRUE
		name = (real_name ? real_name : initial(name))
		set_color((real_color ? real_color : initial(color)))
		desc = (real_desc ? real_desc : initial(desc))
		if(real_icon)  //Only true if GMs/Admins want a non-standard icon from outside 'icons/obj/overmap.dmi'
			set_icon(real_icon)
		set_icon_state((real_icon_state ? real_icon_state : initial(icon_state)))
	return ..()

/obj/effect/overmap/visitable/proc/get_space_zlevels() as /list /*returns: list(num|text)*/
	if(in_space)
		return map_z
	else
		return list()

//Helper for init.
/obj/effect/overmap/visitable/proc/check_ownership(obj/object) as num
	var/area/A = get_area(object)
	if(A in shuttles_shuttle_areas())
		return 0
	if(is_type_in_list(A, unowned_areas))
		return 0
	if(get_z(object) in map_z)
		return 1

//If shuttle_name is false, will add to generic waypoints; otherwise will add to restricted. Does not do checks.
/obj/effect/overmap/visitable/proc/add_landmark(obj/effect/shuttle_landmark/landmark, shuttle_name as text) as null
	landmark.sector_set(src, shuttle_name)
	if(shuttle_name)
		rel_add(src, nameof(restricted_waypoints), landmark)
	else
		rel_add(src, nameof(generic_waypoints), landmark)

/obj/effect/overmap/visitable/proc/remove_landmark(obj/effect/shuttle_landmark/landmark, shuttle_name as text) as null
	if(shuttle_name)
		rel_remove(src, nameof(restricted_waypoints), landmark)
	else
		rel_remove(src, nameof(generic_waypoints), landmark)

/obj/effect/overmap/visitable/proc/get_waypoints(shuttle_name as text) as /list /*returns: list(/datum|text = text)*/
	. = list()
	for(var/obj/effect/overmap/visitable/contained in contents_of(src))
		. += contained.get_waypoints(shuttle_name)
	for(var/waypoint_key in generic_waypoints)
		.[waypoint_key] = name
	if(shuttle_name)
		for(var/obj/effect/shuttle_landmark/thing as anything in restricted_waypoints)
			if(thing.shuttle_restricted == shuttle_name)
				.[thing] = name

/obj/effect/overmap/visitable/proc/generate_skybox(zlevel as num) as null
	return

/obj/effect/overmap/visitable/proc/cleanup() as num
	return FALSE

/obj/effect/overmap/visitable/proc/sector_hovered(datum/act/input/A) as null
	if(A.entered)
		openToolTip(user = A.actor, tip_src = src, params = A.params, title = name)
		A.actor?.client?.note_hover(src)
	else
		closeToolTip(A.actor, src)

/obj/effect/overmap/visitable/sector
	name = "generic sector"
	desc = "Sector with some stuff in it."
	icon_state = "sector"
	anchored = TRUE

/obj/effect/overmap/visitable/proc/distress(mob/user) as num
	if(has_distress_beacon)
		return FALSE
	set_has_distress_beacon(TRUE)
	admin_chat_message(message = "Overmap panic button hit on z[z] ([name]) by '[user?.ckey || "Unknown"]'", color = "#FF2222")
	// start: Making the rescue beacon more generic rather then upstreams
	var/message = "This is an automated distress signal from a MIL-DTL-93352-compliant beacon transmitting on [PUB_FREQ*0.1]kHz. \
	This beacon was launched from '[real_name ? real_name : initial(name)]'. Additional information has been provided for rescuers: [get_distress_info()]. \
	This message will repeat one time in 5 minutes. Thank you for your urgent assistance."
	// end

	for(var/zlevel in levels_for_distress)
		GLOB.priority_announcement.Announce(message, new_title = "Automated Distress Signal", new_sound = ANNOUNCER_MSG_DISTRESS_SIGNAL, zlevel = zlevel)


	after(src, 5 MINUTES, PROC_REF(distress_update))
	return TRUE

/// A lit "distress" marker while the beacon is out.
/obj/effect/overmap/visitable/draw(datum/look/look)
	..()
	if(has_distress_beacon)
		look.overlay(look_overlay_image(icon, "distress", plane = PLANE_LIGHTING_ABOVE, appearance_flags = KEEP_APART|RESET_TRANSFORM|RESET_COLOR))

/obj/effect/overmap/visitable/proc/get_distress_info() as text
	return "\[X:[x], Y:[y]\]"

/obj/effect/overmap/visitable/proc/distress_update() as null // start: Making the rescue beacon more generic rather then upstreams
	var/message = "This is the final message from the distress beacon launched from '[real_name ? real_name : initial(name)]'. Additional information has been provided for rescuers: [get_distress_info()]. \
	Thank you for your urgent assistance."
	// end

	for(var/zlevel in levels_for_distress)
		GLOB.priority_announcement.Announce(message, new_title = "Automated Distress Signal", new_sound = ANNOUNCER_MSG_DISTRESS_SIGNAL, zlevel = zlevel)

/// A sector the map gave no docking codes gets four random capital letters.
/obj/effect/overmap/visitable/proc/roll_docking_codes(datum/roller/R) as text
	return "[ascii2text(R.number(65, 90))][ascii2text(R.number(65, 90))][ascii2text(R.number(65, 90))][ascii2text(R.number(65, 90))]"
