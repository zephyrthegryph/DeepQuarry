//
// This is the shield effect object for the supercool shield gens.
//
/obj/effect/shield
	name = "energy shield"
	desc = "An impenetrable field of energy, capable of blocking anything as long as it's active."
	icon = 'icons/obj/machines/shielding_vr.dmi'
	icon_state = "shield"
	anchored = TRUE
	plane = MOB_PLANE
	layer = ABOVE_MOB_LAYER
	density = TRUE
	invisibility = INVISIBILITY_NONE
	var/tmp/obj/machinery/power/shield_generator/gen	// Owning generator
	var/disabled_for = 0 as num
	var/diffused_for = 0 as num
	can_atmos_pass = ATMOS_PASS_YES
	var/enabled_icon_state as text|null
	/// list(icon_state, dir) arrows the hull-field generator laid on a corner segment: drawn while the segment is up.
	var/list/edge_arrows //: list(list(num|text))

/obj/effect/shield/proc/update_visuals() as null
	update_iconstate()
	update_color()
	update_glow()
	update_opacity()

/obj/effect/shield/proc/update_iconstate() as null
	if(!enabled_icon_state)
		enabled_icon_state = icon_state

	if(disabled_for || diffused_for)
		set_icon_state("shield_broken")
	else
		set_icon_state(enabled_icon_state)

/obj/effect/shield/draw(datum/look/look)
	..()
	if(disabled_for || diffused_for)
		return
	for(var/list/arrow /*: list(num|text) */ in edge_arrows)
		look.overlay(look_overlay_image(icon, arrow[1], dir = arrow[2]))

/obj/effect/shield/proc/update_color() as null
	if(disabled_for || diffused_for)
		set_color("#FFA500")
	else if(gen()?.check_flag(MODEFLAG_OVERCHARGE))
		set_color("#FE6666")
	else
		set_color("#00AAFF")

/obj/effect/shield/proc/update_glow() as null
	if(density)
		set_glow(src, GLOW(3, 3, "#66FFFF"))
	else
		set_glow(src, GLOW(0, null, null))

/obj/effect/shield/proc/update_opacity() as null
	if(gen()?.check_flag(MODEFLAG_PHOTONIC) && !disabled_for && !diffused_for)
		set_opacity(1)
	else
		set_opacity(0)

// Prevents singularities and pretty much everything else from moving the field segments away.
// Only teardown is allowed to move us.
/obj/effect/shield/forceMove(atom/destination, direction as num, movetime as num)
	if(QDELING(src))
		return ..()
	return 0

// leaves its generator's segment lists.
/obj/effect/shield/on_destroy(force as num)
	if(can_atmos_pass != ATMOS_PASS_YES)
		update_nearby_tiles() //Force ZAS update
	..()


// Temporarily collapses this shield segment.
/obj/effect/shield/proc/fail(duration as num) as null
	if(duration <= 0)
		return

	if(gen())
		rel_add(gen(), nameof(/obj/machinery/power/shield_generator::damaged_segments), src)
	set_disabled_for(disabled_for + duration)

	set_density(0)
	update_visuals()
	update_nearby_tiles() //Force ZAS update
	update_explosion_resistance()

// Regenerates this shield segment.
/obj/effect/shield/proc/regenerate() as null
	if(!gen())
		return
	if(nearby_active_shield_diffuser(src))
		diffuse(5)
		return

	set_disabled_for(max(0, disabled_for - 1))
	set_diffused_for(max(0, diffused_for - 1))

	if(!disabled_for && !diffused_for)
		set_density(1)
		update_visuals()
		update_nearby_tiles() //Force ZAS update
		update_explosion_resistance()
		rel_remove(gen(), nameof(/obj/machinery/power/shield_generator::damaged_segments), src)

/obj/effect/shield/proc/diffuse(duration as num) as null
	// The shield is trying to counter diffusers. Cause lasting stress on the shield.
	if(gen()?.check_flag(MODEFLAG_BYPASS) && !disabled_for)
		take_damage(duration * rand(8, 12), SHIELD_DAMTYPE_EM)
		return

	set_diffused_for(max(duration, 0))
	if(gen())
		rel_add(gen(), nameof(/obj/machinery/power/shield_generator::damaged_segments), src)

	set_density(0)
	update_visuals()
	update_nearby_tiles() //Force ZAS update
	update_explosion_resistance()

/obj/effect/shield/proc/smashed_by(datum/act/hit/generic/A) as text
	var/mob/source = A.attacker
	take_damage(A.damage, SHIELD_DAMTYPE_PHYSICAL)
	if(gen().check_flag(MODEFLAG_OVERCHARGE) && istype(source, /mob/living/))
		overcharge_shock(source)
	return HOOK_DECLINE

// Fails shield segments in specific range. Range of 1 affects the shielded turf only.
/obj/effect/shield/proc/fail_adjacent_segments(range as num, hitby /*: /atom */ = null) as null
	if(hitby)
		visible_message(span_danger("\The [src] flashes a bit as \the [hitby] collides with it, eventually fading out in a rain of sparks!"))
	else
		visible_message(span_danger("\The [src] flashes a bit as it eventually fades out in a rain of sparks!"), chat_type = MESSAGE_TYPE_WARNING)
	fail(range * 2)

	for(var/obj/effect/shield/S in exterior_range(range, src))
		// Don't affect shields owned by other shield generators
		if(S.gen() != src.gen())
			continue
		// The closer we are to impact site, the longer it takes for shield to come back up.
		S.fail(-(-range + exterior_dist(src, S)) * 2)

// Small visual effect, makes the shield tiles brighten up by becoming more opaque for a moment, and spreads to nearby shields.
/obj/effect/shield/proc/flash_adjacent_segments(range as num) as null
	range = between(1, range, 10) // Sanity check
	for(var/obj/effect/shield/S in exterior_range(range, src))
		// Don't affect shields owned by other shield generators
		if(S.gen() != src.gen() || S == src)
			continue
		// Note: Range is a non-exact aproximation of the spread effect. If it doesn't look good
		// we'll need to switch to actually walking along the shields to get exact number of steps away.
		after(S, exterior_dist(src, S) * 2, PROC_REF(impact_flash))
	impact_flash()

// Small visual effect, makes the shield tiles brighten up by becoming more opaque for a moment
/obj/effect/shield/proc/impact_flash() as null
	set_alpha(100)
	animate(src, alpha = initial(alpha), time = 1 SECOND)

CAPABILITIES(/obj/effect/shield)
	extend(/datum/act/hit/generic, instead(then(PROC_REF(smashed_by))))
	on_notice(/datum/notice/bumped, then(PROC_REF(bumped_by)))
	op("touch_shield", hand(), then(PROC_REF(interaction_touch_shield)))
	op("hit_shield", item(/obj/item), then(PROC_REF(interaction_hit_shield)))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(shield_emp_drain)))
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(shield_blast_drain))))
	ref_one(nameof(gen))

/// Old attack_hand, just for fun: the touched segments flash.
/obj/effect/shield/proc/interaction_touch_shield(datum/act/op/A) as num
	flash_adjacent_segments(3)
	return TRUE

/obj/effect/shield/take_damage(damage as num, damtype as num, hitby /*: /atom */)
	if(!gen())
		consume(src)
		return

	if(!damtype)
		stack_trace("CANARY: shield.take_damage() callled without damtype.")

	if(!damage)
		return

	damage = round(damage)

	new /obj/effect/temp_visual/shield_impact_effect(get_turf(src))

	switch(gen().deal_shield_damage(damage, damtype))
		if(SHIELD_ABSORBED)
			flash_adjacent_segments(round(damage/10)) // Nice visual effect only.
			return
		if(SHIELD_BREACHED_MINOR)
			fail_adjacent_segments(rand(1, 3), hitby)
			return
		if(SHIELD_BREACHED_MAJOR)
			fail_adjacent_segments(rand(2, 5), hitby)
			return
		if(SHIELD_BREACHED_CRITICAL)
			fail_adjacent_segments(rand(4, 8), hitby)
			return
		if(SHIELD_BREACHED_FAILURE)
			fail_adjacent_segments(rand(8, 16), hitby)
			return

/// Packet sink. A segment has no integrity of its own: hits drain its
/// generator's shared energy (deal_shield_damage) by shield damage type.
/// take_damage() keeps its (damage, SHIELD_DAMTYPE_*, hitby) form for this sink
/// and for fire and projectiles.
/obj/effect/shield/damage_sink(datum/damage_packet/packet)
	if(QDELETED(src) || disabled_for)
		return 0
	var/list/amounts /*: list(num) */ = packet.amounts
	var/physical = amounts[DAMAGE_BLUNT] + amounts[DAMAGE_SHARP] + amounts[DAMAGE_PIERCE] + amounts[DAMAGE_BLAST]
	var/heat = amounts[DAMAGE_THERMAL] + amounts[DAMAGE_COLD]
	var/electromagnetic = amounts[DAMAGE_SHOCK] + amounts[DAMAGE_IONIC]
	if(physical > 0)
		take_damage(physical, SHIELD_DAMTYPE_PHYSICAL, packet.source)
	if(heat > 0 && !QDELETED(src))
		take_damage(heat, SHIELD_DAMTYPE_HEAT, packet.source)
	if(electromagnetic > 0 && !QDELETED(src))
		take_damage(electromagnetic, SHIELD_DAMTYPE_EM, packet.source)
	return physical + heat + electromagnetic

// As we have various shield modes, this handles whether specific things can pass or not.
/obj/effect/shield/CanPass(atom/movable/mover, turf/target)
	// Somehow we don't have a generator. This shouldn't happen. Delete the shield.
	if(!gen())
		consume(src)
		return 1

	if(disabled_for || diffused_for)
		return 1

	if(mover)
		return mover.can_pass_shield(gen())
	return 1

/obj/effect/shield/proc/set_can_atmos_pass(new_value as num) as null
	if(new_value == can_atmos_pass)
		return
	can_atmos_pass = new_value
	tracked_changed(src, nameof(can_atmos_pass))
	update_nearby_tiles() //Force ZAS update

// EMP. It may seem weak but keep in mind that multiple shield segments are likely to be affected.

/obj/effect/shield/proc/shield_emp_drain(datum/notice/hit/emp/A) as null
	var/datum/notice/hit/emp/N = A
	var/datum/damage_packet/packet = N.packet
	if(disabled_for)
		return
	deal_damage(DAMAGE_IONIC, emp_ionic_damage(packet.severity) * 0.45, flags = DAMAGE_PACKET_SILENT)

// Explosions
/// A blast lands on the shield by its own scale (instead of the blast packet).
/obj/effect/shield/proc/shield_blast_drain(datum/act/hit/explosion/A) as num
	var/datum/damage_packet/packet = A.packet
	if(!disabled_for)
		deal_damage(DAMAGE_BLAST, rand(10,15) / packet.severity, flags = DAMAGE_PACKET_SILENT)
	return OP_OK

// Fire
/// Overheating: fire drains the shield.
/obj/effect/shield/apply_heat_damage(amount as num)
	if(!disabled_for)
		take_damage(amount, SHIELD_DAMTYPE_HEAT)

// Projectiles
/obj/effect/shield/bullet_act(obj/item/projectile/proj)
	if(proj.obj_damage_type() == BURN)
		take_damage(proj.get_structure_damage(), SHIELD_DAMTYPE_HEAT)
	else if (proj.obj_damage_type() == BRUTE)
		take_damage(proj.get_structure_damage(), SHIELD_DAMTYPE_PHYSICAL)
	else //TODO - This will never happen because of get_structure_damage() only returning values for BRUTE and BURN damage types
		take_damage(proj.get_structure_damage(), SHIELD_DAMTYPE_EM)

/// Old attackby: attacks with hand tools, blocked by the Hyperkinetic flag (afterattack still follows, as before).
/obj/effect/shield/proc/interaction_hit_shield(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/held = A.held
	var/obj/item/I = held
	user.setClickCooldown(DEFAULT_ATTACK_COOLDOWN)
	user.do_attack_animation(src)

	if(gen().check_flag(MODEFLAG_HYPERKINETIC))
		act_message(user, src, others = span_danger("%U% hits %T% with %I%!"), item = I)
		if(I.obj_damage_type() == BURN)
			take_damage(combat_of(I).force, SHIELD_DAMTYPE_HEAT)
		else if (I.obj_damage_type() == BRUTE)
			take_damage(combat_of(I).force, SHIELD_DAMTYPE_PHYSICAL)
		else
			take_damage(combat_of(I).force, SHIELD_DAMTYPE_EM)
	else
		act_message(user, src, others = span_danger("%U% tries to attack %T% with %I%, but it passes through!"), item = I)
	return OP_PASS

// Special treatment for meteors because they would otherwise penetrate right through the shield.
/// The bump notice: `mover` walked into it (was Bumped()).
/obj/effect/shield/proc/bumped_by(datum/notice/bumped/bump_act) as num
	var/datum/notice/bumped/N = bump_act
	var/atom/movable/mover = N.bumper
	if(!gen())
		consume(src)
		return 0
	mover.shield_impact(src)
	return

// Meteors call this instad of Bumped for some reason
/obj/effect/shield/handle_meteor_impact(obj/effect/meteor/meteor)
	meteor.shield_impact(src)
	return !QDELETED(meteor) // If it was stopped it will have been deleted

/obj/effect/shield/proc/overcharge_shock(mob/living/M) as null
	M.injure(INJURY_ELECTRIC, rand(20, 40), null, src)
	M.status_at_least(STAT_WEAKENED, 5)
	to_chat(M, span_danger("As you come into contact with \the [src] a surge of energy paralyses you!"), type = MESSAGE_TYPE_WARNING)
	take_damage(10, SHIELD_DAMTYPE_EM)

// Called when a flag is toggled. Can be used to add on-toggle behavior, such as visual changes.
/obj/effect/shield/proc/flags_updated() as null
	if(!gen())
		consume(src)
		return

	// Update airflow - If atmospheric we block air as long as we're enabled (density works for this)
	set_can_atmos_pass(gen().check_flag(MODEFLAG_ATMOSPHERIC) ? ATMOS_PASS_DENSITY : ATMOS_PASS_YES)
	update_visuals()
	update_explosion_resistance()

/obj/effect/shield/proc/update_explosion_resistance() as null
	if(gen() && gen().check_flag(MODEFLAG_HYPERKINETIC))
		set_explosion_resistance(INFINITY)
	else
		set_explosion_resistance(0)

//
// Visual effect of shield taking impact
//
/obj/effect/temp_visual/shield_impact_effect
	name = "shield impact"
	icon = 'icons/obj/machines/shielding_vr.dmi'
	icon_state = "shield_impact"
	plane = MOB_PLANE
	layer = ABOVE_MOB_LAYER
	duration = 2 SECONDS
	randomdir = FALSE

//
// Shield collision checks below
//

// Called only if shield is active/not destroyed etc.
/atom/movable/proc/can_pass_shield(obj/machinery/power/shield_generator/gen) as num
	return 1

// Other mobs
/mob/living/can_pass_shield(obj/machinery/power/shield_generator/gen)
	return !gen.check_flag(MODEFLAG_NONHUMANS)

// Human mobs
/mob/living/carbon/human/can_pass_shield(obj/machinery/power/shield_generator/gen)
	if(HAS_SYNTHETIC_BIOLOGY(src))
		return !gen.check_flag(MODEFLAG_ANORGANIC)
	return !gen.check_flag(MODEFLAG_HUMANOIDS)

// Silicon mobs
/mob/living/silicon/can_pass_shield(obj/machinery/power/shield_generator/gen)
	return !gen.check_flag(MODEFLAG_ANORGANIC)

// Generic objects. Also applies to bullets and meteors.
/obj/can_pass_shield(obj/machinery/power/shield_generator/gen)
	return !gen.check_flag(MODEFLAG_HYPERKINETIC)

// Beams
/obj/item/projectile/beam/can_pass_shield(obj/machinery/power/shield_generator/gen)
	return !gen.check_flag(MODEFLAG_PHOTONIC)

// Shield on-impact logic here. This is called only if the object is actually blocked by the field (can_pass_shield applies first)
/atom/movable/proc/shield_impact(obj/effect/shield/S) as null
	return

/mob/living/shield_impact(obj/effect/shield/S)
	if(!S.gen().check_flag(MODEFLAG_OVERCHARGE))
		return
	S.overcharge_shock(src)

/obj/effect/meteor/shield_impact(obj/effect/shield/S)
	if(!S.gen().check_flag(MODEFLAG_HYPERKINETIC))
		return
	S.take_damage(get_shield_damage(), SHIELD_DAMTYPE_PHYSICAL, src)
	visible_message(span_danger("\The [src] breaks into dust!"), chat_type = MESSAGE_TYPE_WARNING)
	make_debris()
	destroyed(src, null, BRUTE)

/// Owning generator (a relation view: it reads null once the target is deleted).
/obj/effect/shield/proc/gen() as /obj/machinery/power/shield_generator
	return gen
