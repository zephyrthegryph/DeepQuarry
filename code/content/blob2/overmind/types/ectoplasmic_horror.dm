// A blob that drains energy from nearby mobs in order to fuel itself, and 'negates' some attacks extradimensionally.
/datum/blob_type/ectoplasmic_horror
	name = "ectoplasmic horror"
	desc = "A disgusting translucent slime that feels out of place."
	ai_desc = "dodging"
	effect_desc = "Drains energy from nearby life-forms in order to expand itself. Weak to all damage."
	difficulty = BLOB_DIFFICULTY_MEDIUM
	color = "#72109eaa"
	complementary_color = "#1a9de8"
	injury_kind = INJURY_PAIN
	damage_lower = 10
	damage_upper = 30
	brute_multiplier = 1.5
	burn_multiplier = 1.5
	spread_modifier = 0.9
	ai_aggressiveness = 50
	attack_message = "The horror strikes you"
	attack_message_living = ", and you feel a wave of exhaustion"
	attack_message_synth = ", and your systems begin to slow"
	attack_verb = "strikes"
	can_build_factories = TRUE
	factory_type = /obj/structure/blob/factory/sluggish
	spore_type = /mob/living/simple_mob/blob/spore/weak

	var/list/active_beams //: list(/datum/beam)

/datum/blob_type/ectoplasmic_horror/on_pulse(obj/structure/blob/B)
	if(B.type == /obj/structure/blob && (locate_in_list(exterior_oview(2, get_turf(B)), /obj/structure/blob/node)))
		B.visible_message(span_alien("The [name] quakes, before hardening."))
		replace_with(B, /obj/structure/blob/shield, B.overmind)

	if(istype(B, /obj/structure/blob/factory))
		listclearnulls(active_beams)
		var/atom/movable/beam_origin = B
		for(var/mob/living/L in exterior_oview(world.view, B))
			if(L.stat == DEAD || mob_rules_of(L).faction == faction)
				continue
			if(prob(5))
				var/beamtarget_exists = FALSE

				if(length(active_beams))
					for(var/datum/beam/Beam in active_beams)
						if(Beam.target() == L)
							beamtarget_exists = TRUE
							break

				if(!beamtarget_exists && GetAnomalySusceptibility(L) >= 0.5)
					B.visible_message(span_danger("\The [B] lashes out at \the [L]!"))
					var/datum/beam/drain_beam = beam_origin.Beam(L, icon_state = "drain_life", time = 10 SECONDS)
					rel_add(src, nameof(active_beams), drain_beam)
					after(B, 9 SECONDS, TYPE_PROC_REF(/obj/structure/blob, ectoplasm_siphon), with = list(L, drain_beam), key = "siphon:[REF(drain_beam)]")

/datum/blob_type/ectoplasmic_horror/on_received_damage(obj/structure/blob/B, damage as num, damage_type as text)
	if(prob(round(damage * 0.5)))
		B.visible_message(span_alien("\The [B] shimmers, distorting through some unseen dimension."))
		var/initial_alpha = B.alpha
		animate(B,alpha = initial_alpha, alpha = 10, time = 10)
		animate(B,alpha = 10, alpha = initial_alpha, time = 10)
		return 0
	return ..()

/datum/blob_type/ectoplasmic_horror/on_chunk_tick(obj/item/blobcore_chunk/B)
	var/mob/living/carrier = B.get_carrier()

	if(!carrier)
		return

	var/list/nearby_mobs /*: list(/mob/living) */ = list()
	for(var/mob/living/L in exterior_oview(world.view, carrier))
		if(L.stat != DEAD)
			nearby_mobs |= L

	if(nearby_mobs.len)
		listclearnulls(active_beams)
		for(var/mob/living/L in nearby_mobs)
			if(L.stat == DEAD || mob_rules_of(L).faction == faction)
				continue
			if(prob(5))
				var/beamtarget_exists = FALSE

				if(length(active_beams))
					for(var/datum/beam/Beam in active_beams)
						if(Beam.target() == L)
							beamtarget_exists = TRUE
							break

				if(!beamtarget_exists && GetAnomalySusceptibility(L) >= 0.5)
					carrier.visible_message(span_danger("[icon2html(B,exterior_viewers(carrier))] \The [B] lashes out at \the [L]!"))
					var/datum/beam/drain_beam = carrier.Beam(L, icon_state = "drain_life", time = 10 SECONDS)
					rel_add(src, nameof(active_beams), drain_beam)
					after(B, 9 SECONDS, TYPE_PROC_REF(/obj/item/blobcore_chunk, chunk_siphon), with = list(carrier, L, drain_beam), key = "siphon:[REF(drain_beam)]")

/// The end of an ectoplasmic lash: the blob siphons energy through the beam.
/obj/structure/blob/proc/ectoplasm_siphon(mob/living/L, datum/beam/drain_beam) as null
	if(L && overmind)
		visible_message(span_alien("\The [src] siphons energy from \the [L]"))
		L.apply_body_effect(/datum/body_effect/berserk_exhaustion, 60 SECONDS)
		overmind.add_points(rand(10,30))
	spent(drain_beam, L)

/obj/item/blobcore_chunk/proc/chunk_siphon(mob/living/carrier, mob/living/L, datum/beam/drain_beam) as null
	var/obj/item/blobcore_chunk/B = src
	if(B && drain_beam)
		if(carrier && L)
			carrier.visible_message(span_alien("\The [B] siphons energy from \the [L]"))
			L.apply_body_effect(/datum/body_effect/berserk_exhaustion, 30 SECONDS)
			var/total_heal = 0

			if(carrier.injury_load(INJURY_CATEGORY_PHYSICAL))
				carrier.mend(TREAT_TISSUE_REPAIR, 5)
				total_heal += 5

			if(carrier.injury_load(INJURY_CATEGORY_THERMAL))
				carrier.mend(TREAT_BURN_CARE, 5)
				total_heal += 5

			if(carrier.injury_load(INJURY_CATEGORY_TOXIC))
				carrier.mend(TREAT_ANTITOXIN, 5)
				total_heal += 5

			if(carrier.oxygen_debt())
				carrier.mend(TREAT_OXYGENATION, 5)
				total_heal += 5

			if(carrier.injury_load(INJURY_CATEGORY_GENETIC))
				carrier.mend(TREAT_GENETIC_REPAIR, 5)
				total_heal += 5

			carrier.apply_body_effect(/datum/body_effect/berserk_exhaustion, total_heal SECONDS)
		if(!QDELETED(drain_beam))
			spent(drain_beam, L)

CAPABILITIES(/datum/blob_type/ectoplasmic_horror)
	ref_many(nameof(active_beams))
