////////////////////////////
//			Wraith
////////////////////////////

/mob/living/simple_mob/construct/wraith
	name = "Wraith"
	real_name = "Wraith"
	construct_type = "wraith"
	desc = "A wicked bladed shell contraption piloted by a bound spirit."
	icon_state = "floating"
	icon_living = "floating"
	endurance = 200
	melee_damage_lower = 25
	melee_damage_upper = 30
	attack_armor_pen = 15
	attack_injury_kind = INJURY_CUT
	attacktext = list("slashed")
	friendly = list("pinches")
	organ_names = /datum/decl/mob_organ_names/wraith
	movement_cooldown = -1
	attack_sound = SFX_WEAPONS_RAPIDSLICE
	construct_spells = list(/datum/spell/targeted/ethereal_jaunt/shift,
							/datum/spell/targeted/ambush_mode
							)
	var/jaunt_warning = 0.5 SECONDS as num	// How long the jaunt telegraphing is.
	var/jaunt_tile_speed = 20 as num		// How long to wait between each tile. Higher numbers result in an easier to dodge tunnel attack.
	special_attack_min_range = 2
	special_attack_max_range = 6
	special_attack_cooldown = 10 SECONDS

//	environment_smash = 1	// Whatever this gets renamed to, Wraiths need to break things

/mob/living/simple_mob/construct/wraith/apply_melee_effects(atom/A)
	if(isliving(A))
		var/mob/living/L = A
		L.apply_body_effect(/datum/body_effect/deep_wounds, 30 SECONDS)

/datum/decl/mob_organ_names/wraith
TYPE_TABLE(/datum/decl/mob_organ_names/wraith, mob_organ_hit_zones, list("body", "eye", "crystaline spike", "left claw", "right claw"))

/mob/living/simple_mob/construct/wraith/jaunt_spam
	special_attack_cooldown = 5 SECONDS

/mob/living/simple_mob/construct/wraith/fast_jaunt //Teleports behind you
	jaunt_tile_speed = 2

////////////////////////////
//		Wraith special attack stuff
////////////////////////////

/mob/living/simple_mob/construct/wraith/do_special_attack(atom/A, stance as num|text)
	ai_busy_begin()
	// Save where we're gonna go soon.
	var/turf/destination = get_turf(A)
	var/turf/starting_turf = get_turf(src)

	// Telegraph to give a small window to dodge if really close.
	flick("phase_shift",A)
	set_icon_state("phase_shift")
	after(src, jaunt_warning, PROC_REF(do_special_attack_1), with = list(A, destination, starting_turf), keeps_dead = TRUE) // For the telegraphing.


/mob/living/simple_mob/construct/wraith/proc/do_special_attack_1(atom/A, turf/destination, turf/starting_turf) as num
	if(!destination || !starting_turf)
		ai_busy_end()
		set_icon_state("phase_shift2")
		return FALSE

	// Do the dig!
	act_message(src, A, null, MSG_OTHERS(span_danger("%U% vanishes into thin air %T%!")))
	if(A)
		flick("phase_shift",A)
	set_icon_state("phase_shift")

	if(handle_jaunt(destination) == FALSE)
		ai_busy_end()
		if(A)
			flick("phase_shift2",A)
		set_icon_state("phase_shift2")
		return FALSE

	// Did we make it?
	if(!(src in destination))
		ai_busy_end()
		set_icon_state("phase_shift2")
		if(A)
			flick("phase_shift2",A)
		return FALSE

	var/overshoot = TRUE

	// Test if something is at destination.
	for(var/mob/living/L in turf_contents_of_type(destination, /mob/living))
		if(L == src)
			continue

		act_message(src, L, null, MSG_OTHERS(span_danger("%U% appears in a flurry of slashes %T%!")))
		play_sfx(L, SFX_WEAPONS_HEAVYSMASH)
		L.apply_body_effect(/datum/body_effect/entangled, 1 SECONDS)
		overshoot = FALSE

	if(!overshoot) // We hit the target, or something, at destination, so we're done.
		ai_busy_end()
		set_icon_state("phase_shift2")
		if(A)
			flick("phase_shift2",A)
		return TRUE

	// Otherwise we need to keep going.
	to_chat(src, span_warning("You overshoot your target!"))
	play_sfx(src, SFX_WEAPONS_PUNCHMISS, 3, extrarange = 0)
	var/dir_to_go = exterior_get_dir(starting_turf, destination)
	for(var/i = 1 to rand(2, 4))
		destination = exterior_get_step(destination, dir_to_go)

	if(handle_jaunt(destination) == FALSE)
		ai_busy_end()
		set_icon_state("phase_shift2")
		if(A)
			flick("phase_shift2",A)
		return FALSE

	ai_busy_end()
	set_icon_state("phase_shift2")
	if(A)
		flick("phase_shift2",A)
	return FALSE

// Does the jaunt movement
/mob/living/simple_mob/construct/wraith/proc/handle_jaunt(turf/destination) as num
	var/turf/T = get_turf(src) // Hold our current tile.

	// Regular tunnel loop.
	for(var/i = 1 to exterior_dist(src, destination))
		if(stat)
			return FALSE // We died or got knocked out on the way.
		if(loc == destination)
			break // We somehow got there early.

		// Update T.
		T = exterior_get_step(src, exterior_get_dir(src, destination))
		if(!T || T.check_density(ignore_mobs = TRUE))
			to_chat(src, span_critical("You hit something really solid!"))
			play_sfx(src, SFX_PUNCH, 1.5)
			status_at_least(STAT_WEAKENED, 5)
			apply_body_effect(/datum/body_effect/tunneler_vulnerable, 10 SECONDS)
			return FALSE // Hit a wall.

		// Get into the tile.
		forceMove(T)


/mob/living/simple_mob/construct/wraith/should_special_attack(atom/A)
	// Make sure its possible for the wraith to reach the target so it doesn't try to go through a window.
	var/turf/destination = get_turf(A)
	var/turf/starting_turf = get_turf(src)
	var/turf/T = starting_turf
	for(var/i = 1 to exterior_dist(starting_turf, destination))
		if(T == destination)
			break

		T = exterior_get_step(T, exterior_get_dir(T, destination))
		if(!T || T.check_density(ignore_mobs = TRUE))
			return FALSE
	return T == destination
