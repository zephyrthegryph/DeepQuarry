/datum/event/electrical_storm
	announceWhen = 0		// Warn them shortly before it begins.
	startWhen = 30			// 1 minute
	endWhen = 60			// Set in setup()
	has_skybox_image = TRUE
	var/tmp/lightning_color as text|null
	var/tmp/list/valid_apcs /* List of valid APCs. */ //: list(/obj/machinery/power/apc)

/datum/event/electrical_storm/get_skybox_image()
	if(!lightning_color)
		lightning_color = pick("#ffd98c", "#ebc7ff", "#bdfcff", "#bdd2ff", "#b0ffca", "#ff8178", "#ad74cc")
	var/image/res = image('icons/skybox/electrobox.dmi', "lightning")
	res.color = lightning_color
	res.appearance_flags = RESET_COLOR
	res.blend_mode = BLEND_ADD
	return res

/datum/event/electrical_storm/announce()
	..()
	switch(severity)
		if(EVENT_LEVEL_MUNDANE)
			GLOB.command_announcement.Announce("A minor electrical storm has been detected near the [location_name()]. Please watch out for possible electrical discharges.", "[location_name()] Sensor Array", ANNOUNCER_MSG_ELECTRICAL_STORM)
		if(EVENT_LEVEL_MODERATE)
			GLOB.command_announcement.Announce("The [location_name()] is about to pass through an electrical storm. Please secure sensitive electrical equipment until the storm passes.", "[location_name()] Sensor Array", ANNOUNCER_MSG_ELECTRICAL_STORM)
		if(EVENT_LEVEL_MAJOR)
			GLOB.command_announcement.Announce("Alert. A strong electrical storm has been detected in proximity of the [location_name()]. It is recommended to immediately secure sensitive electrical equipment until the storm passes.", "[location_name()] Sensor Array", ANNOUNCER_MSG_ELECTRICAL_STORM)

/datum/event/electrical_storm/start()
	..()
	rel_clear(src, nameof(valid_apcs))
	for(var/obj/machinery/power/apc/A in REGISTRY_MEMBERS(REGISTRY_APCS))
		if(A.z in affecting_z)
			rel_add(src, nameof(valid_apcs), A)
	set_endWhen((severity * 60) + startWhen)

/datum/event/electrical_storm/tick()
	..()
	// See if shields can stop it first
	var/list/shields /*: list(/obj/machinery/power/shield_generator) */ = list()
	for(var/obj/machinery/power/shield_generator/G in registry_levels(REGISTRY_SHIELD_GENERATORS, affecting_z))
		if((G.z in affecting_z) && G.running && G.check_flag(MODEFLAG_EM))
			shields += G
	if(shields.len)
		var/obj/machinery/power/shield_generator/shield_gen = pick(shields)
		//Minor breaches aren't enough to let through frying amounts of power
		if(shield_gen.deal_shield_damage(30 * severity, SHIELD_DAMTYPE_EM) <= SHIELD_BREACHED_MINOR)
			return
	if(!length(valid_apcs))
		return
	var/list/picked_apcs /*: list(/obj/machinery/power/apc) */ = list()
	for(var/i=0, i< severity * 2, i++) // up to 2/4/6 APCs per tick depending on severity
		picked_apcs |= pick(valid_apcs)
	for(var/obj/machinery/power/apc/T in picked_apcs)
		affect_apc(T)

/datum/event/electrical_storm/proc/affect_apc(obj/machinery/power/apc/T) as null
	// Main breaker is turned off. Consider this APC protected.
	if(!T.operating)
		return

	// Decent chance to overload lighting circuit.
	if(prob(8 * severity))	//over double the original chance (3), because it's now only a one-in-four to blow the lights out entirely
		if(prob(75))	//flicker 'em
			for(var/obj/machinery/light/L in T.area)
				L.flicker(15)
		else	//blast 'em!
			T.overload_lighting()

	// Relatively small chance to emag the apc as apc_damage event does.
	if(prob(0.2 * severity))
		T.set_emagged(1)

// Overmap version
/datum/event/electrical_storm/overmap/announce()
	return

CAPABILITIES(/datum/event/electrical_storm)
	ref_many(nameof(valid_apcs))
