#define SHOULD_DISABLE_FOOTSTEPS(source)

///Footstep behaviour (was /datum/element/footstep). Plays footsteps at the mob's location
///when it is appropriate. A capability the mob's own Moved() calls directly (handle_footstep(), a granted check, no
///moved notice allocated per step); the per-mob settings and step counter live on the mob. L.enable_footsteps() grants it.
CAPABILITY_TYPE(footstep, CAP_FOOTSTEP, /datum/capability/footstep, key = NONE)
/datum/capability/footstep

/datum/capability/footstep/entries()
	return list()

/mob/living/proc/enable_footsteps(type = FOOTSTEP_MOB_BAREFOOT as text, volume = 0.1 as num, e_range = -8 as num, vary = FALSE as num) as null
	set_footstep_type(type)
	set_footstep_volume(volume)
	set_footstep_e_range(e_range)
	STATE_SET(src, footfall, footstep_vary, vary)
	grant(src, /datum/capability/footstep, src)

/mob/living/proc/disable_footsteps() as null
	revoke(src, /datum/capability/footstep, src)

/// Steps a mob took where an observer could hear them (the footstep capability's trace: counted, whether or not a sound played).
GLOBAL_VAR_INIT(footsteps_audible, 0) //: num|null

/// Steps taken in a chunk no observer holds (no client's view window or its ring reaches it) make no sound anyone could hear, so they are not counted or
/// prepared at all: the step counter, the turf sound lookup and the playsound are work for a listener. The count restarts when an observer arrives.
/datum/capability/footstep/proc/footstep_moved(mob/living/source) as null
	var/turf/where = source.loc
	if(isturf(where) && !gaze_covers(where))
		return
	GLOB.footsteps_audible++
	if(ishuman(source))
		play_humanstep(source)
	else
		play_simplestep(source)

/datum/capability/footstep/proc/check_footstep_type(footstep_type as text) as /list /*returns: list(text = list(/file))*/
	var/footstep_ret
	switch(footstep_type)
		if(FOOTSTEP_MOB_TESHARI)
			footstep_ret = GLOB.lightclawfootstep
		if(FOOTSTEP_MOB_CLAW)
			footstep_ret = GLOB.clawfootstep
		if(FOOTSTEP_MOB_HEAVY)
			footstep_ret = GLOB.heavyfootstep
		if(FOOTSTEP_MOB_SHOE)
			footstep_ret = GLOB.footstep
		if(FOOTSTEP_MOB_SLIME)
			footstep_ret = GLOB.slimefootstep
		if(FOOTSTEP_MOB_SLITHER)
			footstep_ret = GLOB.slitherfootstep
		if(FOOTSTEP_MOB_HEAVY_ALT)
			footstep_ret = GLOB.heavyaltfootstep
		if(FOOTSTEP_MOB_MECHY)
			footstep_ret = GLOB.mechfootstep
		else
			footstep_ret = GLOB.barefootstep
	return footstep_ret

///Prepares a footstep for living mobs. Determines if it should get played. Returns the turf it should get played on. Note that it is always a /turf/simulated
/datum/capability/footstep/proc/prepare_step(mob/living/source) as /list /*returns: list(text = num|text)*/
	var/volume = footstep_of(source).footstep_volume
	var/sound_vary = STATE_GET(source, footfall, footstep_vary)
	var/turf/base_turf = get_turf(source)
	if(!istype(base_turf, /turf/simulated))
		return
	var/turf/simulated/turf = base_turf

	if(source.is_incorporeal())
		return

	if(source?.buckled_to() || source.throwing || source.movement_type & (STATE_GET(source, vent_crawl, is_ventcrawling) | source.flying))
		return

	if(source.lying) //play crawling sound if we're lying
		if(turf.footstep)
			play_sfx(turf, SFX_EFFECTS_FOOTSTEP_CRAWL1, volume = 15 * volume, vary = sound_vary)
		return

	if(iscarbon(source))
		var/mob/living/carbon/carbon_source = source
		if(!carbon_source.get_organ(BP_L_LEG) && !carbon_source.get_organ(BP_R_LEG))
			return
		if(carbon_source.m_intent == I_WALK)
			return// stealth
	// Every second step sounds, from where the mob stands (a cardinal step flips the parity of x + y): the old counter was a write to the mob's footfall state on
	// every audible step, which published a change of the state and of the mob's footfall key (0.3-0.6 ms a step, and a draw mark of the mob each time).
	var/parity = source.x + source.y
	if(parity % 2)
		return

	if(parity % 6 && !get_gravity(source)) // don't need to step as often when you hop around
		return

	. = list(
		FOOTSTEP_MOB_SHOE = turf.footstep,
		FOOTSTEP_MOB_BAREFOOT = turf.barefootstep,
		FOOTSTEP_MOB_HEAVY = turf.heavyfootstep,
		FOOTSTEP_MOB_CLAW = turf.clawfootstep,
		STEP_SOUND_PRIORITY = STEP_SOUND_NO_PRIORITY
		)

	//The turf has no footstep sound (e.g. open space)
	if(isnull(turf.footstep))
		return null
	return .

/datum/capability/footstep/proc/play_simplestep(mob/living/source) as null
	var/volume = footstep_of(source).footstep_volume
	var/e_range = footstep_of(source).footstep_e_range
	var/sound_vary = STATE_GET(source, footfall, footstep_vary)
	var/footstep_type = footstep_of(source).footstep_type
	var/footstep_sounds = check_footstep_type(footstep_type)

	var/volume_multiplier = 0.3

	if(!isturf(source.loc))
		return

	var/list/prepared_steps /*: list(text = num|text) */ = prepare_step(source)
	if(isnull(prepared_steps))
		return

	if(isfile(footstep_sounds) || istext(footstep_sounds))
		playsound(source.loc, footstep_sounds, volume * volume_multiplier, falloff = 1, vary = sound_vary)
		return

	var/turf_footstep = prepared_steps[footstep_type]
	if(isnull(turf_footstep) || !footstep_sounds[turf_footstep])
		return
	playsound(source.loc, pick(footstep_sounds[turf_footstep][1]), footstep_sounds[turf_footstep][2] * volume, TRUE, footstep_sounds[turf_footstep][3] + e_range, falloff = 1, vary = sound_vary)

/datum/capability/footstep/proc/play_humanstep(mob/living/carbon/human/source) as null
	var/volume = footstep_of(source).footstep_volume
	var/e_range = footstep_of(source).footstep_e_range
	var/sound_vary = STATE_GET(source, footfall, footstep_vary)

	var/volume_multiplier = 0.3
	var/range_adjustment = 0

	var/list/prepared_steps /*: list(text = num|text) */ = prepare_step(source)
	if(isnull(prepared_steps))
		return

	if (source.client?.prefs?.read_preference(/datum/preference/toggle/human/ignore_shoes))
		play_barefoot_sound(source, prepared_steps, volume_multiplier, range_adjustment)
		return

	//cache for sanic speed (lists are references anyways)
	var/footstep_sounds = GLOB.footstep

	if ( istype(source.get_equipped_item(SLOT_ID_SHOES), /obj/item/clothing/shoes) || ( source.get_equipped_item(SLOT_ID_SUIT) && (worn_of(source.get_equipped_item(SLOT_ID_SUIT)).covers & FEET) ) )
		// we are wearing shoes

		var/obj/item/clothing/shoes/feet = source.get_equipped_item(SLOT_ID_SHOES)
		if(istype(feet) && feet.blocks_footsteps)
			var/shoestep_type = prepared_steps[FOOTSTEP_MOB_SHOE]
			if(!isnull(shoestep_type) && footstep_sounds[shoestep_type]) // shoestep type can be null
				playsound(source.loc, pick(footstep_sounds[shoestep_type][1]),
					footstep_sounds[shoestep_type][2] * volume * volume_multiplier,
					TRUE,
					footstep_sounds[shoestep_type][3] + e_range + range_adjustment, falloff = 1, vary = sound_vary)
				return

	// we are barefoot
	play_barefoot_sound(source, prepared_steps, volume_multiplier, range_adjustment)

/datum/capability/footstep/proc/play_barefoot_sound(mob/living/carbon/human/source, list/prepared_steps, volume_multiplier as num, range_adjustment as num) as null
	var/volume = footstep_of(source).footstep_volume
	var/e_range = footstep_of(source).footstep_e_range
	var/sound_vary = STATE_GET(source, footfall, footstep_vary)

	if(source.species.special_step_sounds)
		playsound(source.loc, pick(source.species.special_step_sounds), volume, TRUE, falloff = 1, vary = sound_vary)
		return

	var/barefoot_type = prepared_steps[FOOTSTEP_MOB_BAREFOOT]
	var/bare_footstep_sounds
	if(footstep_of(source).custom_footstep != FOOTSTEP_MOB_HUMAN)
		bare_footstep_sounds = check_footstep_type(footstep_of(source).custom_footstep)
	else
		bare_footstep_sounds = GLOB.barefootstep

	if(!isnull(barefoot_type) && bare_footstep_sounds[barefoot_type]) // barefoot_type can be null
		playsound(source.loc, pick(bare_footstep_sounds[barefoot_type][1]),
			bare_footstep_sounds[barefoot_type][2] * volume * volume_multiplier,
			TRUE,
			bare_footstep_sounds[barefoot_type][3] + e_range + range_adjustment, falloff = 1, vary = sound_vary)

#undef SHOULD_DISABLE_FOOTSTEPS
