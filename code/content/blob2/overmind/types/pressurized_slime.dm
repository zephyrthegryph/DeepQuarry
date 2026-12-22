// A blob that slips and drowns you.
/datum/blob_type/pressurized_slime
	name = "pressurized slime"
	desc = "A large mass that seems to leak slippery fluid everywhere."
	ai_desc = "drowning"
	effect_desc = "Wets the floor when expanding and when hit. Tries to drown its enemies when attacking. It forces itself past internals. Resistant to burn damage."
	difficulty = BLOB_DIFFICULTY_HARD
	color = "#AAAABB"
	complementary_color = "#BBBBAA"
	injury_kind = INJURY_BLUNT
	damage_lower = 5
	damage_upper = 15
	brute_multiplier = 0.6
	burn_multiplier = 0.2
	spread_modifier = 0.4
	ai_aggressiveness = 75
	attack_message = "The slime splashes into you"
	attack_message_living = ", and you gasp for breath"
	attack_message_synth = ", and the fluid wears down on your components"
	attack_verb = "splashes"

/datum/blob_type/pressurized_slime/on_attack(obj/structure/blob/B, mob/living/victim, def_zone as text)
	victim.water_act(5)
	// Drowning: slime forced past internals floods the airway for a few seconds.
	victim.body?.add_restriction(B, STAT_AIRWAY, 0, 4 SECONDS)
	var/turf/simulated/T = get_turf(victim)
	if(T)
		T.wet_floor()

/datum/blob_type/pressurized_slime/on_received_damage(obj/structure/blob/B, damage as num, damage_type as text)
	wet_surroundings(B, damage)
	return ..()

/datum/blob_type/pressurized_slime/on_pulse(obj/structure/blob/B)
	var/turf/base_turf = get_turf(B)
	if(!istype(base_turf, /turf/simulated))
		return
	var/turf/simulated/T = base_turf
	T.wet_floor()

/datum/blob_type/pressurized_slime/on_death(obj/structure/blob/B)
	B.visible_message(span_danger("The blob ruptures, spraying the area with liquid!"))
	wet_surroundings(B, 50)

/datum/blob_type/pressurized_slime/proc/wet_surroundings(obj/structure/blob/B, probability = 50 as num) as null
	for(var/turf/simulated/T in exterior_range(1, get_turf(B)))
		if(prob(probability))
			T.wet_floor()
		for(var/atom/movable/AM in contents_of(T))
			AM.water_act(2)

/datum/blob_type/pressurized_slime/on_chunk_tick(obj/item/blobcore_chunk/B)
	wet_surroundings(B, 10)

/datum/blob_type/pressurized_slime/on_chunk_use(obj/item/blobcore_chunk/B, mob/living/user)	// Drenches you in water.
	if(user)
		user.adjust_wet_stacks(2.5)
		user.extinguish_mob()
