/////////////////////
///  PHASE SHIFT  ///
/////////////////////
// An ability op (the shadekin_phase capability below); every shadekin variant grants it (shadekin.dm's shadekin_capabilities()), so every
// shadekin has it.
//
// Fixes doc/rewrite/fixes.md B13: the legacy verb (git history) spent energy and played the phase sound before its final CanPass check, so a
// failed shift could still cost energy, and its watcher count called oviewers() once per watcher rather than once overall. Here every
// requirement is checked before the effect runs, and the effect alone spends the energy.

/obj/effect/temp_visual/shadekin
	randomdir = FALSE
	duration = 5
	icon = 'icons/mob/vore_shadekin.dmi'

/obj/effect/temp_visual/shadekin/phase_in
	icon_state = "tp_in"

/obj/effect/temp_visual/shadekin/phase_out
	icon_state = "tp_out"

MSG_DEF_SELF(shadekin_ability/not_shadekin, "you aren't shadekin")
MSG_DEF_SELF(shadekin_ability/phase_shifted, "you can't use that while phase shifted")
MSG_DEF_SELF(shadekin_ability/vr, "the VR systems cannot comprehend this power")
MSG_DEF_SELF(shadekin_ability/no_turf, "you can't use that here")
MSG_DEF_SELF(shadekin_ability/low_energy, "not enough energy for that ability")
MSG_DEF_SELF(shadekin_ability/already_phasing, "you are already trying to phase")
MSG_DEF_SELF(shadekin_ability/phase_area, "you can't do that here")

// Every shadekin variant grants this (shadekin.dm's shadekin_capabilities()). The energy is the shadekin state's (shadekin_get_energy(), which
// honours dark_energy_infinite), not a var of the mob, so the cost is checked by a requirement and spent by the effect, once every
// requirement has passed: a refused shift never costs anything (doc/rewrite/fixes.md B13). The watcher count is computed by phase_shift_cost() alone.
CAPABILITY_DEF(shadekin_phase, CAP_SHADEKIN_PHASE, key = NONE)

/datum/capability/def/shadekin_phase/entries()
	return list(
		op("shift", label("Phase shift"), menu(button = "Phase shift", bind = "ability_shadekin_phase_shift"),
			when(req_self()), needs(req_conscious(),
				req(TYPE_PROC_REF(/mob/living, ability_on_turf), because = MSG(shadekin_ability/no_turf)),
				req(TYPE_PROC_REF(/mob/living, ability_not_in_vr), because = MSG(shadekin_ability/vr)),
				req(TYPE_PROC_REF(/mob/living, ability_is_shadekin), because = MSG(shadekin_ability/not_shadekin)),
				req(TYPE_PROC_REF(/mob/living, ability_not_phasing), because = MSG(shadekin_ability/already_phasing)),
				req(TYPE_PROC_REF(/mob/living, ability_phase_area_allows), because = MSG(shadekin_ability/phase_area)),
				req(TYPE_PROC_REF(/mob/living, ability_phase_turf_passable), because = MSG(shadekin_ability/no_turf)),
				req(TYPE_PROC_REF(/mob/living, ability_phase_shift_affordable), because = MSG(shadekin_ability/low_energy))),
			then(TYPE_PROC_REF(/mob/living, ability_phase_shift))))

// ---- Requirement helpers shared by the shadekin powers ----

/// TRUE if the actor is standing on a real turf.
/mob/living/proc/ability_on_turf(datum/act/op/A) /*returns: path*/
	return (!!get_turf(src)) ? null : /datum/msg/req_failed

/// TRUE unless the actor is in a VR simulation. VR can't run most shadekin abilities (comp_helpers.dm's special_considerations()).
/mob/living/proc/ability_not_in_vr(datum/act/op/A) /*returns: path*/
	return (!istype(get_area(src), /area/vr)) ? null : /datum/msg/req_failed

/// TRUE if the actor has shadekin state.
/mob/living/proc/ability_is_shadekin(datum/act/op/A) /*returns: path*/
	return (!!get_shadekin_state()) ? null : /datum/msg/req_failed

/// TRUE if the actor is a shadekin and is not phased out.
/mob/living/proc/ability_not_shifted(datum/act/op/A) /*returns: path*/
	var/datum/shadekin/SK = get_shadekin_state()
	return (!!SK && !SK.in_phase) ? null : /datum/msg/req_failed

/// TRUE if the actor isn't already mid-phase.
/mob/living/proc/ability_not_phasing(datum/act/op/A) /*returns: path*/
	var/datum/shadekin/SK = get_shadekin_state()
	return (!!SK && !SK.doing_phase) ? null : /datum/msg/req_failed

/// TRUE unless the current area blocks phase shift (admins bypass).
/mob/living/proc/ability_phase_area_allows(datum/act/op/A) /*returns: path*/
	var/area/area_here = get_area(src)
	if(check_rights_for(client, R_HOLDER))
		return null
	return (!area_here?.flag_check(AREA_BLOCK_PHASE_SHIFT)) ? null : /datum/msg/req_failed

/// TRUE if the actor's current turf will let them through.
/mob/living/proc/ability_phase_turf_passable(datum/act/op/A) /*returns: path*/
	var/turf/T = get_turf(src)
	if(!T)
		return /datum/msg/req_failed
	return (T.CanPass(src, T) && loc == T) ? null : /datum/msg/req_failed

/**
 * What a phase shift costs the actor now: cheaper in darkness, +15 energy per watcher within 7 tiles. Phasing back IN (out of
 * phase-space) is always free. The watcher count is computed exactly once per call (fixes.md B13).
 */
/mob/living/proc/phase_shift_cost(datum/shadekin/SK) as num
	if(SK.in_phase)
		return 0
	var/turf/T = get_turf(src)
	if(!T)
		return 0
	// Brightness in 0.0 to 1.0 as a band of twentieths (watched(): the cost follows the light without polling it), inverted at the band's middle.
	var/static/list/lum_twentieths /*: list(num) */ = list(0.05, 0.1, 0.15, 0.2, 0.25, 0.3, 0.35, 0.4, 0.45, 0.5, 0.55, 0.6, 0.65, 0.7, 0.75, 0.8, 0.85, 0.9, 0.95, 1)
	var/darkness = 1 - min(1, watched(T, WATCH_LUM, lum_twentieths) * 0.05 + 0.025)

	var/watchers = 0
	// oviewers() is computed once; every mob it returns is also within orange(7).
	// Neither loop uses `as anything`: orange()/oviewers() return every atom
	// type in range, and the type filter (mob/living, obj/machinery/camera)
	// must actually skip the rest, not just cast blindly onto it.
	for(var/mob/living/watcher in oviewers(7, src))
		if(!ishuman(watcher) && !isrobot(watcher))
			continue
		if(watcher.get_shadekin_state() || watcher.stat || isbelly(watcher.loc))
			continue
		if(ishuman(watcher) && istype(watcher.loc, /obj/item/holder)) // Held humans can't watch.
			continue
		watchers++
	if(SK.camera_counts_as_watcher)
		for(var/obj/machinery/camera/camera in exterior_orange(7, src))
			if(camera.can_use() && (src in camera.can_see()))
				watchers++

	return CLAMP(100 / (0.01 + darkness * 2), 50, 80) + 15 * watchers // 1 watcher in full light is free-ish

/mob/living/proc/ability_phase_shift_affordable(datum/act/op/A) /*returns: path*/
	var/datum/shadekin/SK = get_shadekin_state()
	if(!SK)
		return /datum/msg/req_failed
	return (SK.shadekin_get_energy() >= phase_shift_cost(SK)) ? null : /datum/msg/req_failed

// ---- Effect: phase in or out. Runs only once every requirement passed. ----

/mob/living/proc/ability_phase_shift(datum/act/op/A) as num
	var/datum/shadekin/SK = get_shadekin_state()
	if(!SK)
		return OP_FAILED
	var/turf/T = get_turf(src)
	if(!T)
		return OP_FAILED
	var/cost = phase_shift_cost(SK)
	if(cost)
		SK.shadekin_adjust_energy(-cost)
	playsound(src, SK.phase_noise, 75, 1)
	if(SK.in_phase)
		phase_in(T, SK)
	else
		phase_out(T)
	return OP_OK

/mob/living/proc/phase_in(turf/T, datum/shadekin/SK) as null
	//In case we're not passed args, do it ourself.
	if(!T)
		T = get_turf(src)
		if(!T)
			return
	if(!SK)
		SK = get_shadekin_state()
		if(!SK)
			return
	if(SK.in_phase)

		// pre-change
		if(!isturf(T)) //Sanity
			return
		forceMove(T)
		var/original_canmove = canmove
		status_set(STAT_STUNNED, 0)
		status_set(STAT_WEAKENED, 0)
		var/obj/buckled = src?.buckled_to()
		if(buckled)
			buckled.unbuckle_mob()
		var/atom/movable/pulledby = src?.pulled_by_mob()
		if(pulledby)
			pulledby.release_pull()
		stop_pulling()

		// change
		set_canmove(FALSE)
		SK.set_in_phase(FALSE)
		SK.set_doing_phase(TRUE)
		set_throwpass(FALSE)
		name = get_visible_name()
		for(var/obj/belly/B as anything in vore_organs)
			B.set_escapable(initial(B.escapable))

		set_invisibility(initial(invisibility))
		see_invisible = initial(see_invisible)
		set_incorporeal_move(initial(incorporeal_move))
		set_density(initial(density))
		set_can_pull_size(movement_of_type(type).pull_size)
		set_can_pull_mobs(movement_of_type(type).pull_mobs)
		clear_hovering(src) // reset to type-default

		//Cosmetics mostly
		var/obj/effect/temp_visual/shadekin/phase_in/phaseanim = new SK.phase_in_anim(src.loc)
		phaseanim.set_pixel_y((src.size_multiplier - 1) * 16) // Pixel shift for the animation placement
		phaseanim.adjust_scale(src.size_multiplier, src.size_multiplier)
		phaseanim.set_dir(dir)
		set_alpha(0)
		automatic_custom_emote(VISIBLE_MESSAGE,"phases in!")

		after(src, SK.phase_time, PROC_REF(shadekin_complete_phase_in), with = list(original_canmove, SK))


/mob/living/proc/shadekin_complete_phase_in(original_canmove as num, datum/shadekin/SK) as null
	set_canmove(original_canmove)
	set_alpha(initial(alpha))
	remove_body_effect(/datum/body_effect/shadekin_phase_vision)
	remove_body_effect(/datum/body_effect/phased_out)

	//Potential phase-in vore

	if(pref_allowed(src, src, PREF_SPONT_PRED, PREF_ROLE_PRED) || pref_allowed(src, src, PREF_SPONT_PREY, PREF_ROLE_PREY)) //Toggleable in vore panel
		var/list/potentials /*: list(/mob/living) */ = living_mobs(0)
		var/mob/living/our_prey
		if(potentials.len)
			var/mob/living/target = pick(potentials)
			if(can_phase_vore(src, target))
				vore_selected_of(src).nom_atom(target)
				to_chat(target, span_vwarning("\The [src] phases in around you, [vore_selected_of(src).vore_verb]ing you into their [vore_selected_of(src).get_belly_name()]!"))
				to_chat(src, span_vwarning("You phase around [target], [vore_selected_of(src).vore_verb]ing them into your [vore_selected_of(src).get_belly_name()]!"))
				our_prey = target
			else if(can_phase_vore(target, src))
				our_prey = src
				vore_selected_of(target).nom_atom(src)
				to_chat(target, span_vwarning("\The [src] phases into you, [vore_selected_of(target).vore_verb]ing them into your [vore_selected_of(target).get_belly_name()]!"))
				to_chat(src, span_vwarning("You phase into [target], having them [vore_selected_of(target).vore_verb] you into their [vore_selected_of(target).get_belly_name()]!"))
			if(our_prey)
				for(var/obj/item/flashlight/held_lights in contents_of(our_prey))
					if(istype(held_lights,/obj/item/flashlight/glowstick) ||istype(held_lights,/obj/item/flashlight/flare) ) //No affecting glowsticks or flares...As funny as that is
						continue
					held_lights.set_on(0)

	if(!SK)
		return
	SK.set_doing_phase(FALSE)
	if(SK.flicker_time < 5 || SK.flicker_distance < 5 || SK.flicker_break_chance < 5)
		status_at_least(STAT_STUNNED, SK.calculate_stun())
	if(!SK.flicker_time)
		return //Early return. No time, no flickering.
	//Affect nearby lights
	for(var/obj/machinery/light/L in exterior_range(SK.flicker_distance, src))
		if(prob(SK.flicker_break_chance))
			after(L, rand(0.5 SECONDS, 2.5 SECONDS), TYPE_PROC_REF(/obj/machinery/light, broken))
		else
			if(SK.flicker_color)
				L.flicker(SK.flicker_time, SK.flicker_color)
			else
				L.flicker(SK.flicker_time)
	for(var/obj/item/flashlight/flashlights in exterior_range(SK.flicker_distance, src)) //Find any flashlights near us and make them flicker too!
		if(istype(flashlights,/obj/item/flashlight/glowstick) ||istype(flashlights,/obj/item/flashlight/flare)) //No affecting glowsticks or flares...As funny as that is
			continue
		flashlights.flicker(SK.flicker_time, SK.flicker_color, TRUE)
	for(var/mob/living/creatures in exterior_range(SK.flicker_distance, src))
		if(isbelly(creatures.loc)) //don't flicker anyone that gets nomphed.
			continue
		for(var/obj/item/flashlight/held_lights in contents_of(creatures))
			if(istype(held_lights,/obj/item/flashlight/glowstick) ||istype(held_lights,/obj/item/flashlight/flare) ) //No affecting glowsticks or flares...As funny as that is
				continue
			held_lights.flicker(SK.flicker_time, SK.flicker_color, TRUE)

/mob/living/proc/phase_out(turf/T) as null
	var/datum/shadekin/SK = get_shadekin_state()
	if(!(SK.in_phase))
		// pre-change
		forceMove(T)
		var/original_canmove = canmove
		status_set(STAT_STUNNED, 0)
		status_set(STAT_WEAKENED, 0)
		var/obj/buckled = src?.buckled_to()
		if(buckled)
			buckled.unbuckle_mob()
		var/atom/movable/pulledby = src?.pulled_by_mob()
		if(pulledby)
			pulledby.release_pull()
		stop_pulling()
		if(SK.normal_phase && SK.drop_items_on_phase)
			drop_both_hands()
			if(get_equipped_item(SLOT_ID_BACK))
				unEquip(get_equipped_item(SLOT_ID_BACK))

		set_can_pull_size(0)
		set_can_pull_mobs(MOB_PULL_NONE)
		assign_hovering(src, TRUE)
		set_canmove(FALSE)

		// change
		SK.set_in_phase(TRUE)
		SK.set_doing_phase(TRUE)
		set_throwpass(TRUE)
		automatic_custom_emote(VISIBLE_MESSAGE,"phases out!")

		if(real_name) //If we a real name, perfect, let's just set our name to our newfound visible name.
			name = get_visible_name()
		else //If we don't, let's put our real_name as our initial name.
			set_real_name(initial(name))
			name = get_visible_name()

		for(var/obj/belly/B as anything in vore_organs)
			B.set_escapable(B_ESCAPABLE_NONE)

		var/obj/effect/temp_visual/shadekin/phase_out/phaseanim = new SK.phase_out_anim(src.loc)
		phaseanim.set_pixel_y((src.size_multiplier - 1) * 16) // Pixel shift for the animation placement
		phaseanim.adjust_scale(src.size_multiplier, src.size_multiplier)
		phaseanim.set_dir(dir)
		set_alpha(0)
		apply_body_effect(/datum/body_effect/shadekin_phase_vision)
		if(SK.normal_phase)
			apply_body_effect(/datum/body_effect/phased_out)
		after(src, SK.phase_time, PROC_REF(complete_phase_out), with = list(original_canmove, SK), keeps_dead = TRUE)


/mob/living/proc/complete_phase_out(original_canmove as num, datum/shadekin/SK) as null
	set_invisibility(INVISIBILITY_SHADEKIN)
	see_invisible = INVISIBILITY_SHADEKIN
	set_see_invisible_default(INVISIBILITY_SHADEKIN) // Allow seeing phased entities while phased.
	set_alpha(127)

	set_canmove(original_canmove)
	set_incorporeal_move(TRUE)
	set_density(FALSE)
	if(SK)
		SK.set_doing_phase(FALSE)

/datum/body_effect/shadekin_phase_vision
	stacks = MODIFIER_STACK_FORBID
	name = "Shadekin Phase Vision"
	factors = alist(STAT_SIGHT_FLAGS = SEE_THRU)

/datum/body_effect/phased_out
	stacks = MODIFIER_STACK_FORBID
	name = "Phased Out"
	desc = "You are currently phased out of realspace, and cannot interact with it."
	hidden = TRUE
	//Stops you from using guns. See /obj/item/gun/proc/special_check(var/mob/user)
