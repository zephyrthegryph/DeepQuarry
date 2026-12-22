// This is the actual shield.  The projector is a different item.
/obj/effect/directional_shield
	name = "directional combat shield"
	desc = "A wide shield, which has the property to block incoming projectiles but allow outgoing projectiles to pass it.  \
	Slower moving objects are not blocked, so people can walk in and out of the barrier, and things can be thrown into and out \
	of it."
	icon = 'icons/effects/effects.dmi'
	icon_state = "directional_shield"
	density = FALSE // People can move pass these shields.
	opacity = FALSE
	anchored = TRUE
	layer = MOB_LAYER + 0.1
	mouse_opacity = FALSE
	var/obj/item/shield_projector/projector = null // The thing creating the shield.
	var/x_offset = 0 as num // Offset from the 'center' of where the projector is, so that if it moves, the shield can recalc its position.
	var/y_offset = 0 as num // Ditto.

CAPABILITIES(/obj/effect/directional_shield)
	configure(movable_motion(unacidable = TRUE))
	param(nameof(projector), pos = 1, apply = PROC_REF(place_by_projector))
	ref_one(nameof(projector), /obj/item/shield_projector)

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm). A shield keeps its offset from its projector.
/obj/effect/directional_shield/proc/place_by_projector(new_projector) as null
	if(projector)
		var/turf/us = get_turf(src)
		var/turf/them = get_turf(projector)
		if(them)
			x_offset = us.x - them.x
			y_offset = us.y - them.y
	else
		update_color()

/obj/effect/directional_shield/proc/relocate() as null
	if(!projector)
		return // Nothing to follow.
	var/turf/T = get_turf(projector)
	if(!T)
		return
	var/turf/new_pos = locate(T.x + x_offset, T.y + y_offset, T.z)
	if(new_pos)
		forceMove(new_pos)
	else
		consume(src)

/obj/effect/directional_shield/proc/update_color(new_color as text) as null
	if(!projector)
		set_color("#0099FF")
	else
		animate(src, color = new_color, 5)

// The projector owns its shields (active_shields); each shield names it back through a plain view.

/obj/effect/directional_shield/CanPass(atom/movable/mover, turf/target)
	if(istype(mover, /obj/item/projectile))
		var/obj/item/projectile/P = mover
		if(istype(P, /obj/item/projectile/test)) // Turrets need to try to kill the shield and so their test bullet needs to penetrate.
			return TRUE

		var/bad_arc = reverse_direction(dir) // Arc of directions from which we cannot block.
		if(check_shield_arc(src, bad_arc, P)) // This is actually for mobs but it will work for our purposes as well.
			return FALSE
	return TRUE

/obj/effect/directional_shield/bullet_act(obj/item/projectile/P)
	adjust_health(-P.get_structure_damage())
	P.on_hit(src)
	play_sfx(src, SFX_EFFECTS_EMPULSE, 0.75)

// All the shields tied to their projector are one 'unit', and don't have individualized health values like most other shields.
/obj/effect/directional_shield/proc/adjust_health(amount as num) as null
	if(projector)
		projector.adjust_health(amount) // Projector will kill the shield if needed.
	// If the shield lacks a projector, then it was probably spawned in by an admin for bus, so it's indestructable.

// This actually creates the shields.  It's an item so that it can be carried, but it could also be placed inside a stationary object if desired.
// It should work inside the contents of any mob.
/obj/item/shield_projector
	name = "combat shield projector"
	desc = "A miniturized and compact shield projector.  This type has been optimized to diffuse lasers or block high velocity projectiles from the outside, \
	but allow those projectiles to leave the shield from the inside.  Blocking too many damaging projectiles will cause the shield to fail."
	icon = 'icons/obj/device.dmi'
	icon_state = "signmaker_sec"
	var/active = FALSE as num					// If it's on.
	// The projector's integrity is the shield's strength: how much damage the shield blocks before breaking.
	// This is a shared pool for all shields attached to this projector. It is fairly high, but shields are
	// really big, you can't miss them, and laser carbines pump out so much hurt. At zero the shield overloads;
	// the projector itself survives and recharges.
	max_integrity = 400
	var/shield_regen_amount = 20 as num		// How much to recharge every process(), after the delay.
	var/shield_regen_delay = 5 SECONDS as num	// If the shield takes damage, it won't recharge for this long.
	COOLDOWN_DECLARE(regen_cooldown) // world.time when the shields took damage, used for the delay.
	var/list/active_shields /* Shields that are active and deployed. */ //: list(/obj/effect/directional_shield)
	var/always_on = FALSE as num				// If true, will always try to reactivate if disabled for whatever reason, ideal if AI mobs are holding this.
	var/high_color = "#0099FF" as text			// Color the shield will be when at max health.  A light blue.
	var/low_color = "#FF0000" as text			// Color the shield will drift towards as health is lowered.  Deep red.

	///Var for attack_self chain
	var/special_handling = FALSE as num

CAPABILITIES(/obj/item/shield_projector)
	configure(light_glow(range = 4, power = 4))
	owns_one(nameof(recursive_move), /datum/recursive_move, starts = /datum/recursive_move) // it hears its holders move
	on_notice(/datum/notice/movable_attempted_move, then(PROC_REF(moved_event)))
	when(nameof(always_on), after_init(0, then(PROC_REF(raise_after_init))))
	owns_many(nameof(active_shields))
	every(2 SECONDS, then(PROC_REF(regen_step)), when = nameof(regenerating))

	op("self", in_hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Toggle"), then(PROC_REF(interaction_self)))
	extend(/datum/act/hit/emp, instead(then(PROC_REF(projector_emp_drain))))

/// TRUE while the projector regenerates (damage starts it); whole, it parks.
/obj/item/shield_projector/var/tmp/regenerating = FALSE as num

// its shields come down.
/obj/item/shield_projector/on_destroy(force as num)
	destroy_shields()
	..()

/obj/item/shield_projector/proc/moved_event(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	update_shield_positions()

/obj/item/shield_projector/proc/create_shield(newloc /*: /turf */, new_dir as num) as null
	var/obj/effect/directional_shield/S = new(newloc, src)
	S.set_dir(new_dir)
	rel_add(src, nameof(active_shields), S)

/// An always-on projector raises its shields once init is done (after_init()).
/obj/item/shield_projector/proc/raise_after_init(datum/act/A) as null
	create_shields()

/obj/item/shield_projector/proc/create_shields() as num // Override this for a specific shape.  Be sure to call ..() for the checks, however.
	if(active) // Already made.
		return FALSE
	if(get_integrity() <= 0)
		return FALSE
	active = TRUE
	return TRUE

/obj/item/shield_projector/proc/destroy_shields() as null
	rel_clear(src, nameof(active_shields))
	set_glow(src, GLOW(0, null, null))
	active = FALSE

/obj/item/shield_projector/proc/update_shield_positions(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	for(var/obj/effect/directional_shield/S in active_shields)
		S.relocate()

/// Drains (negative) or recharges (positive) the shield. Shield hits skip the projector's armour.
/obj/item/shield_projector/proc/adjust_health(amount as num) as null
	if(amount < 0)
		take_damage(-amount, BRUTE, null, FALSE)
	else if(amount > 0)
		repair_damage(amount)

/obj/item/shield_projector/on_update_integrity(old_value as num, new_value as num)
	. = ..()
	if(new_value < old_value)
		COOLDOWN_START(src, regen_cooldown, shield_regen_delay)
		set_regenerating(TRUE) // regenerates after its delay
		if(new_value > 0)
			if(new_value < max_integrity / 4) // Play a more urgent sounding beep if it's at 25% health.
				play_sfx(src, SFX_MACHINES_DEFIB_SUCCESS, 1.5)
			else
				play_sfx(src, SFX_MACHINES_DEFIB_SAFETYON, 1.5)
	update_shield_colors()

/// A drained shield overloads; the projector survives and recharges. Fire and acid still destroy it.
/obj/item/shield_projector/atom_destruction(damage_flag as num|text)
	if(damage_flag == FIRE || damage_flag == ACID)
		return ..()
	destroy_shields()
	var/turf/T = get_turf(src)
	T?.visible_message(span_danger("\The [src] overloads and the shield vanishes!"), chat_type = MESSAGE_TYPE_WARNING)
	play_sfx(src, SFX_MACHINES_DEFIB_FAILED, 1.5)

// Makes shields become gradually more red as the projector's health decreases.
/obj/item/shield_projector/proc/update_shield_colors() as null
	// This is done at the projector instead of the shields themselves to avoid needing to calculate this more than once every update.
	var/interpolate_weight = max_integrity ? get_integrity() / max_integrity : 0

	var/list/low_color_list /*: list(num) */ = hex2rgb(low_color)
	var/low_r = low_color_list[1]
	var/low_g = low_color_list[2]
	var/low_b = low_color_list[3]

	var/list/high_color_list /*: list(num) */ = hex2rgb(high_color)
	var/high_r = high_color_list[1]
	var/high_g = high_color_list[2]
	var/high_b = high_color_list[3]

	var/new_r = LERP(low_r, high_r, interpolate_weight)
	var/new_g = LERP(low_g, high_g, interpolate_weight)
	var/new_b = LERP(low_b, high_b, interpolate_weight)

	var/new_color = rgb(new_r, new_g, new_b)

	set_glow(src, GLOW(glow_of(src).range, glow_of(src).power, new_color))

	// Now deploy the new color to all the shields.
	for(var/obj/effect/directional_shield/S in active_shields)
		S.update_color(new_color)

/// Old attack_self. FALSE (special handling) moves on to a subtype's own self-use.
/obj/item/shield_projector/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(special_handling)
		return OP_DECLINE
	if(active)
		if(always_on)
			to_chat(user, span_warning("You can't seem to deactivate \the [src]."))
			return OP_OK
		set_on(FALSE)
	else
		set_dir(user.dir) // Needed for linear shields.
		set_on(TRUE)
	act_message(user, src, others = span_notice("%U% [!active ? "de":""]activates %T%."))
	return OP_OK

/obj/item/shield_projector/proc/set_on(on as num) as null
	if(isnull(on))
		return

	on ? create_shields() : destroy_shields() // Harmless if called when in the wrong state.

/// Regenerates every 2 s while damaged (damage starts it); whole, it sleeps.
/obj/item/shield_projector/proc/regen_step(datum/act/A) as null
	if(get_integrity() >= max_integrity && (active || !always_on))
		set_regenerating(FALSE)
		return
	if(get_integrity() < max_integrity && ( COOLDOWN_FINISHED(src, regen_cooldown)) )
		adjust_health(shield_regen_amount)
		if(always_on && !active) // Make shields as soon as possible if this is set.
			create_shields()
		if(get_integrity() >= max_integrity)
			play_sfx(src, SFX_MACHINES_DEFIB_READY, 1.5)
		else
			play_sfx(src, SFX_MACHINES_DEFIB_SAFETYOFF, 1.5)

/obj/item/shield_projector/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += "Its shield matrix is at [round( (get_integrity() / max_integrity) * 100, 0.01)]% strength."

/// A pulse drains the shield; a strong one kills it outright.
/obj/item/shield_projector/proc/projector_emp_drain(datum/act/hit/emp/A) as num
	adjust_health(-max_integrity / A.packet.severity) // A strong EMP will kill the shield instantly, but weaker ones won't on the first hit.
	return OP_OK

// Subtypes

/obj/item/shield_projector/rectangle/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("This creates a shield in a rectangular shape, which allows projectiles to leave from inside but blocks projectiles from outside. \
	Everything else can pass through the shield freely, including other people and thrown objects. The shield also cannot block certain effects which \
	take place over an area, such as flashbangs or explosions.") + additional_information)

/obj/item/shield_projector/rectangle
	name = "rectangular combat shield projector"
	var/size_x = 3 as num						// How big the rectangle will be, in tiles from the center.
	var/size_y = 3 as num						// Ditto.

// Weaker and smaller variant.
/obj/item/shield_projector/rectangle/weak
	max_integrity = 200
	size_x = 2
	size_y = 2

// A shortcut for admins to spawn in to put into simple animals or other things where it needs to reactivate automatically.
/obj/item/shield_projector/rectangle/automatic
	always_on = TRUE

// Horrible implementation below.
/obj/item/shield_projector/rectangle/create_shields()
	if(!..())
		return FALSE

	// Make a rectangle in a really terrible way.
	var/x_dist = size_x
	var/y_dist = size_y

	var/turf/T = get_turf(src)
	if(!T)
		return FALSE
	// Top left corner.
	var/turf/T1 = locate(T.x - x_dist, T.y + y_dist, T.z)
	// Bottom right corner.
	var/turf/T2 = locate(T.x + x_dist, T.y - y_dist, T.z)
	if(!T1 || !T2) // If we're on the edge of the map then don't bother.
		return FALSE

	// Build half of the corners first, as they are 'anchors' for the rest of the code below.
	create_shield(T1, NORTHWEST)
	create_shield(T2, SOUTHEAST)

	// Build the edges.
	// First start with the north side.
	var/current_x = T1.x + 1 // Start next to the top left corner.
	var/current_y = T1.y
	var/length = (x_dist * 2) - 1
	for(var/i = 1 to length)
		create_shield(locate(current_x, current_y, T.z), NORTH)
		current_x++

	// Make the top right corner.
	create_shield(locate(current_x, current_y, T.z), NORTHEAST)

	// Now for the west edge.
	current_x = T1.x
	current_y = T1.y - 1
	length = (y_dist * 2) - 1
	for(var/i = 1 to length)
		create_shield(locate(current_x, current_y, T.z), WEST)
		current_y--

	// Make the bottom left corner.
	create_shield(locate(current_x, current_y, T.z), SOUTHWEST)

	// Switch to the second corner, and make the east edge.
	current_x = T2.x
	current_y = T2.y + 1
	length = (y_dist * 2) - 1
	for(var/i = 1 to length)
		create_shield(locate(current_x, current_y, T.z), EAST)
		current_y++

	// There are no more corners to create, so we can just go build the south edge now.
	current_x = T2.x - 1
	current_y = T2.y
	length = (x_dist * 2) - 1
	for(var/i = 1 to length)
		create_shield(locate(current_x, current_y, T.z), SOUTH)
		current_x--
	// Finally done.
	update_shield_colors()
	return TRUE

/obj/item/shield_projector/line/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("This creates a shield in a straight line perpendicular to the direction where the user was facing when it was activated. \
	The shield allows projectiles to leave from inside but blocks projectiles from outside. Everything else can pass through the shield freely, \
	including other people and thrown objects. The shield also cannot block certain effects which take place over an area, such as flashbangs or explosions.") + additional_information)

/obj/item/shield_projector/line
	name = "linear combat shield projector"
	var/line_length = 5 as num			// How long the line is.  Recommended to be an odd number.
	var/offset_from_center = 2 as num	// How far from the projector will the line's center be.

/obj/item/shield_projector/line/create_shields()
	if(!..())
		return FALSE

	var/turf/T = get_turf(src) // This is another 'anchor', or will be once we move away from the projector.
	for(var/i = 1 to offset_from_center)
		T = get_step(T, dir)
	if(!T) // We went off the map or something.
		return
	// We're at the right spot now.  Build the center piece.
	create_shield(T, dir)

	var/length_to_build = round( (line_length - 1) / 2)
	var/turf/temp_T = T

	// First loop, we build the left (from a north perspective) side of the line.
	for(var/i = 1 to length_to_build)
		temp_T = get_step(temp_T, turn(dir, 90) )
		if(!temp_T)
			break
		create_shield(temp_T, i == length_to_build ? turn(dir, 45) : dir)

	temp_T = T

	// Second loop, we build the right side.
	for(var/i = 1 to length_to_build)
		temp_T = get_step(temp_T, turn(dir, -90) )
		if(!temp_T)
			break
		create_shield(temp_T, i == length_to_build ? turn(dir, -45) : dir)
	// Finished.
	update_shield_colors()
	return TRUE

/obj/item/shield_projector/line/exosuit //Variant for Exosuit design.
	name = "linear exosuit shield projector"
	offset_from_center = 1 //Snug against the exosuit.
	max_integrity = 200

	var/tmp/obj/mecha/my_mecha
	var/tmp/obj/item/mecha_parts/mecha_equipment/combat_shield/my_tool
	special_handling = TRUE

/obj/item/shield_projector/line/exosuit/regen_step(datum/act/A)
	..()
	set_regenerating(TRUE) // the exosuit's shield draws the mech's power every step for as long as it lives
	if((my_tool() && loc != my_tool()) && (my_mecha() && loc != my_mecha()))
		forceMove(my_tool())
	if(active)
		my_tool().set_ready_state(FALSE)
		if(my_mecha().has_charge(my_tool().energy_drain * 50)) //Stops at around 1000 charge.
			my_mecha().use_power(my_tool().energy_drain)
		else
			destroy_shields()
			my_tool().set_ready_state(TRUE)
			my_tool().log_message("Power lost.", LOG_GAME)
	else
		my_tool().set_ready_state(TRUE)

CAPABILITIES(/obj/item/shield_projector/line/exosuit)
	op("exosuit_interaction_self", in_hand(), label("Toggle"), then(PROC_REF(exosuit_interaction_self)))
	ref_one(nameof(my_mecha))
	ref_one(nameof(my_tool))

/// Old attack_self (the parent's self-use does nothing here: special handling).
/obj/item/shield_projector/line/exosuit/proc/exosuit_interaction_self(datum/act/op/A) as null
	var/mob/living/user = A.actor
	if(active)
		if(always_on)
			to_chat(user, span_warning("You can't seem to deactivate \the [src]."))
			return

		destroy_shields()
	else
		if(istype(user.loc, /obj/mecha))
			set_dir(user.loc.dir)
		else
			set_dir(user.dir)
		create_shields()
	act_message(user, src, others = span_notice("%U% [!active ? "de":""]activates %T%."))

/obj/item/shield_projector/line/exosuit/adjust_health(amount as num)
	..()
	my_mecha().use_power(my_tool().energy_drain)
	if(!active && get_integrity() < shield_regen_amount)
		my_tool().log_message("Shield overloaded.", LOG_GAME)
		my_mecha().use_power(my_tool().energy_drain * 4)

/// The exosuit carrying this projector (a relation view, set by the combat shield equipment).
/obj/item/shield_projector/line/exosuit/proc/my_mecha() as /obj/mecha
	return my_mecha

/// The combat shield equipment this projector belongs to (a relation view).
/obj/item/shield_projector/line/exosuit/proc/my_tool() as /obj/item/mecha_parts/mecha_equipment/combat_shield
	return my_tool
