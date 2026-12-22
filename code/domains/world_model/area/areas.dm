// Areas.dm

GLOBAL_LIST_EMPTY(areas_by_type) //: list(path = /area)

/area
	var/fire = 0 as num
	var/atmos = 1 as num
	var/atmosalm = 0 as num
	var/poweralm = 1 as num
	var/party = null as num|null
	level = null
	name = "Unknown"
	icon = 'icons/turf/areas.dmi'
	icon_state = "unknown"
	plane = PLANE_LIGHTING_ABOVE //In case we color them
	luminosity = 0
	mouse_opacity = 0
	var/lightswitch = 1 as num

	var/eject = null as num|null

	var/debug = 0 as num
	var/requires_power = 1 as num
	var/always_unpowered = 0 as num	//this gets overriden to 1 for space in area/New()

	// Power channel status - Is it currently energized?
	var/power_equip = TRUE as num
	var/power_light = TRUE as num
	var/power_environ = TRUE as num

	// Oneoff power usage - Used once and cleared each power cycle
	var/oneoff_equip = 0 as num
	var/oneoff_light = 0 as num
	var/oneoff_environ = 0 as num

	var/music = null //: text|/sound|null
	var/has_gravity = TRUE as num // Don't check this var directly; use get_gravity() instead
	var/obj/machinery/power/apc/apc = null
	/// The APC runs night-shift lighting (derived from it; the lights read it).
	var/lights_nightshift = FALSE as num
	/// The APC switched emergency lighting off (derived from it; the lights read it).
	var/lights_emergency_off = FALSE as num
	var/list/all_doors = null /* Added by Strumpetplaya - Alarm Change - Contains a list of doors adjacent to this area */ //: list(/obj/machinery/door/firedoor)
	var/firedoors_closed = 0 as num
	var/arfgs_active = 0 as num
	var/list/ambience //: list(/file)
	var/list/forced_ambience = null //: list(/file)
	var/sound_env = STANDARD_STATION as num
	var/base_turf /* The base turf type of the area, which can be used to override the z-level's base turf */ //: path|null
	VAR_PROTECTED/color_grading = null /* Color blending for clients that enter this area */ //: list(num)|text|null

/area/New()
	// Used by the maploader, this must be done in New, not init
	// Every area registers here and is never freed: code that needs a dynamic area for many turfs makes ONE instance and moves the turfs with ChangeArea(), never one `new` per turf.
	GLOB.areas_by_type[type] = src // ALLOW(registry): areas are immortal plain refs (never relation targets); the maploader looks them up by type in New(), before any registry join
	return ..()

/area/lifecycle_dematerialize()
	..()
	// Dynamically created areas must not remain pinned by the type lookup after
	// their turfs have been reassigned during map teardown.
	if(GLOB.areas_by_type[type] == src)
		GLOB.areas_by_type?.Remove(type)

/// An area with dynamic lighting is dark of its own (a setup() hook, once its init chain has returned).
/area/proc/set_ambient_luminosity() as null
	luminosity = !(dynamic_lighting)
	if(SSlighting.is_initialized())
		set_client_visible_shown(TRUE) // an area made after boot joins the visibility plane (client_glow_whites_set() shows the boot's)

/// An area's pass after the map load: its power state and spoiler cover, once its machines exist (area_after_init() is extended by the
/// away-mission spawns and the turf initializers).
/area/proc/area_after_init(datum/act/timer/A) as num
	if(!requires_power || !apc)
		set_channels(FALSE, FALSE, FALSE, notify = FALSE)
	power_change()		// all machines set to current power level, also updates lighting icon

/// The one place a turf is moved between areas. Areas aren't ledger holders:
/// a turf's area is the engine's own area membership, so this is a raw
/// contents write by design. Callers still run their own lighting/power
/// follow-up (ChangeArea(), or turf.change_area()).
/turf/proc/assign_area(area/A) as null
	A.contents += src // ALLOW(containment): area membership of a turf, not containment

// Changes the area of T to A. Do not do this manually.
// Area is expected to be a non-null instance.
/proc/ChangeArea(turf/T, area/A) as null
	if(!istype(A))
		CRASH("Area change attempt failed: invalid area supplied.")
	var/area/old_area = get_area(T)
	if(old_area == A)
		return
	// NOTE: BayStation calles area.Exited/Entered for the TURF T.  So far we don't do that.s
	// NOTE: There probably won't be any atoms in these turfs, but just in case we should call these procs.
	T.assign_area(A)
	T.reactor_area_changed()
	if(old_area)
		// Handle dynamic lighting update if
		if(SSlighting.is_initialized() && T.dynamic_lighting && old_area.dynamic_lighting != A.dynamic_lighting && !A.dynamic_lighting)
			T.set_luminosity(1) // outside dynamic lighting BYOND shows the turf whole
		for(var/atom/movable/AM in turf_contents_of_type(T, /atom/movable))
			old_area.Exited(AM, A)
	for(var/atom/movable/AM in turf_contents_of_type(T, /atom/movable))
		A.Entered(AM, old_area)
	for(var/obj/machinery/M in turf_contents_of_type(T, /obj/machinery))
		M.area_changed(old_area, A)

/area/proc/get_contents() as /list /*returns: list(/atom)*/
	return contents

/area/proc/get_cameras() as /list /*returns: list(/obj/machinery/camera)*/
	var/list/cameras /*: list(/obj/machinery/camera) */ = list()
	for (var/obj/machinery/camera/C in area_contents_of_type(src, /obj/machinery/camera))
		cameras += C
	return cameras

/area/proc/atmosalert(danger_level as num, alarm_source /*: /atom */) as num
	// original used /obj/machinery/alarm (ZAS air alarm). LINDA's
	// air alarm is /tg/-vendored in code/atmospherics/machinery/air_alarm/
	// but not yet wired into the build. Until that lands, the proc behaves as a
	// pure-danger-level tracker without per-machine alarm-source aggregation.
	if (danger_level == 0)
		GLOB.atmosphere_alarm.clearAlarm(src, alarm_source)
	else
		GLOB.atmosphere_alarm.triggerAlarm(src, alarm_source, severity = danger_level)

	if(danger_level != atmosalm)
		set_atmosalm(danger_level)
		//closing the doors on red and opening on green provides a bit of hysteresis that will hopefully prevent fire doors from opening and closing repeatedly due to noise
		if (danger_level < 1 || danger_level >= 2)
			firedoors_update()

		air_alarms_refresh()

		return 1
	return 0

// Either close or open firedoors and arfgs depending on current alert statuses
/area/proc/firedoors_update() as null
	if(fire || party || atmosalm)
		firedoors_close()
		arfgs_activate()
		if(fire)
			for(var/obj/machinery/light/L in lights_here())
				L.set_alert_fire()
		else if(atmosalm)
			for(var/obj/machinery/light/L in lights_here())
				L.set_alert_atmos()
	else
		firedoors_open()
		arfgs_deactivate()
		for(var/obj/machinery/light/L in lights_here())
			L.reset_alert()

// Close all firedoors in the area
/area/proc/firedoors_close() as null
	if(!firedoors_closed)
		set_firedoors_closed(TRUE)
		if(!all_doors)
			return
		for(var/obj/machinery/door/firedoor/E in all_doors)
			if(!E.blocked)
				if(E.operating)
					E.nextstate = FIREDOOR_CLOSED
				else if(!E.density)
					E.close()

// Open all firedoors in the area
/area/proc/firedoors_open() as null
	if(firedoors_closed)
		set_firedoors_closed(FALSE)
		if(!all_doors)
			return
		for(var/obj/machinery/door/firedoor/E in all_doors)
			if(!E.blocked)
				if(E.operating)
					E.nextstate = FIREDOOR_OPEN
				else if(E.density)
					E.open()

// atmospheric_field_generator (atm_ret_field.dm) was a ZAS-only machine.
// Without LINDA replacement these procs neutered; the area-level toggle still
// runs but with no machinery to drive. Re-implement against LINDA's air alarm
// system once that's wired.
/area/proc/arfgs_activate() as null
	arfgs_active = TRUE

/area/proc/arfgs_deactivate() as null
	arfgs_active = FALSE

/area/proc/fire_alert() as null
	if(!fire)
		set_fire(1)	//used for firedoor checks
		firedoors_update()

/area/proc/fire_reset() as null
	if (fire)
		set_fire(0)	//used for firedoor checks
		firedoors_update()

/area/proc/readyalert() as null
	if(!eject)
		set_eject(1)
	return

/area/proc/readyreset() as null
	if(eject)
		set_eject(0)
	return

/area/proc/partyalert() as null
	if (!( party ))
		set_party(1)
		firedoors_update()
	return

/area/proc/partyreset() as null
	if (party)
		set_party(0)
		firedoors_update()
	return

/area/draw(datum/look/look)
	..()
	look.state("") // in game an area shows nothing (its map sprite marks it in the editor) but an alarm
	if ((fire || eject || party) && (!requires_power||power_environ) && !istype(src, /area/space))//If it doesn't require power, can still activate this proc.
		if(fire && !eject && !party)
			look.state("") // Let lights take care of it
		/*else if(atmosalm && !fire && !eject && !party)
			look.state("bluenew")*/
		else if(!fire && eject && !party)
			look.state("red")
		else if(party && !fire && !eject)
			look.state("party")
		else
			look.state("blue-red")
	else
	//	new lighting behaviour with obj lights
		look.state("") // a blank state: state(null) would leave the map sprite ("unknown", the editor colours) showing in game
	look.overlay(look_cached_image("spoiler_obfuscation", 'icons/misc/static.dmi', null, null, PLANE_MESONS), when = flag_check(AREA_NO_SPOILERS))
	// Client lighting: an area outside dynamic lighting stays bright over the lighting plane's black base (client_lighting_screen.dm).
	look.overlay(client_glow_area_white(src))
	// The open sky shares one spread source per area. The visibility plane
	// clips it before bloom, just like a lit floor beside an opaque wall.
	if(client_glow_white_plane && istype(src, /area/space) && SSskybox.starlight_value() > 0)
		look.overlay(CACHED_FAST(client_glow_white_tiles, "[PLANE_CLIENT_SPREAD]"))
	look.overlay(client_visible_tile(), when = client_visible_shown) // the turfs this client sees, for the wall spread's cut (client_lighting_screen.dm)


/// An area's channel state flipped (its APC, or the area itself): the things watching the area's power re-check it.
ACTION(observer_apc, FIXED, notice = /datum/notice/observer_apc)

/// The one writer of the area's channel state (is each channel energized): its APC, an event that darkens the area, the area's own setup. The
/// vars are tracked: every machine's has_power reads them (generated deps), so a flip reaches the machines through that stat's on_change hook,
/// and `notify` publishes the area's own observer_apc notice. Returns TRUE when a channel flipped.
/area/proc/set_channels(equip_on as num, light_on as num, environ_on as num, notify = TRUE as num) as num
	var/flipped = FALSE
	draw_hop_batch_begin() // the draws that read the channels through the area hop: one walk of the area for all three
	if(set_power_equip(!!equip_on))
		flipped = TRUE
	if(set_power_light(!!light_on))
		flipped = TRUE
	if(set_power_environ(!!environ_on))
		flipped = TRUE
	draw_hop_batch_end()
	if(flipped && notify)
		PUBLISH(src, observer_apc)
	return flipped

/area/proc/powered(chan as num) as num		// return true if the area has power to given channel

	if(!requires_power)
		return 1
	if(always_unpowered)
		return 0
	switch(chan)
		if(EQUIP)
			return power_equip
		if(LIGHT)
			return power_light
		if(ENVIRON)
			return power_environ

	return 0

/// Whether one channel is energized, each reading only its own var (a machine's has_power depends on its channel alone).
/area/proc/equip_powered() as num
	if(!requires_power)
		return 1
	if(always_unpowered)
		return 0
	return power_equip

/area/proc/light_powered() as num
	if(!requires_power)
		return 1
	if(always_unpowered)
		return 0
	return power_light

/area/proc/environ_powered() as num
	if(!requires_power)
		return 1
	if(always_unpowered)
		return 0
	return power_environ

/// The machines standing in this area: the other end of their power_area relation. Each contributes its draw to the demand stats, and its
/// has_power reads this area's channels.
/area/var/list/power_machines //: list(/obj/machinery)

/// Every machine in the area re-reads its power now (power_change(): it acts only on a flip). Not the path of a channel change, which reaches
/// the machines through their has_power stat (its on_change hook); this is the area's first sync after the map load and a light switch's use
/// (a light's own power reads the switch).
/area/proc/power_change() as null
	for(var/obj/machinery/M as anything in power_machines)
		M.power_change()

/// Watts the area's machines ask of `chan` (the standing draw, the sum of their contributions) plus the one-off draws booked since the last
/// power step. `include_static` FALSE leaves the standing draw out.
/area/proc/usage(chan as num, include_static = TRUE as num) as num
	var/used = 0
	switch(chan)
		if(LIGHT)
			used += oneoff_light + (include_static ? demand(LIGHT) : 0)
		if(EQUIP)
			used += oneoff_equip + (include_static ? demand(EQUIP) : 0)
		if(ENVIRON)
			used += oneoff_environ + (include_static ? demand(ENVIRON) : 0)
		if(TOTAL)
			used += usage(LIGHT, include_static) + usage(EQUIP, include_static) + usage(ENVIRON, include_static)
	return used

/// The standing draw of the area's machines on `chan`: the area's demand stat, the sum of every machine's contribution.
/area/proc/demand(chan as num) as num
	switch(chan)
		if(LIGHT)
			return stat_value(src, STAT_DEMAND_LIGHT)
		if(EQUIP)
			return stat_value(src, STAT_DEMAND_EQUIP)
		if(ENVIRON)
			return stat_value(src, STAT_DEMAND_ENVIRON)
	return 0

// Helper for APCs; will generally be called every tick.
// Use this for a one-time power draw from the area, typically for non-machines.
/area/proc/use_power_oneoff(amount as num, chan as num) as num
	switch(chan)
		if(EQUIP)
			oneoff_equip += amount
		if(LIGHT)
			oneoff_light += amount
		if(ENVIRON)
			oneoff_environ += amount
	if(amount)
		power_loads_changed()
	return amount

/// The lights standing in the area (a copy; the fixtures are among the machines that name it as their power_area).
/area/proc/lights_here() as /list /*returns: list(/obj/machinery/light)*/
	var/list/found /*: list(/obj/machinery/light) */ = list()
	for(var/obj/machinery/light/L in power_machines)
		found += L
	return found

//////////////////////////////////////////////////////////////////

/area/Entered(atom/movable/AM, oldLoc)
	. = ..()
	if(enter_message && isliving(AM))
		to_chat(AM, enter_message)
	if(length(SSshuttles?.waiting_for_passengers))
		SSshuttles.area_entered(src, AM)

	var/mob/M = AM
	if(!ismob(M))
		return
	if(!M.ckey)
		// A mob with no player still records where it is: a body that kept naming the area it was made in held that
		// area after it was deleted (a generated station's dock), and read gravity from the wrong place.
		M.set_lastarea(src)
		return

	if(!isliving(M))
		M.set_lastarea(src)
		return

	var/mob/living/L = M
	if(!L.lastarea)
		L.set_lastarea(src)
	var/area/oldarea = L.lastarea
	if((oldarea.get_gravity() == 0) && (get_gravity() == 1) && (L.m_intent == I_RUN)) // Being ready when you change areas gives you a chance to avoid falling all together.
		thunk(L)
		L.update_floating( L.Check_Dense_Object() )

	L.set_lastarea(src)
	STATE_SET(L, mob_misc, lastareachange, world.time)
	play_ambience(L, initial = TRUE)
	if(flag_check(AREA_NO_SPOILERS))
		L.disable_spoiler_vision()
	check_phase_shift(M)

	// Update the area's color grading
	if(L.client && L.client.color != get_color_tint()) // Try to check if we should bother changing before doing blending
		L.update_client_color()

/area/proc/play_ambience(mob/living/L, initial = TRUE as num) as null
	if(!L?.client)
		return
	// Ambience goes down here -- make sure to list each area seperately for ease of adding things in later, thanks! Note: areas adjacent to each other should have the same sounds to prevent cutoff when possible.- LastyScratch
	var/volume_mod = L.get_preference_volume_channel(VOLUME_CHANNEL_AMBIENCE)

	// If we previously were in an area with force-played ambiance, stop it.
	if((L in REGISTRY_MEMBERS(REGISTRY_FORCED_AMBIANCE)) && initial)
		L << sound(null, channel = CHANNEL_AMBIENCE_FORCED)
		registry_leave(REGISTRY_FORCED_AMBIANCE, L)

	if(forced_ambience)
		if(L in REGISTRY_MEMBERS(REGISTRY_FORCED_AMBIANCE))
			return
		if(forced_ambience.len)
			registry_join(REGISTRY_FORCED_AMBIANCE, L)
			var/sound/chosen_ambiance = pick(forced_ambience)
			if(!istype(chosen_ambiance))
				chosen_ambiance = sound(chosen_ambiance, repeat = 1, wait = 0, volume = 25, channel = CHANNEL_AMBIENCE_FORCED)
			chosen_ambiance.volume *= volume_mod
			L << chosen_ambiance
		else
			L << sound(null, channel = CHANNEL_AMBIENCE_FORCED)
	else if(src.ambience && length(src.ambience))
		var/ambience_odds = 35
		if(prob(ambience_odds) && (COOLDOWN_FINISHED(L.client, ambience_cooldown)))
			var/sound = DEFAULTPICK(ambience, null)
			L << sound(sound, repeat = 0, wait = 0, volume = 50 * volume_mod, channel = CHANNEL_AMBIENCE)
			COOLDOWN_START(L.client, ambience_cooldown, 1 MINUTE)

/area/proc/gravitychange(gravitystate = 0 as num) as null
	src.has_gravity = gravitystate

	for(var/mob/M in area_contents_of_type(src, /mob))
		if(get_gravity())
			thunk(M)
		M.update_floating( M.Check_Dense_Object() )
		M.update_gravity(get_gravity())
		PUBLISH_CHANGE(M, MOB_KEY_GROUND)

/area/proc/thunk(mob /*: /mob */) as null
	if(istype(get_turf(mob), /turf/space)) // Can't fall onto nothing.
		return

	if(ishuman(mob))
		var/mob/living/carbon/human/H = mob
		if(H?.buckled_to())
			return // Being buckled to something solid keeps you in place.
		if(istype(H.get_equipped_item(SLOT_ID_SHOES), /obj/item/clothing/shoes/magboots) && (worn_of(H.get_equipped_item(SLOT_ID_SHOES)).flags & NOSLIP))
			return
		if(H.is_incorporeal()) // Phaseshifted beings should not be affected by gravity
			return
		if(H.species.can_zero_g_move || H.species.can_space_freemove)
			return

		if(H.m_intent == I_RUN)
			H.status_adjust(STAT_STUNNED, 1) // No longer a supermassive long stun.
// H.AdjustWeakened(6) // No longer weakens.
		else
			H.status_adjust(STAT_STUNNED, 1) // No longer a supermassive long stun.
// H.AdjustWeakened(3) // No longer weakens.
		to_chat(mob, span_notice("The sudden appearance of gravity makes you fall to the floor!"))
		if(has_trait(H, TRAIT_UNLUCKY) && prob(50) && H.get_bodypart_name(BP_HEAD))
			act_message(H, null, MSG_SELF(span_warning("You smash your head into the ground as gravity appears!")), \
				MSG_OTHERS(span_warning("%U% falls to the ground from the sudden appearance of gravity, smashing %THEIR% head against the ground!")))
			H.injure(INJURY_BLUNT, 14, BP_HEAD, src)
			play_sfx(H, SFX_EFFECTS_TABLEHEADSMASH)
		play_sfx(mob, SFX_BODYFALL)

/area/proc/prison_break(break_lights = TRUE as num, open_doors = TRUE as num, open_blast_doors = FALSE as num) as null //set blast doors to FALSE
	var/obj/machinery/power/apc/theAPC = get_apc()
	if(theAPC && theAPC.operating)
		if(break_lights)
			for(var/obj/machinery/power/apc/temp_apc in area_contents_of_type(src, /obj/machinery/power/apc))
				temp_apc.overload_lighting(70)
		if(open_doors)
			for(var/obj/machinery/door/airlock/temp_airlock in area_contents_of_type(src, /obj/machinery/door/airlock))
				temp_airlock.prison_open()
			for(var/obj/machinery/door/window/temp_windoor in area_contents_of_type(src, /obj/machinery/door/window))
				temp_windoor.open()
		if(open_blast_doors)
			for(var/obj/machinery/door/blast/temp_blast in area_contents_of_type(src, /obj/machinery/door/blast))
				temp_blast.open()

/area/get_gravity()
	return has_gravity

/area/space/get_gravity()
	return 0

/proc/get_gravity(atom/AT, turf/T) as num
	if(!T)
		T = get_turf(AT)
	var/area/A = get_area(T)
	if(A && A.get_gravity())
		return 1
	return 0

/area/proc/shuttle_arrived() as num
	return TRUE

/area/proc/shuttle_departed() as num
	return TRUE

/area/AllowDrop()
	CRASH("Bad op: area/AllowDrop() called")

/area/drop_location()
	CRASH("Bad op: area/drop_location() called")

/*Adding a wizard area teleport list because motherfucking lag -- Urist*/
/*I am far too lazy to make it a proper list of areas so I'll just make it run the usual telepot routine at the start of the game*/
GLOBAL_LIST_EMPTY(teleportlocs) //: list(text = /area)

GLOBAL_LIST_EMPTY(ghostteleportlocs) //: list(text = /area)

/area/proc/get_name() as text
	if(flag_check(AREA_SECRET_NAME))
		return "Unknown Area"
	return name

/area/proc/set_flags(value as num) as num
	if(TRACKED_UNCHANGED(flags, value))
		return FALSE
	flags = value
	tracked_changed(src, nameof(flags))
	return TRUE
SETTER(/area, flags)

/area/proc/flag_check(flag as num, match_all = FALSE as num) as num
	if(match_all)
		return (flags & flag) == flag
	return flags & flag

/area/proc/check_phase_shift(mob/living/ourmob) as null
	if(!flag_check(AREA_BLOCK_PHASE_SHIFT) || !ourmob.is_incorporeal())
		return
	if(!isliving(ourmob))
		return
	if(check_rights_for(ourmob.client, R_HOLDER)) //If we're an admin, we don't get affected by phase blockers.
		return
	var/datum/shadekin/SK = ourmob.get_shadekin_state()
	if(SK && SK.in_phase)
		SK.attack_dephase(ourmob.loc, src)

/area/proc/isAlwaysIndoors() as num
	return FALSE

/area/shuttle/isAlwaysIndoors()
	return TRUE

/area/turbolift/isAlwaysIndoors()
	return TRUE

/// Gets a hex color value for blending with a player's client.color. Allows for primitive color grading per area.
/area/proc/get_color_tint() /*returns: text|list(num)*/
	SHOULD_CALL_PARENT(TRUE)
	return color_grading


// === merged from areas_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/area
	var/enter_message //: text|null
	var/exit_message //: text|null
	var/ceiling_type //: path|null

	// Size of the area in open turfs, only calculated for indoors areas.
	var/areasize = 0 as num

	var/no_comms = FALSE as num	//When true, blocks radios from working in the area

/area/Exited(atom/movable/AM, newLoc /*: /atom */)
	. = ..()
	if(exit_message && isliving(AM))
		to_chat(AM, exit_message)

/// The open turfs above an area with a ceiling_type become that ceiling (a setup() hook, once its init chain has returned).
/area/proc/apply_ceiling() as null
	if(!ceiling_type)
		return
	for(var/turf/T in contents)
		if(T.is_outdoors() >= 0)
			continue
		if(HasAbove(T.z))
			var/turf/TA = GetAbove(T)
			if(isopenspace(TA))
				TA.ChangeTurf(ceiling_type, TRUE, TRUE, TRUE)

/**
 * Setup an area (with the given name)
 *
 * Sets the area name, sets all status var's to false and adds the area to the sorted area list
 * //NOTE: Virgo does not have a sorted area list.
 */
/area/proc/setup(a_name as text) as null
	name = a_name
	set_channels(FALSE, FALSE, FALSE, notify = FALSE)
	set_always_unpowered(FALSE)
	update_areasize()

/area/proc/update_areasize() as num
	if(outdoors)
		return FALSE
	areasize = 0
	for(var/turf/simulated/floor/T in contents)
		areasize++

/proc/rename_area(a /*: /atom */, new_name as text) as num
	var/area/A = get_area(a)
	var/prevname = "[A.name]"
	set_area_machinery(A, new_name, prevname)
	A.name = new_name
	A.update_areasize()
	return TRUE

/area/proc/power_check() as null
	if(!requires_power || !apc)
		set_channels(FALSE, FALSE, FALSE, notify = FALSE)
	power_change()		// all machines set to current power level, also updates lighting icon

/// The area's APC is the other end of the APC's `area` link (links() in the APC's CAPABILITIES): rel_set() on either end writes both, and a
/// dying APC lets go. The APC also feeds the area's lights_nightshift and lights_emergency_off (its contributes_to entries).
/// A new APC (or none) serves the area: its Rust node takes the area's static loads.
CAPABILITIES(/area)
	setup(PROC_REF(apply_ceiling))
	setup(PROC_REF(set_ambient_luminosity))
	after_init(0, then(PROC_REF(area_after_init)))
	ref_one(nameof(main_air_alarm), /obj/machinery/alarm)
	on_change(nameof(apc), ANY, then(PROC_REF(apc_changed)))
	on_change(STAT_DEMAND_EQUIP, ANY, then(PROC_REF(demand_changed)))
	on_change(STAT_DEMAND_LIGHT, ANY, then(PROC_REF(demand_changed)))
	on_change(STAT_DEMAND_ENVIRON, ANY, then(PROC_REF(demand_changed)))
	ref_many(nameof(valid_spawn_turfs))
	ref_one(nameof(media_source))
	owns_many(nameof(air_vent_info), /datum/air_device_status)
	owns_many(nameof(air_scrub_info), /datum/air_device_status)

/area/proc/apc_changed(datum/act/A) as null
	power_loads_changed()

/// What the area's machines ask of a channel changed: its APC takes the new load at the next power step.
/area/proc/demand_changed(datum/act/A) as null
	power_loads_changed()

/hook/startup/proc/setupTeleportLocs() as num
	for(var/area/AR in world)
		if(istype(AR, /area/shuttle) || istype(AR, /area/syndicate_station) || istype(AR, /area/wizard_station)) continue
		if(GLOB.teleportlocs.Find(AR.name)) continue
		var/turf/picked = pick(get_area_turfs(AR.type))
		if (picked.z in using_map.station_levels)
			LAZYADD(GLOB.teleportlocs, AR.name)
			GLOB.teleportlocs[AR.name] = AR

	GLOB.teleportlocs = sortAssoc(GLOB.teleportlocs)

	return 1

/hook/startup/proc/setupGhostTeleportLocs() as num
	for(var/area/AR in world)
		if(GLOB.ghostteleportlocs.Find(AR.name)) continue
		if(istype(AR, /area/aisat) || istype(AR, /area/derelict) || istype(AR, /area/tdome) || istype(AR, /area/shuttle/specops/centcom))
			LAZYADD(GLOB.ghostteleportlocs, AR.name)
			GLOB.ghostteleportlocs[AR.name] = AR
		var/turf/picked = pick(get_area_turfs(AR.type))
		if (picked.z in using_map.player_levels)
			LAZYADD(GLOB.ghostteleportlocs, AR.name)
			GLOB.ghostteleportlocs[AR.name] = AR

	GLOB.ghostteleportlocs = sortAssoc(GLOB.ghostteleportlocs)

	return 1
