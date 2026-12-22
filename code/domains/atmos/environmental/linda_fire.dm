/// A band is 2% of the temperature: the look's colour, light and overlays are a function of the band.
#define HOTSPOT_TEMPERATURE_BAND(T) round(log(1.02, max(T, 1)))
/// The band of FIRE_MINIMUM_TEMPERATURE_TO_EXIST (373.15 K), the temperature a hotspot starts at.
#define HOTSPOT_BAND_AT_IGNITION 299
#define HOTSPOT_BAND_TEMPERATURE(BAND) (1.02 ** (BAND))

/// Returns reactions which will contribute to a hotspot's size.
/proc/init_hotspot_reactions() as /list /*returns: list(path)*/
	var/list/fire_reactions /*: list(path) */ = list()
	for(var/datum/xform/rule as anything in xform_rules_in(MEDIUM_GAS, REGIME_GAS))
		if(rule.expands_hotspot)
			fire_reactions += rule.rule_type

	return fire_reactions

/turf/proc/hotspot_expose(exposed_temperature as num, exposed_volume as num, soh = 0 as num) as null
	return

/**
 * Handles the creation of hotspots and initial activation of turfs.
 * Setting the conditions for the reaction to actually happen for gasmixtures
 * is handled by the hotspot itself, specifically perform_exposure().
 */
/turf/open/hotspot_expose(exposed_temperature as num, exposed_volume as num, soh as num)
	if(exposed_temperature < TCMB)
		exposed_temperature = TCMB
		CRASH("[src].hotspot_expose() called with exposed_temperature < [TCMB]")
	// honor flame-retardant protection (set by firefoam, extinguishers,
	// fire-resistant tile coatings). Protection lasts FIRE_PROTECTION_DURATION
	// after apply_fire_protection() was called.
	if(fire_protection && (ELAPSED(src, fire_protection, CLOCK_WORLD) < FIRE_PROTECTION_DURATION))
		return
	// Flammable chem vapour on the tile (code/domains/world_model/reagents/vapour.dm) burns when a flame is hot enough, whatever else the air holds.
	chem_vapour_ignite_at(src, exposed_temperature)
	//If the air doesn't exist we just return false
	if(!turf_air())
		return

	var/oxy = turf_air().get_moles(/datum/gas/oxygen)
	if (oxy < 0.5)
		return
	var/plas = turf_air().get_moles(/datum/gas/plasma)
	var/trit = turf_air().get_moles(/datum/gas/tritium)
	var/h2 = turf_air().get_moles(/datum/gas/hydrogen)
	var/freon = turf_air().get_moles(/datum/gas/freon)
	if(active_hotspot)
		if(soh)
			if(plas > 0.5 || trit > 0.5 || h2 > 0.5)
				if(active_hotspot.temperature < exposed_temperature)
					active_hotspot.fire_temperature_to(exposed_temperature)
				if(active_hotspot.volume < exposed_volume)
					active_hotspot.volume = exposed_volume
			else if(freon > 0.5)
				if(active_hotspot.temperature > exposed_temperature)
					active_hotspot.fire_temperature_to(exposed_temperature)
				if(active_hotspot.volume < exposed_volume)
					active_hotspot.volume = exposed_volume
		return

	if(((exposed_temperature > PLASMA_MINIMUM_BURN_TEMPERATURE) && (plas > 0.5 || trit > 0.5 || h2 > 0.5)) || \
		((exposed_temperature < FREON_MAXIMUM_BURN_TEMPERATURE) && (freon > 0.5)))

		new /obj/effect/hotspot(src, exposed_volume * 25, exposed_temperature)
		SSair.add_to_active(src)

/**
 * Hotspot objects interfaces with the temperature of turf gasmixtures while also providing visual effects.
 * One important thing to note about hotspots are that they can roughly be divided into two categories based on the bypassing variable.
 */
/obj/effect/hotspot
	anchored = TRUE
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	icon = 'icons/effects/fire.dmi'
	icon_state = "light"
	layer = GASFIRE_LAYER
	plane = ABOVE_GAME_PLANE
	blend_mode = BLEND_ADD

	/// base sprite used for our icon states when smoothing
	/// BAAAASICALY the same as icon_state but is helpful to avoid duplicated work
	var/fire_stage = "" as text
	/**
	 * Volume is the representation of how big and healthy a fire is.
	 * Hotspot volume will be divided by turf volume to get the ratio for temperature setting on non bypassing mode.
	 * Also some visual stuffs for fainter fires.
	 */
	var/volume = 125 as num
	/// Temperature handles the initial ignition and the colouring.
	var/temperature = FIRE_MINIMUM_TEMPERATURE_TO_EXIST as num
	/// The temperature band the fire is drawn at (HOTSPOT_TEMPERATURE_BAND): changes only when the temperature moves a band.
	var/heat_band = HOTSPOT_BAND_AT_IGNITION as num
	/// Whether the hotspot is new or not. Used for bypass logic.
	var/just_spawned = TRUE as num
	/// Whether the hotspot becomes passive and follows the gasmix temp instead of changing it.
	var/bypassing = FALSE as num
	///Are we burning freon?
	var/cold_fire = FALSE as num
	///the group of hotspots we are a part of
	var/datum/hot_group/our_hot_group

CAPABILITIES(/obj/effect/hotspot)
	configure(atom_rules(light_system = OVERLAY_LIGHT))
	setup(PROC_REF(ignite_hotspot))
	configure(light_glow(range = LIGHT_RANGE_FIRE, power = 1, color = LIGHT_COLOR_FIRE))
	// A hotspot burns as kernel work instead of SSair's hotspot pass: one step every SSair tick (the cadence the pass had) for as long as it
	// exists, in the game and post-game run levels. It never idles -- a hotspot that has nothing left to burn deletes itself.
	every(0.5 SECONDS, then(PROC_REF(burn_tick)), when_proc = PROC_REF(burn_ready), lane = LANE_SIMULATION)
	links(/obj/effect/hotspot::our_hot_group, /datum/hot_group::spot_list, b_many = TRUE)
	param(nameof(starting_volume), pos = 1)
	param(nameof(starting_temperature), pos = 2, apply = PROC_REF(start_at))

/// The fire's starting volume and temperature (its constructor params).
/// Every live hotspot (counts, the admin panel): a registry, so a deleted fire leaves it on its own.
REGISTRY_MEMBERSHIP(/obj/effect/hotspot, REGISTRY_HOTSPOTS)

/// Writes the fire's temperature and moves its draw band when the temperature crosses one.
/obj/effect/hotspot/proc/fire_temperature_to(value as num) as null
	temperature = value
	set_heat_band(HOTSPOT_TEMPERATURE_BAND(value))

/// Applied at init from its constructor param (param(apply =)): the fire starts at this temperature, cold below the freon burn limit.
/obj/effect/hotspot/proc/start_at(value as num) as null
	fire_temperature_to(value)
	if(value <= FREON_MAXIMUM_BURN_TEMPERATURE)
		set_cold_fire(TRUE)

/obj/effect/hotspot/var/starting_volume as num|null
/obj/effect/hotspot/var/starting_temperature //: num|null

/// The declared ignition job preserves group merge, exposure and facing as one ordered operation.
/obj/effect/hotspot/proc/ignite_hotspot() as null
	if(!isnull(starting_volume))
		volume = starting_volume

	var/turf/open/our_turf = loc
	//on creation we check adjacent turfs for hot spot to start grouping, if surrounding do not have hot spots we create our own
	for(var/turf/open/to_check in vg_atmos_adjacent_turfs(our_turf))
		if(!to_check.active_hotspot)
			continue
		var/obj/effect/hotspot/enemy_spot = to_check.active_hotspot
		// Safeguard to prevent infectious init runtimes for hotspots if we somehow end up with a hotspot without a group
		if(!enemy_spot.our_hot_group)
			continue
		if(!our_hot_group)
			enemy_spot.our_hot_group.add_to_group(src)
		else if(our_hot_group != enemy_spot.our_hot_group) //if we belongs to a hot group from prior loop and we encounter another hot spot with a group then we merge
			our_hot_group.merge_hot_groups(enemy_spot.our_hot_group)

	if(QDELETED(our_hot_group))//if after loop through all the adjacents turfs and we havent belong to a group yet, make our own
		rel_set(src, nameof(our_hot_group), new /datum/hot_group)
		our_hot_group.add_to_group(src)

	// If our hotspot gets created on a turf with existing hotspots on it that just got spawned, abort
	if(!perform_exposure())
		if (QDELETED(src))
			return
		spent(src)
		return

	if(QDELETED(src)) // It is actually possible for this hotspot to become qdeleted in perform_exposure() if another hotspot gets created (for example in fire_act() of fuel pools)
		return // In this case, we want to just leave and let the new hotspot take over.

	setDir(pick(GLOB.cardinal))
	air_update_turf(FALSE, FALSE)

	// fire_puff.ogg is a /tg/ asset FLUFF doesn't ship. Sound disabled until vendored.
	if(COOLDOWN_FINISHED(our_turf, fire_puff_cooldown))
		COOLDOWN_START(our_turf, fire_puff_cooldown, 5 SECONDS)

/**
 * Perform interactions between the hotspot and the gasmixture.
 *
 * For the first tick, hotspots will take a sample of the air in the turf,
 * set the temperature equal to a certain amount, and then reacts it.
 * In some implementations the ratio comes out to around 1, so all of the air in the turf.
 *
 * Afterwards if the reaction is big enough it mostly just tags along the fire,
 * copying the temperature and handling the colouring.
 * If the reaction is too small it will perform like the first tick.
 *
 * Also heats the tile's contents through their heat nodes (heat_tile()).
 * Returns TRUE if exposed successfully, and FALSE if the hotspot should delete itself
 */
/obj/effect/hotspot/proc/perform_exposure() as num
	var/turf/open/location = loc
	var/datum/gas_mixture/reference
	var/datum/gas_mixture/affected // the sample taken in active mode
	if(!istype(location) || !location.turf_air())
		return FALSE

	if(location.active_hotspot && location.active_hotspot != src)
		// If we're attempting to spawn on a turf which *just* had a hotspot spawned on it, abort and kill ourselves
		if(location.active_hotspot.just_spawned)
			return FALSE
		// When we are spawned from a deletion signal from our previous hotspot, this can happen
		if(!QDELETED(location.active_hotspot))
			own_clear(location, nameof(location.active_hotspot), OWN_DELETE)
	rel_set(location, nameof(location.active_hotspot), src) // the turf owns its fire (deleted with it); the one it replaces was destroyed above

	bypassing = !just_spawned && (volume > CELL_VOLUME*0.95)

	//Passive mode
	if(bypassing || cold_fire)
		reference = location.turf_air() // Our color and volume will depend on the turf's gasmix
	//Active mode
	else
		affected = location.turf_air().remove_ratio(volume/location.turf_air().return_volume())
		if(affected) //in case volume is 0
			reference = affected // Our color and volume will depend on this small sparked gasmix
			heat_set(affected, temperature, HEAT_SOURCE_FIRE)
			affected.react(src)
			location.assume_air(affected)

	if(reference)
		volume = 0
		var/list/cached_results /*: list(path = num) */ = reference.reaction_results
		if(cached_results) // Lazy: null until a reaction fires on the mixture.
			for (var/reaction in SSair.hotspot_reactions)
				volume += num_or_null(cached_results[reaction]) * FIRE_GROWTH_RATE
		fire_temperature_to(reference.return_temperature())
	if(affected)
		spent(affected) // its gas went back into the turf (assume_air() merges, it does not keep the giver): the sample's arena slot is free again

	// Handles the burning of atoms.
	if(cold_fire)
		return TRUE

	// Objects on the tile are heated through their heat nodes (H3).
	heat_tile(location)
	return TRUE

/// Mathematics to be used for color calculation.
/obj/effect/hotspot/proc/gauss_lerp(x as num, x1 as num, x2 as num) as num
	var/b = (x1 + x2) * 0.5
	var/c = (x2 - x1) / 6
	return NUM_E ** -((x - b) ** 2 / (2 * c) ** 2)

/// The fire's colour, light and overlays follow its temperature and whether it burns cold.
/obj/effect/hotspot/draw(datum/look/look)
	..()
	var/shown_temperature = HOTSPOT_BAND_TEMPERATURE(heat_band) // the draw follows the temperature band, so it is redrawn when the fire moves a band, not on every degree
	var/heat_r = heat2colour_r(shown_temperature)
	var/heat_g = heat2colour_g(shown_temperature)
	var/heat_b = heat2colour_b(shown_temperature)
	var/heat_a = 255
	var/greyscale_fire = 1 //This determines how greyscaled the fire is.

	if(cold_fire)
		heat_r = 0
		heat_g = LERP(255, shown_temperature, 1.2)
		heat_b = LERP(255, shown_temperature, 0.9)
		heat_a = 100
	else if(shown_temperature < 5000) //This is where fire is very orange, we turn it into the normal fire texture here.
		var/normal_amt = gauss_lerp(shown_temperature, 1000, 3000)
		heat_r = LERP(heat_r,255,normal_amt)
		heat_g = LERP(heat_g,255,normal_amt)
		heat_b = LERP(heat_b,255,normal_amt)
		heat_a -= gauss_lerp(shown_temperature, -5000, 5000) * 128
		greyscale_fire -= normal_amt
	if(shown_temperature > 40000) //Past this shown_temperature the fire will gradually turn a bright purple
		var/purple_amt = shown_temperature < LERP(40000,200000,0.5) ? gauss_lerp(shown_temperature, 40000, 200000) : 1
		heat_r = LERP(heat_r,255,purple_amt)
	if(shown_temperature > 200000 && shown_temperature < 500000) //Somewhere at this shown_temperature nitryl happens.
		var/sparkle_amt = gauss_lerp(shown_temperature, 200000, 500000)
		look.overlay(look_overlay_image('icons/effects/effects.dmi', "shieldsparkles", alpha = sparkle_amt * 255, blend_mode = BLEND_ADD))
	if(shown_temperature > 400000 && shown_temperature < 1500000) //Lightning because very anime.
		look.overlay(look_overlay_image('icons/effects/fire.dmi', "overcharged", blend_mode = BLEND_ADD))
	if(shown_temperature > 4500000) //This is where noblium happens. Some fusion-y effects.
		var/fusion_amt = shown_temperature < LERP(4500000,12000000,0.5) ? gauss_lerp(shown_temperature, 4500000, 12000000) : 1
		// 'icons/effects/atmospherics.dmi' is a /tg/ asset FLUFF doesn't ship.
		// Reuse the existing fire.dmi as a substitute; less "fusion-y" looking but
		// the hotspot still renders. Replace when the /tg/ asset is vendored.
		heat_r = LERP(heat_r,150,fusion_amt)
		heat_g = LERP(heat_g,150,fusion_amt)
		heat_b = LERP(heat_b,150,fusion_amt)
		look.overlay(look_overlay_image('icons/effects/fire.dmi', "light", alpha = fusion_amt * 255, blend_mode = BLEND_ADD))
		look.overlay(look_overlay_image('icons/hud/screen_gen.dmi', "druggy", alpha = fusion_amt * 255, blend_mode = BLEND_ADD, appearance_flags = RESET_COLOR))

	look.glow(LIGHT_RANGE_FIRE, 1, rgb(LERP(250, heat_r, greyscale_fire), LERP(160, heat_g, greyscale_fire), LERP(25, heat_b, greyscale_fire)))

	heat_r /= 255
	heat_g /= 255
	heat_b /= 255

	look.set_color(list(LERP(0.3, 1, 1-greyscale_fire) * heat_r,0.3 * heat_g * greyscale_fire,0.3 * heat_b * greyscale_fire, 0.59 * heat_r * greyscale_fire,LERP(0.59, 1, 1-greyscale_fire) * heat_g,0.59 * heat_b * greyscale_fire, 0.11 * heat_r * greyscale_fire,0.11 * heat_g * greyscale_fire,LERP(0.11, 1, 1-greyscale_fire) * heat_b, 0,0,0))
	look.set_alpha(heat_a)

/// Reads a gas's moles from the batched `readings` record (read_gas_mixtures).
#define INSUFFICIENT(gas_id) (readings[GAS_READ_MOLES(gas_id)] < 0.5)

/**
 * One burn step, run by the kernel (burn_tick(), below) every SSair tick while it exists.
 * Handles the calling of perform_exposure() which handles the bulk of temperature processing.
 * Heating the tile's contents is also done by perform_exposure().
 * Also handles the dying and qdeletion of the hotspot and hotspot creations on adjacent cardinal turfs.
 * And some visual stuffs too! Colors and fainter icons for specific conditions.
 */
/obj/effect/hotspot/proc/burn_step() as num
	if(just_spawned)
		just_spawned = FALSE
		return

	var/turf/open/location = loc
	if(!istype(location))
		destroyed(src)
		return

	// Excited groups live in the Rust arena now; there's no DM group to poke a
	// cooldown reset on. Re-registering the burning turf keeps auxmos processing it.
	SSair.add_to_active(location)

	set_cold_fire(FALSE)
	if(temperature <= FREON_MAXIMUM_BURN_TEMPERATURE)
		set_cold_fire(TRUE)

	if((temperature < FIRE_MINIMUM_TEMPERATURE_TO_EXIST && !cold_fire) || (volume <= 1))
		destroyed(src)
		return

	//Not enough / nothing to burn. One batched read covers every fuel and oxidiser check.
	if(!location.turf_air())
		destroyed(src)
		return
	var/list/readings = read_gas_mixtures(list(location.turf_air()))
	if((INSUFFICIENT(GAS_ID_PLASMA) && INSUFFICIENT(GAS_ID_TRITIUM) && INSUFFICIENT(GAS_ID_HYDROGEN) && INSUFFICIENT(GAS_ID_FREON)) || INSUFFICIENT(GAS_ID_OXYGEN))
		destroyed(src)
		return

	perform_exposure()

	if(bypassing)
		set_fire_stage("heavy")
		if(!cold_fire && istype(location, /turf/simulated))
			// burn_tile is on /turf/simulated in FLUFF, not /turf parent.
			var/turf/simulated/sim_loc = location
			sim_loc.burn_tile()

		//Possible spread due to radiated heat.
		var/air_temperature = location.turf_air().return_temperature()
		if(air_temperature > FIRE_MINIMUM_TEMPERATURE_TO_SPREAD || cold_fire)
			var/radiated_temperature = air_temperature*FIRE_SPREAD_RADIOSITY_SCALE
			if(cold_fire)
				radiated_temperature = air_temperature * COLD_FIRE_SPREAD_RADIOSITY_SCALE
			for(var/t in vg_atmos_adjacent_turfs(location))
				var/turf/open/T = t
				if(!T.active_hotspot)
					T.hotspot_expose(radiated_temperature, CELL_VOLUME/4)

	else
		if(volume > CELL_VOLUME*0.4)
			set_fire_stage("medium")
		else
			set_fire_stage("light")

	return TRUE

/obj/effect/hotspot/proc/set_fire_stage(stage as text) as null
	if(fire_stage == stage)
		return
	fire_stage = stage
	set_icon_state(stage)
	set_dir(pick(GLOB.cardinal))

// a dying fire cools its tile and leaves its hot group.
/obj/effect/hotspot/lifecycle_dematerialize()
	..()

/obj/effect/hotspot/on_destroy(force as num)
	var/atom/current_location = loc
	if(istype(current_location, /turf/open))
		var/turf/open/cur_turf = current_location
		cool_tile(cur_turf)
	// Leaving the group retires it when we were its last hotspot (remove_from_group()). The
	// turf's active_hotspot var lets go of us by itself (phase 2).
	our_hot_group?.remove_from_group(src)
	..()

/obj/effect/hotspot/Crossed(atom/movable/AM, oldloc /*: /atom */)
	. = ..()
	on_entered(loc, AM, oldloc)

/// Something entered our turf: Crossed().
/obj/effect/hotspot/proc/on_entered(datum/source, atom/movable/arrived, atom/old_loc, list/atom/old_locs) as null
	if(cold_fire)
		return
	if(isliving(arrived))
		var/mob/living/immolated = arrived
		immolated.fire_act(temperature, volume)
	else if(arrived.heats_in_fire())
		arrived.couple_to_fire(loc)

/obj/effect/hotspot/singularity_pull(atom/singularity, current_size as num)
	return

/datum/looping_sound/fire
	// fireclip1..7.ogg are /tg/ assets FLUFF doesn't ship. Empty
	// mid_sounds list makes the loop silent until vendored.
	mid_sounds = list()
	volume = 30
	mid_length = 2 SECONDS
	// falloff_distance is a /tg/-specific looping_sound var; FLUFF
	// doesn't have it. Removed.

#define MIN_SIZE_SOUND 2
///handle the grouping of hotspot and then determining an average center to play sound in
/datum/hot_group
	/// Member hotspots (two-sided with each hotspot's our_hot_group). The group is kept alive
	/// by its members and retires itself when the last one leaves (remove_from_group()).
	var/list/obj/effect/hotspot/spot_list
	///the sound center turf which the looping sound will play
	var/turf/open/current_sound_loc
	var/datum/looping_sound/fire/sound
	var/tiles_limit = 80 as num // arbitrary limit so we dont have one giant group
	var/average_x as num|null
	var/average_y as num|null
	var/average_Z as num|null
	///the range for the sound to drop off based on the size of the group
	var/drop_off_dist as num|null
	COOLDOWN_DECLARE(update_sound_center)

CAPABILITIES(/datum/hot_group)
	ref_one(nameof(current_sound_loc))
	owns_one(nameof(sound), /datum/looping_sound/fire)


/datum/hot_group/proc/remove_from_group(obj/effect/hotspot/target) as null
	rel_remove(src, nameof(spot_list), target)
	if(!length(spot_list))
		spent(src)
		return

/datum/hot_group/proc/add_to_group(obj/effect/hotspot/target) as null
	if(QDELETED(target))
		return
	rel_add(src, nameof(spot_list), target)
	if(COOLDOWN_FINISHED(src, update_sound_center) && length(spot_list) > MIN_SIZE_SOUND)//arbitrary size to start playing the sound
		update_sound()
		COOLDOWN_START(src, update_sound_center, 5 SECONDS)

/datum/hot_group/proc/merge_hot_groups(datum/hot_group/enemy_group) as null
	if(length(spot_list) >= tiles_limit || length(enemy_group.spot_list) >= tiles_limit)
		return
	var/datum/hot_group/saving_group
	var/datum/hot_group/sacrificial_group
	if(length(spot_list) > length(enemy_group.spot_list) || (length(spot_list) == length(enemy_group.spot_list) && prob(50)))//we're bigger take all of their territory!
		saving_group = src
		sacrificial_group = enemy_group
	else
		saving_group = enemy_group
		sacrificial_group = src
	// Two-sided: re-pointing a hotspot moves it between the groups' spot_lists.
	for(var/obj/effect/hotspot/reference as anything in sacrificial_group.spot_list?.Copy())
		rel_set(reference, nameof(reference.our_hot_group), saving_group)
	consumed(sacrificial_group, src)
	if(COOLDOWN_FINISHED(src, update_sound_center) && length(spot_list) > MIN_SIZE_SOUND)//arbitrary size to start playing the sound
		update_sound()
		COOLDOWN_START(src, update_sound_center, 5 SECONDS)

/datum/hot_group/proc/update_sound() as null
	//we can draw a cross around the average middle of any globs of group, curves or hollow groups may cause issues with this
	var/min_x = INFINITY
	var/max_x = 0
	var/min_y = INFINITY
	var/max_y = 0
	var/min_z = INFINITY
	var/max_z = 0
	for(var/obj/effect/hotspot/spot as anything in spot_list)
		var/turf/open/spot_turf = spot.loc
		if(!istype(spot_turf))
			continue
		min_x = min(min_x, spot_turf.x)
		max_x = max(max_x, spot_turf.x)
		min_y = min(min_y, spot_turf.y)
		max_y = max(max_y, spot_turf.y)
		min_z = min(min_z, spot_turf.z)
		max_z = max(max_z, spot_turf.z)
	if(min_x == INFINITY)
		return
	average_x = round((max_x + min_x) / 2)
	average_y = round((max_y + min_y) / 2)
	average_Z = round((min_z + max_z) / 2)
	drop_off_dist = max(max_y - min_y, max_x - min_x, 1)// pick the largest value between the width and length of the group to determine sound drop off
	var/turf/open/sound_turf = locate(average_x, average_y, average_Z)
	if(sound)
		sound.falloff_distance = drop_off_dist
		sound.extra_range = drop_off_dist
		if(sound_turf != current_sound_loc)
			rel_set(sound, nameof(sound.parent), sound_turf)
			rel_set(src, nameof(current_sound_loc), sound_turf)
		return
	rel_set(src, nameof(sound), new /datum/looping_sound/fire(sound_turf, TRUE))
	sound.falloff_distance = drop_off_dist
	sound.extra_range = drop_off_dist
	rel_set(src, nameof(current_sound_loc), sound_turf)

#undef MIN_SIZE_SOUND
#undef INSUFFICIENT

// ---------------------------------------------------------------- the hotspot pipeline

/// The run levels the burn steps in (the every() gate in CAPABILITIES(/obj/effect/hotspot)): the kernel's run level is a clock, sampled.
/obj/effect/hotspot/proc/burn_ready(datum/act/A) as num
	return !!read_once((RUNLEVEL_GAME | RUNLEVEL_POSTGAME) & (1 << (Kernel.current_runlevel - 1)))

/// The every() handler: one burn step.
/obj/effect/hotspot/proc/burn_tick(datum/act/timer/tick) as null
	burn_step()

