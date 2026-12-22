/mob/living/simple_mob/mechanical/mecha/eclipse/proc/teleport_attack(atom/target, next_cycle as num, tele_miss) as num
	// Teleport attack.
	if(!target)
		to_chat(src, span_warning("There's nothing to teleport to."))
		return FALSE

	var/list/nearby_things /*: list(/atom) */ = exterior_range(tele_miss, target)
	var/list/valid_turfs /*: list(/turf) */ = list()

	// All this work to just go to a non-dense tile.
	for(var/turf/potential_turf in nearby_things)
		var/valid_turf = TRUE
		if(potential_turf.density)
			continue
		for(var/atom/movable/AM in potential_turf)
			if(AM.density)
				valid_turf = FALSE
		if(valid_turf)
			valid_turfs.Add(potential_turf)

	if(!(valid_turfs.len))
		to_chat(src, span_warning("There wasn't an unoccupied spot to teleport to."))
		return FALSE

	var/turf/target_turf = pick(valid_turfs)
	var/turf/T = get_turf(src)



	T.visible_message(span_warning("\The [src] vanishes!"))
	fx_sparks(T, 5)

	forceMove(target_turf)
	play_sfx(target_turf, SFX_EFFECTS_PHASEIN, 0.5)
	to_chat(src, span_notice("You teleport to \the [target_turf]."))

	target_turf.visible_message(span_warning("\The [src] appears!"))
	fx_sparks(target_turf, 5)
	attackcycle = next_cycle

/obj/effect/artillery_attack
	anchored = TRUE
	density = FALSE
	mouse_opacity = 0
	icon = 'icons/effects/effects.dmi'
	icon_state = "drop_marker"
	var/ammmotype = /obj/effect/falling_effect/callstrike_bomb //: path

CAPABILITIES(/obj/effect/artillery_attack)
	configure(movable_motion(unacidable = TRUE))
	after_init(PROC_REF(strike_delay), then(PROC_REF(spawner)))

/// The strike lands 2.5 to 3 seconds after the marker appears.
/obj/effect/artillery_attack/proc/strike_delay(datum/act/timer/A) as num
	return rand(2.5 SECONDS, 3 SECONDS)

/obj/effect/artillery_attack/proc/spawner(datum/act/timer/A) as null
	new ammmotype(src.loc)
	expire(0.7 SECONDS)

/obj/effect/falling_effect/callstrike_bomb
	falling_type = /obj/effect/callstrike
	crushing = FALSE

/obj/effect/callstrike
	anchored = TRUE
	density = FALSE
	mouse_opacity = 0
	icon ='icons/obj/guns/precursor/tyr.dmi'
	icon_state = "arti"

/obj/effect/callstrike/end_fall(crushing = FALSE as num)
	for(var/mob/living/L in contents_of(loc))
		var/target_zone = ran_zone()
		if(!L.injure(INJURY_BURN, 70, target_zone, src, flags = INJURE_ARMORED))
			break
	play_sfx(src, SFX_EFFECTS_CLANG2)
	expire(0.25 SECONDS)

/mob/living/simple_mob/mechanical/mecha/eclipse/proc/gravity_surge(atom/target, next_cycle as num, pull_radius, pull_strength as num) as null
	if(!target)
		return
	for(target in exterior_range(pull_radius, src))
		target.singularity_pull(src, pull_strength)
	attackcycle = next_cycle
