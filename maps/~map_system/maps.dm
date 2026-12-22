var/datum/map/using_map = new USING_MAP_DATUM
GLOBAL_LIST_EMPTY(all_maps) //: list(text = /datum/map)

/hook/startup/proc/initialise_map_list() as num
	for(var/type in subtypesof(/datum/map))
		var/datum/map/M
		if(type == using_map.type)
			M = using_map
			M.setup_map()
		else
			M = new type
		if(!M.path)
			log_mapping("Map '[M]' does not have a defined path, not adding to map list!")
		else
			GLOB.all_maps[M.path] = M
	return 1


/datum/map
	var/name = "Unnamed Map" as text
	var/full_name = "Unnamed Map" as text
	var/path as text|null

	var/zlevel_datum_type /* If populated, all subtypes of this type will be instantiated and used to populate the *_levels lists. */ //: path|null
	var/list/base_turf_by_z = list() /* Custom base turf by Z-level. Defaults to world.turf for unlisted Z-levels */ //: list(text = path)

	// Automatically populated lists made static for faster lookups
	var/static/list/zlevels = list() //: list(text = /datum/map_z_level)
	var/static/list/station_levels = list() /* Z-levels the station exists on */ //: list(num)
	var/static/list/admin_levels = list() /* Z-levels for admin functionality (Centcom, shuttle transit, etc) */ //: list(num)
	var/static/list/contact_levels = list() /* Z-levels that can be contacted from the station, for eg announcements */ //: list(num)
	var/static/list/player_levels = list() /* Z-levels a character can typically reach */ //: list(num)
	var/static/list/sealed_levels = list() /* Z-levels that don't allow random transit at edge */ //: list(num)
	var/static/list/xenoarch_exempt_levels = list() /* Z-levels exempt from xenoarch finds and digsites spawning. */ //: list(num)
	var/static/list/persist_levels = list() /* Z-levels where SSpersistence should persist between rounds. Defaults to station_levels if unset. */ //: list(num)
	var/static/list/secret_levels = list() /* Z-levels that (non-admin) ghosts can't get to */ //: list(num)
	var/static/list/hidden_levels = list() /* Z-levels who's contents are hidden, but not forbidden (gateways) */ //: list(num)
	var/static/list/empty_levels = list() /* Empty Z-levels that may be used for various things */ //: list(num)
	var/static/list/vorespawn_levels = list() /* Z-levels where players are allowed to vore latejoin to. */ //: list(num)
	var/static/list/mappable_levels = list() /* List of levels where mapping or other similar devices might work fully */ //: list(num)
	var/static/list/below_blocked_levels = list() /* List of levels where mapping or other similar devices might work fully */ //: list(num)
	// End Static Lists

	// Z-levels available to various consoles, such as the crew monitor. Defaults to station_levels if unset.
	var/list/map_levels //: list(num)

	// E-mail TLDs to use for NTnet modular computer e-mail addresses
	var/list/usable_email_tlds = list("freemail.nt") //: list(text)

	//This list contains the z-level numbers which can be accessed via space travel and the percentile chances to get there.
	var/list/accessible_z_levels = list() //: list(text = num)

	//List of additional z-levels to load above the existing .dmm file z-levels using the maploader. Must be map template >>> NAMES <<<.
	var/list/lateload_z_levels = list() //: list(text)

	//Similar to above, but only pick ONE to load, useful for random away missions and whatnot
	var/list/lateload_gateway = list() //: list(text)
	var/list/lateload_overmap = list() /* The same thing as gateway, but not */ //: list(text)
	var/list/lateload_redgate = list() /* The same thing as gateway, but safe-ish */ //: list(text)

	var/list/allowed_jobs = list() /* Job datums to use. */ //: list(path /datum/job)
								//Works a lot better so if we get to a point where three-ish maps are used
								//We don't have to C&P ones that are only common between two of them
								//That doesn't mean we have to include them with the rest of the jobs though, especially for map specific ones.
								//Also including them lets us override already created jobs, letting us keep the datums to a minimum mostly.
								//This is probably a lot longer explanation than it needs to be.

	var/list/holomap_smoosh /* List of lists of zlevels to smoosh into single icons */ //: list(list(num|text))
	var/list/holomap_offset_x = list() //: list(num)
	var/list/holomap_offset_y = list() //: list(num)
	var/list/holomap_legend_x = list() //: list(num)
	var/list/holomap_legend_y = list() //: list(num)
	var/list/meteor_strike_areas /* Areas meteor strikes may choose to hit. */ //: list(path /area)
	var/ai_shell_restricted = FALSE as num // ition - are there z-levels restricted?
	var/ai_shell_allowed_levels = list() /* ition - which z-levels ARE we allowed to visit? */ //: list(num|text)

	// ition Start
	var/list/belter_docked_z = list() //: list(num|text)
	var/list/belter_transit_z = list() //: list(num|text)
	var/list/belter_belt_z = list() //: list(num|text)
	var/list/mining_station_z = list() //: list(num|text)
	var/list/mining_outpost_z = list() //: list(num|text)
	// ition End

	var/station_name  = "BAD Station" as text
	var/station_short = "Baddy" as text
	var/facility_type = "station" as text // Default to station instead of "facility"
	var/dock_name	 = "THE PirateBay" as text
	var/dock_type	 = "station" as text // for a list of valid types see the switch block in air_traffic.dm at line 148
	var/boss_name	 = "Captain Roger" as text
	var/boss_short	= "Cap'" as text
	var/company_name  = "BadMan" as text
	var/company_short = "BM" as text
	var/starsys_name  = "Dull Star" as text

	var/shuttle_docked_message as text|null
	var/shuttle_leaving_dock as text|null
	var/shuttle_called_message as text|null
	var/shuttle_recall_message as text|null
	var/shuttle_name  = "NAS |Faraday|" as text // default name 'NAS |Hawking|'
	var/emergency_shuttle_docked_message as text|null
	var/emergency_shuttle_leaving_dock as text|null
	var/emergency_shuttle_called_message as text|null
	var/emergency_shuttle_recall_message as text|null

	var/list/station_networks = list() /* Camera networks that will show up on the console. */ //: list(text)
	var/list/secondary_networks = list() /* Camera networks that exist, but don't show on regular camera monitors. */ //: list(text)

	var/bot_patrolling = TRUE as num				// Determines if this map supports automated bot patrols

	var/allowed_spawns = list("Arrivals Shuttle","Gateway", "Cryogenic Storage", "Cyborg Storage") //: list(text)

	var/use_overmap = 0 as num		  // If overmap should be used (including overmap space travel override)
	var/overmap_size = 20 as num		 // Dimensions of overmap zlevel if overmap is used.
	var/overmap_z = 0 as num			 // If 0 will generate overmap zlevel on init. Otherwise will populate the zlevel provided.
	var/overmap_event_areas = 0 as num  // How many event "clouds" will be generated
	/// The map's exterior route (code/world/systems/mapping_exterior.dm), started when CONTINUOUS_EXTERIOR is on; null for none.
	var/exterior_route_type = null //: path /datum/exterior_route|null

	/// The skybox a zlevel without a custom one uses, made from default_skybox_type.
	var/datum/skybox_settings/default_skybox
	/// What skybox do we use if a zlevel doesn't have a custom one? Provide a type (null: the plain /datum/skybox_settings).
	var/default_skybox_type = null //: path /datum/skybox_settings|null

	var/list/lobby_screens = list('html/lobby/fluffstation.webp') /* The list of lobby screen to pick() from. If left unset the first icon state is always selected. */ //: list(/file)

	var/default_law_type = /datum/ai_laws/nanotrasen /* The default lawset use by synth units, if not overriden by their laws var. */ //: path /datum/ai_laws|null

	var/id_hud_icons = 'icons/mob/hud.dmi' // Used by the ID HUD (primarily sechud) overlay.

	// Some maps include areas for that map only and don't exist when not compiled, so CI needs this to learn of new areas that are specific to a map.
	var/list/unit_test_exempt_areas = list() //: list(path)
	var/list/unit_test_exempt_from_atmos = list() //: list(path)
	var/list/unit_test_exempt_from_apc = list() //: list(path /area)
	var/list/unit_test_exempt_from_wires = list() //: list(path /area)
	var/list/unit_test_z_levels /* To test more than Z1, set your z-levels to test here. */ //: list(num)
	/// Skip the whole-station map-validity tests (APC/vent/scrubber coverage, wiring).
	/// Set on minimal CI harness maps (virgo_minitest) that aren't complete stations —
	/// those checks are meant for the live playable map and run under its own build.
	var/skip_map_validity_tests = FALSE as num

	var/list/planet_datums_to_make = list() /* Types of `/datum/planet`s that will be instantiated by SSPlanets. */ //: list(path /datum/planet)

	var/list/skipped_tests = list() /* /datum/unit_test's to skip */ //: list(path)

/datum/map/New()
	..()
	if(zlevel_datum_type)
		for(var/type in subtypesof(zlevel_datum_type))
			new type(src)
	if(!map_levels?.len)
		map_levels = station_levels.Copy()
	if(!mappable_levels?.len)
		mappable_levels = station_levels.Copy()
	if(!persist_levels?.len)
		persist_levels = station_levels.Copy()
	if(!mappable_levels?.len)
		mappable_levels = station_levels.Copy()
	if(!allowed_jobs || !allowed_jobs.len)
		allowed_jobs = subtypesof(/datum/job)
	var/skybox_type = default_skybox_type || /datum/skybox_settings
	var/datum/skybox_settings/made = new skybox_type()
	default_skybox = made

// Gets the current time on a current zlevel, and returns a time datum
/datum/map/proc/get_zlevel_time(z as num) as /datum/time
	if(!z)
		z = 1
	var/datum/planet/P = SSplanets.planet_at_z(z)
	// We found a planet tied to that zlevel, give them the time
	if(P?.current_time)
		return P.current_time

	// We have to invent a time
	else
		var/datum/time/T = new (station_time_in_ds)
		return T

// Returns a boolean for if it's night or not on a particular zlevel
/datum/map/proc/get_night(z as num) as num
	if(!z)
		z = 1
	var/datum/time/now = get_zlevel_time(z)
	var/percent = now.seconds_stored / now.seconds_in_day //practically all of these are in DS

	// First quarter, last quarter
	if(percent < 0.25 || percent > 0.75)
		return TRUE
	// Second quarter, third quarter
	else
		return FALSE

// Boolean for if we should use SSnightshift night hours
/datum/map/proc/get_nightshift() as num
	return get_night(5) // Defaults to z1, customize however you want on your own maps - Sif is 5

/datum/map/proc/setup_map() as null
	return

/datum/map/proc/perform_map_generation() as num
	return

/datum/map/proc/get_network_access(network as text) as num
	return 0

// By default transition randomly to another zlevel
/datum/map/proc/get_transit_zlevel(current_z_level as num) as num
	var/list/candidates /*: list(text = num) */ = using_map.accessible_z_levels.Copy()
	candidates.Remove(num2text(current_z_level))

	if(!candidates.len)
		return current_z_level
	return text2num(pickweight(candidates))

/datum/map/proc/get_empty_zlevel() as num
	// Try to free up a z level from existing temp sectors
	if(!empty_levels.len)
		for(var/Z in GLOB.map_sectors)
			var/obj/effect/overmap/visitable/sector/temporary/T = GLOB.map_sectors["[Z]"]
			T.cleanup() // If we can release some of these, do that.

	// Else, we need to buy a new one.
	if(!empty_levels.len)
		world.increment_max_z()
		empty_levels += world.maxz
	return pick_n_take(empty_levels)

/datum/map/proc/cache_empty_zlevel(z as num) as null
	if(z) // Else, it's not a valid z and we want to expunge it
		// The level is handed out again (get_empty_zlevel()) as somewhere else: nothing may keep naming its turfs, and a turf handle taken
		// before must not resolve to a turf of the next sector on it. The same release the expedition pool runs before it pools a level.
		var/dropped = relation_drop_z(z)
		log_world("Map: relation_drop_z(z[z]) cleared [dropped] relation view(s) before returning the level to the empty pool.")
		// The level no longer holds what a template load put there: it has no template identity any more.
		clear_template_level(z)
		empty_levels |= z

// restricted map view
/datum/map/proc/get_visible_map_levels(srcz as num, long_range = FALSE as num) as /list /*returns: list(num)*/
	if (long_range && (srcz in contact_levels))
		return contact_levels.Copy() - admin_levels
	//If in station levels, return station levels
	else if (srcz in station_levels)
		return station_levels.Copy()
	//Just give them back their zlevel
	else
		return list(srcz)

// Get a list of 'nearby' or 'connected' zlevels.
// You should at least return a list with the given z if nothing else.
/datum/map/proc/get_map_levels(srcz as num, long_range = FALSE as num, overmap_range = -1 as num) as /list /*returns: list(num)*/
	//Get what sector we're in
	var/obj/effect/overmap/visitable/O = get_overmap_sector(srcz)
	if(istype(O))
		//Just the sector we're in
		if(overmap_range == -1)
			return O.map_z.Copy()

		//Otherwise every sector we're on top of
		var/list/connections = list()
		var/turf/T = get_turf(O)
		var/turfrange = long_range ? max(0, overmap_range) : overmap_range
		for(var/obj/effect/overmap/visitable/V in range(turfrange, T))
			connections += V.map_z // Adding list to list adds contents
		return connections

	//Traditional behavior, if not in an overmap sector
	else
		//If long range, and they're at least in contact levels, return contact levels.
		if (long_range && read_once(srcz in contact_levels))
			return read_once(contact_levels.Copy())
		//If in station levels, return station levels
		else if (read_once(srcz in station_levels))
			return read_once(station_levels.Copy())
		//Just give them back their zlevel
		else
			return list(srcz)

/datum/map/proc/get_zlevel_name(index as num) as text
	var/datum/map_z_level/Z = zlevels["[index]"]
	return Z?.name

// Access check is of the type requires one. These have been carefully selected to avoid allowing the janitor to see channels he shouldn't
// This list needs to be purged but people insist on adding more cruft to the radio.
/datum/map/proc/default_internal_channels() as /list /*returns: list(text = list(num))*/
	return list(
		num2text(PUB_FREQ)   = list(),
		num2text(AI_FREQ)  = list(ACCESS_SYNTH),
		num2text(ENT_FREQ)   = list(),
		num2text(ERT_FREQ) = list(ACCESS_CENT_SPECOPS),
		num2text(COMM_FREQ)= list(ACCESS_HEADS),
		num2text(ENG_FREQ) = list(ACCESS_ENGINE_EQUIP, ACCESS_ATMOSPHERICS),
		num2text(MED_FREQ) = list(ACCESS_MEDICAL_EQUIP),
		num2text(MED_I_FREQ)=list(ACCESS_MEDICAL_EQUIP),
		num2text(BDCM_FREQ) =list(ACCESS_SECURITY),
		num2text(SEC_FREQ) = list(ACCESS_SECURITY),
		num2text(SEC_I_FREQ)=list(ACCESS_SECURITY),
		num2text(SCI_FREQ) = list(ACCESS_TOX,ACCESS_ROBOTICS,ACCESS_XENOBIOLOGY),
		num2text(SUP_FREQ) = list(ACCESS_CARGO, ACCESS_MINING_STATION),
		num2text(SRV_FREQ) = list(ACCESS_JANITOR, ACCESS_LIBRARY, ACCESS_HYDROPONICS, ACCESS_BAR, ACCESS_KITCHEN),
		num2text(EXP_FREQ) = list(ACCESS_EXPLORER)
	)

/datum/map/proc/get_skybox_datum(z as num) as /datum/skybox_settings
	var/datum/map_z_level/picked = zlevels["[z]"]
	if(picked?.custom_skybox)
		return picked.custom_skybox

	return default_skybox

// Another way to setup the map datum that can be convenient.  Just declare all your zlevels as subtypes of a common
// subtype of /datum/map_z_level and set zlevel_datum_type on /datum/map to have the lists auto-initialized.

// Structure to hold zlevel info together in one nice convenient package.
/datum/map_z_level
	var/z = 0 as num				// Actual z-index of the zlevel. This had better be right!
	var/name as text|null				// Friendly name of the zlevel
	var/flags = NONE as num		// Bitflag of which *_levels lists this z should be put into.
	/// Type path of the base turf for this z.
	var/base_turf = null //: path /turf|null
	var/transit_chance = 0 as num	// Percentile chance this z will be chosen for map-edge space transit.

// Holomaps
	var/holomap_offset_x = -1 as num	// Number of pixels to offset the map right (for centering) for this z
	var/holomap_offset_y = -1 as num	// Number of pixels to offset the map up (for centering) for this z
	var/holomap_legend_x = 96 as num	// x position of the holomap legend for this z
	var/holomap_legend_y = 96 as num	// y position of the holomap legend for this z

// Skybox
	/// This z's own skybox, made from custom_skybox_type.
	var/datum/skybox_settings/custom_skybox
	/// Can override skybox type here for this z.
	var/custom_skybox_type = null //: path /datum/skybox_settings|null

// Default constructor applies itself to the parent map datum
/datum/map_z_level/New(datum/map/map)
	if(!z) return
	map.zlevels["[z]"] = src
	if(flags & MAP_LEVEL_STATION) map.station_levels += z
	if(flags & MAP_LEVEL_ADMIN) map.admin_levels += z
	if(flags & MAP_LEVEL_CONTACT) map.contact_levels += z
	if(flags & MAP_LEVEL_PLAYER) map.player_levels += z
	if(flags & MAP_LEVEL_SEALED) map.sealed_levels += z
	if(flags & MAP_LEVEL_XENOARCH_EXEMPT) map.xenoarch_exempt_levels += z
	if(flags & MAP_LEVEL_VORESPAWN) map.vorespawn_levels += z
	if(flags & MAP_LEVEL_PERSIST) map.persist_levels.Add(z)
	if(flags & MAP_LEVEL_EMPTY)
		if(!map.empty_levels) map.empty_levels = list()
		map.empty_levels += z
	if(flags & MAP_LEVEL_CONSOLES)
		if (!map.map_levels) map.map_levels = list()
		map.map_levels += z
	if(flags & MAP_LEVEL_BELOW_BLOCKED)
		if (!map.below_blocked_levels) map.below_blocked_levels = list()
		map.below_blocked_levels += z
	if(base_turf)
		map.base_turf_by_z["[z]"] = base_turf
	if(transit_chance)
		map.accessible_z_levels["[z]"] = transit_chance
	if(flags & MAP_LEVEL_MAPPABLE)
		LAZYOR(map.mappable_levels, z)
	// Holomaps
	// Auto-center the map if needed (Guess based on maxx/maxy)
	if (holomap_offset_x < 0)
		holomap_offset_x = ((HOLOMAP_ICON_SIZE - world.maxx) / 2)
	if (holomap_offset_y < 0)
		holomap_offset_y = ((HOLOMAP_ICON_SIZE - world.maxy) / 2)
	// Assign them to the map lists
	LIST_NUMERIC_SET(map.holomap_offset_x, z, holomap_offset_x)
	LIST_NUMERIC_SET(map.holomap_offset_y, z, holomap_offset_y)
	LIST_NUMERIC_SET(map.holomap_legend_x, z, holomap_legend_x)
	LIST_NUMERIC_SET(map.holomap_legend_y, z, holomap_legend_y)
	if(custom_skybox_type)
		var/datum/skybox_settings/made = new custom_skybox_type()
		custom_skybox = made

/datum/map_z_level/lifecycle_keep(force as num)
	// A level the map holds is never deleted by accident; one made on its own (a sample of its defaults) is not a level of the map.
	if(!force || (using_map && using_map.zlevels["[z]"] == src))
		stack_trace("Attempt to delete a map_z_level instance [log_info_line(src)]")
	return !force

/datum/map_z_level/lifecycle_dematerialize()
	..()
	if (using_map.zlevels["[z]"] == src)
		using_map.zlevels -= "[z]"

/datum/map/proc/get_map_info() /*returns: text|list(text)*/
	return "No map information available"
