// Small creatures that will embed themselves in unsuspecting victim's bodies, drink their blood, and/or eat their organs. Steals some things from borers.

/// A leech doses its host once a demand is at least this urgent (_band_rank).
#define LEECH_TREAT_URGENCY 2

/datum/category_item/catalogue/fauna/iceleech
	name = "Sivian Fauna - River Leech"
	desc = "Classification: S Hirudinea phorus \
	<br><br>\
	An incredibly dangerous species of worm phorogenically mutated from a Sivian river leech, \
	believed to have resulted from corporate mining in the Ullran Expanse; these accusations are \
	unfounded, however speculation remains.\
	<br>\
	The creatures' heads hold four long prehensile tendrils surrounding a central beak, which are \
	used as locomotive and grappling appendages. Each is capped in a hollow tooth, capable of pumping \
	chemicals into an unsuspecting host. \
	<br>\
	The rear half of the creature is entirely musculature, capped with a sharp, arrowhead-shaped fin."
	value = CATALOGUER_REWARD_MEDIUM

/mob/living/simple_mob/animal/sif/leech
	name = "river leech"
	desc = "What appears to be an oversized leech."
	tt_desc = "S Hirudinea phorus"


	icon_state = "leech"
	item_state = "brainslug"
	icon_living = "leech"
	icon_dead = "leech_dead"
	icon = 'icons/mob/animal.dmi'

	density = FALSE	// Non-dense, so things can pass over them.

	status_flags = CANPUSH
	pass_flags = PASSTABLE
	minbodytemp = 175
	endurance = 100


	special_attack_min_range = 0
	special_attack_max_range = 1

	var/obj/item/organ/external/host_bodypart	// Where in the body we are infesting.
	var/docile = FALSE as num
	var/chemicals = 0 as num
	var/max_chemicals = 400 as num
	var/static/list/bodypart_targets = list(BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_TORSO,BP_GROIN,BP_HEAD) //: list(text)
	var/infest_target = BP_TORSO as text	// The currently chosen bodypart to infest.
	var/mob/living/carbon/host		// Our humble host.
	var/static/list/produceable_chemicals = list(REAGENT_ID_INAPROVALINE,REAGENT_ID_ANTITOXIN,REAGENT_ID_ALKYSINE,REAGENT_ID_BICARIDINE,REAGENT_ID_TRAMADOL,REAGENT_ID_KELOTANE,REAGENT_ID_LEPORAZINE,REAGENT_ID_IRON,REAGENT_ID_PHORON,REAGENT_ID_CONDENSEDCAPSAICINV,REAGENT_ID_FROSTOIL) //: list(text)
	var/randomized_reagent = REAGENT_ID_IRON as text	// The reagent chosen at random to be produced, if there's no one piloting the worm.
	var/passive_reagent = REAGENT_ID_PARACETAMOL as text	// Reagent passively produced by the leech. Should usually be a painkiller.

	var/feeding_delay = 30 SECONDS as num	// How long do we have to wait to bite our host's organs?
	COOLDOWN_DECLARE(feeding_cooldown)


	holder_type = /obj/item/holder/leech

	movement_cooldown = -2
	aquatic_movement = -2

	melee_damage_lower = 1
	melee_damage_upper = 5
	attack_armor_pen = 15
	attack_injury_kind = INJURY_PIERCE
	attacktext = list("nipped", "bit", "pinched")

	organ_names = /datum/decl/mob_organ_names/leech



/mob/living/simple_mob/animal/sif/leech/IIsAlly(mob/living/L)
	. = ..()

	if(!istype(L, /mob/living/carbon/human))
		return .
	var/mob/living/carbon/human/H = L

	if(istype(L?.buckled_to(), /obj/vehicle) || get_hovering(L) || L.flying) // Ignore people get_hovering(src) or on boats.
		return TRUE

	if(!.)
		var/has_organ = FALSE
		var/obj/item/held_item = H.get_active_hand()
		if(istype(held_item, /obj/item/organ/internal))
			var/obj/item/organ/internal/O = held_item
			if(!O.is_robotic() && !(O.status & ORGAN_DEAD))
				has_organ = TRUE
		return has_organ

/datum/say_list/leech
	speak = list("...", "Sss..", ". . .","Gss..")
	emote_see = list("vibrates","looks around", "stares", "extends a proboscis")
	emote_hear = list("chitters", "clicks", "gurgles")

CAPABILITIES(/mob/living/simple_mob/animal/sif/leech)
	configure(atom_rules(armor_spec = "melee=10;bullet=15;laser=-10;bomb=10;bio=100;rad=100", catalogue_data = list(/datum/category_item/catalogue/fauna/iceleech)))
	op("feed_on_organ", menu(button = "Feed on Organ", desc = "Extend probosci to feed on a piece of your host's organs."), label("Feed on Organ"), needs(req_self(), req(PROC_REF(awake_ready))), then(PROC_REF(feed_on_organ_op)))
	op("medicate_host", menu(button = "Produce Chemicals (50)", bind = "ability_medicate_host", desc = "Inject your host with possibly beneficial chemicals, to keep the blood flowing."), label("Produce Chemicals (50)"), needs(req_self(), req(PROC_REF(medicate_host_ready))), then(PROC_REF(medicate_host_op)))
	op("inject_victim", menu(button = "Incapacitate Potential Host", bind = "ability_inject_victim", desc = "Inject an organic host with an incredibly painful mixture of chemicals."), label("Incapacitate Potential Host"), needs(req_self(), req(PROC_REF(awake_ready))), then(PROC_REF(inject_victim_op)))
	op("uninfest", menu(button = "Uninfest", desc = "Leave your current host."), label("Uninfest"), needs(req_self(), req(PROC_REF(awake_ready))), then(PROC_REF(uninfest_op)))
	op("infest_host", menu(button = "Infest", bind = "ability_infest_host", desc = "Infest a suitable humanoid host."), label("Infest"), needs(req_self(), req(PROC_REF(awake_ready))), then(PROC_REF(infest_op)))
	configure(mob_rules(faction = FACTION_LEECH))
	configure(living_rules(say_list_type = /datum/say_list/leech, use_modern_ai = TRUE))
	configure(mob_rules(universal_understand = 1))
	ref_one(nameof(host_bodypart), /obj/item/organ/external)
	ref_one(nameof(host), /mob/living/carbon)
	after_init(0, then(PROC_REF(leech_pest_ready)))
	immune_to_incapacitation()
	op("infest", ai(), reach(REACH_RANGE(1)), needs(req_conscious()), wait(0.2 SECONDS), then(PROC_REF(do_infest_leech_done)), on_interrupt(PROC_REF(do_infest_leech_failed)))
	verb_entry(/mob/living/proc/ventcrawl)
	verb_entry(/mob/living/proc/hide)

/mob/living/simple_mob/animal/sif/leech/proc/leech_pest_ready(datum/act/timer/A) as null


	add_trait(src, TRAIT_AMBIENT_PEST_MOB, ROUNDSTART_TRAIT)

/mob/living/simple_mob/animal/sif/leech/get_status_tab_items()
	. = ..()
	. += "Chemicals: [chemicals]"

/mob/living/simple_mob/animal/sif/leech/do_special_attack(atom/A, stance as num|text)
	. = TRUE
	if(istype(A, /mob/living/carbon))
		switch(stance)
			if(I_DISARM) // Poison
				ai_busy_begin()
				poison_inject(src, A)
				ai_busy_end()
			if(I_GRAB) // Infesting!
				ai_busy_begin()
				do_infest(src, A)
				ai_busy_end()

/mob/living/simple_mob/animal/sif/leech/life_special(datum/seq_frame/life/F)
	if(prob(5))
		src.randomized_reagent = pick(src.produceable_chemicals)

	var/turf/T = get_turf(src)
	if(istype(T, /turf/simulated/floor/water) && src.loc == T && !src.stat)	// Are we sitting in water, and alive?
		set_alpha(max(5, src.alpha - 10))
		if(src.chemicals + 1 < src.max_chemicals / 3)
			set_chemicals(src.chemicals + 1)
	else
		set_alpha(min(255, src.alpha + 20))

	if(!src.client && !src.host)
		src.infest_target = pick(src.bodypart_targets)

	if(src.host && !src.stat && !src.host.stat)
		if(src.ai_brain)
			src.ai_brain.set_attack_on_sight(FALSE)
			src.ai_brain.lose_target()
		set_alpha(5)
		if(src.host.reagents.has_reagent(REAGENT_ID_CORDRADAXON) && !src.docile)	// Overwhelms the leech with food.
			var/message = "We feel the rush of cardiac pluripotent cells in your host's blood, lulling us into docility."
			to_chat(src, span_warning(message))
			set_docile(TRUE)
			if(src.chemicals + 5 <= src.max_chemicals)
				set_chemicals(src.chemicals + 5)

		else if(src.docile)
			var/message = "We shake off our lethargy as the pluripotent cell count declines in our host's blood."
			to_chat(src, span_notice(message))
			set_docile(FALSE)

		if(!src.host.reagents.has_reagent(src.passive_reagent))
			src.host.reagents.add_reagent(src.passive_reagent, 5)
			set_chemicals(src.chemicals - 3)

		if(!src.docile && ishuman(src.host) && src.chemicals < src.max_chemicals)
			var/mob/living/carbon/human/H = src.host
			H.remove_blood(H.blood_share(1))
			if(!H.reagents.has_reagent(REAGENT_ID_INAPROVALINE))
				H.reagents.add_reagent(REAGENT_ID_INAPROVALINE, 1)
			set_chemicals(src.chemicals + 2)

		if(!src.client && !src.docile)	// Automatic 'AI' to manage damage levels.
			// The leech lives in its host: it senses every affliction (no profile).
			var/list/demand /*: list(text = null|text) */ = src.host.treatment_demand()
			if(demand_urgency(demand, list(TREAT_TISSUE_REPAIR, TREAT_HEMOSTATIC)) >= LEECH_TREAT_URGENCY && src.chemicals > 50)
				src.host.reagents.add_reagent(REAGENT_ID_BICARIDINE, 5)
				set_chemicals(src.chemicals - 30)

			if(demand_urgency(demand, list(TREAT_ANTITOXIN)) >= LEECH_TREAT_URGENCY && src.chemicals > 50)
				var/randomchem = pickweight(list(REAGENT_ID_TRAMADOL = 7, REAGENT_ID_ANTITOXIN = 15, REAGENT_ID_FROSTOIL = 3))
				src.host.reagents.add_reagent(randomchem, 5)
				set_chemicals(src.chemicals - 50)

			if(demand_urgency(demand, list(TREAT_BURN_CARE)) >= LEECH_TREAT_URGENCY && src.chemicals > 50)
				src.host.reagents.add_reagent(REAGENT_ID_KELOTANE, 5)
				src.host.reagents.add_reagent(REAGENT_ID_LEPORAZINE, 2)
				set_chemicals(src.chemicals - 50)

			if(demand_urgency(demand, list(TREAT_OXYGENATION)) >= LEECH_TREAT_URGENCY && src.chemicals > 50)
				src.host.reagents.add_reagent(REAGENT_ID_IRON, 10)
				set_chemicals(src.chemicals - 40)

			if(demand?[TREAT_NEURAL_REPAIR] && src.chemicals > 100)
				src.host.reagents.add_reagent(REAGENT_ID_ALKYSINE, 5)
				src.host.reagents.add_reagent(REAGENT_ID_TRAMADOL, 3)
				set_chemicals(src.chemicals - 100)

			if(prob(30) && src.chemicals > 50)
				src.inject_meds(src.randomized_reagent)

			var/heartless_mod = 0
			if(ishuman(src.host))	// Species without hearts mean the worm gets hungry faster, if AI controlled.
				var/mob/living/carbon/human/H = src.host
				if(!H.species.has_organ[O_HEART])
					heartless_mod = 1

			if(prob(15 + (20 * heartless_mod)))
				src.feed_on_random_organ()
	//legacy else-clause emptied (was ai_holder reset).
	if(src.host && src.host.stat == DEAD && istype(get_turf(src.host), /turf/simulated/floor/water))
		src.leave_host()

/// The leech is too tired for its menu abilities while docile.
/mob/living/simple_mob/animal/sif/leech/proc/awake_ready(datum/act/op/A) as text
	return docile ? span_alium("We are too tired to do this...") : null

/mob/living/simple_mob/animal/sif/leech/proc/medicate_host_ready(datum/act/op/A) as text
	if(docile)
		return span_alium("We are too tired to do this...")
	return (!host || chemicals <= 50) ? span_alien("We cannot produce any chemicals right now.") : null

/mob/living/simple_mob/animal/sif/leech/proc/infest() as null
	do_infest(src)

/mob/living/simple_mob/animal/sif/leech/proc/infest_op(datum/act/op/A) as null
	infest()

/mob/living/simple_mob/animal/sif/leech/proc/do_infest(mob/living/user, mob/living/target = null) as null
	if(host)
		to_chat(user, span_alien("We are already within a host."))
		return

	if(stat)
		to_chat(user, span_warning("We cannot infest a target in your current state."))
		return

	var/mob/living/carbon/M = target

	if(!M && src.client)
		var/list/choices /*: list(/mob/living/carbon) */ = list()
		for(var/mob/living/carbon/C in exterior_seen(1,src))
			if(src.Adjacent(C))
				choices += C

		if(!choices.len)
			to_chat(user, span_warning("There are no viable hosts within range..."))
			return

		open_request(src, /datum/prompt/choice, PROC_REF(infest_target_answered), answerer = src, title = "Target Choice", question = "Who do we wish to infest?", choices = choices, ask_flags = ASK_CONSCIOUS, timeout = 0)
		return
	infest_target_chosen(user, M)

/mob/living/simple_mob/animal/sif/leech/proc/infest_target_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	infest_target_chosen(A.request.answerer, A.answer.value)

/mob/living/simple_mob/animal/sif/leech/proc/infest_target_chosen(mob/living/user, mob/living/carbon/M) as num
	if(!M || host) return

	if(!(src.Adjacent(M))) return

	if(!istype(M) || HAS_SYNTHETIC_BIOLOGY(M))
		to_chat(user, "\The [M] cannot be infested.")
		return

	if(ishuman(M))
		var/mob/living/carbon/human/H = M

		var/obj/item/organ/external/E = H.organs_by_name[infest_target]
		if(!E || E.is_stump() || E.is_robotic())
			to_chat(src,"\The [H] does not have an infestable [infest_target]!")
			return

		if(H.body.worn_armor(E.body_part, MELEE) >= 20 + attack_armor_pen)
			to_chat(user, span_notice("We cannot get through that host's protective gear."))
			return

	perform_op(src, M, "infest", null, ORIGIN_AI, AUTH_AI)
	return TRUE

/// The end of the leech's "infest" op: it burrows into its target.
/mob/living/simple_mob/animal/sif/leech/proc/do_infest_leech_done(datum/act/op/A) as null
	var/mob/living/user = src
	var/mob/living/carbon/M = A.target

	if(!M || !src)
		return

	if(M in exterior_seen(1, src))
		to_chat(user,span_alien("We burrow into [M]'s flesh."))
		if(!M.stat)
			to_chat(M, span_critical("You feel a sharp pain as something digs into your flesh!"))

		rel_set(src, nameof(host), M)
		src.forceMove(M)
		if(ai_brain)
			ai_brain.set_attack_on_sight(FALSE)
			ai_brain.lose_target()

		if(ishuman(M))
			var/mob/living/carbon/human/H = M
			rel_set(src, nameof(host_bodypart), H.get_organ(infest_target))
			rel_add(host_bodypart, nameof(host_bodypart.implants), src)

		return
	else
		to_chat(user, span_notice("They are no longer in range."))
		return

/// The "infest" op was interrupted: the target or the leech moved.
/mob/living/simple_mob/animal/sif/leech/proc/do_infest_leech_failed(datum/act/op/A) as null
	to_chat(src, span_notice("As [A.target] moves away, we are dislodged and fall to the ground."))
	return

/mob/living/simple_mob/animal/sif/leech/proc/uninfest() as null
	leave_host()

/mob/living/simple_mob/animal/sif/leech/proc/uninfest_op(datum/act/op/A) as null
	uninfest()

/mob/living/simple_mob/animal/sif/leech/proc/leave_host() as null
	if(!host)
		return

	if(host_bodypart)
		rel_remove(host_bodypart, nameof(host_bodypart.implants), src)
		rel_clear(src, nameof(host_bodypart))

	forceMove(get_turf(host))

	rel_clear(src, nameof(host))

/mob/living/simple_mob/animal/sif/leech/proc/inject_victim() as null
	var/mob/living/carbon/M
	if(src.client)
		var/list/choices /*: list(/mob/living/carbon) */ = list()
		for(var/mob/living/carbon/C in exterior_seen(1,src))
			if(src.Adjacent(C))
				choices += C

		if(!choices.len)
			to_chat(src, span_warning("There are no viable hosts within range..."))
			return

		open_request(src, /datum/prompt/choice, PROC_REF(poison_inject_answered), answerer = src, title = "Target Choice", question = "Who do we wish to inject?", choices = choices, ask_flags = ASK_CONSCIOUS, timeout = 0)
		return

	if(!M || stat)
		return

	poison_inject(src, M)

/mob/living/simple_mob/animal/sif/leech/proc/inject_victim_op(datum/act/op/A) as null
	inject_victim()

/mob/living/simple_mob/animal/sif/leech/proc/poison_inject_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	poison_inject(A.request.answerer, A.answer.value)

/mob/living/simple_mob/animal/sif/leech/proc/poison_inject(mob/living/user, mob/living/carbon/L) as null
	if(!L || !Adjacent(L) || stat)
		return

	var/mob/living/carbon/human/H = L

	if(!istype(H) || HAS_SYNTHETIC_BIOLOGY(H))
		to_chat(user, span_warning("You cannot inject this target..."))
		return

	var/obj/item/organ/external/E = H.organs_by_name[infest_target]
	if(!E || E.is_stump() || E.is_robotic())
		to_chat(src,"\The [H] does not have an infestable [infest_target]!")
		return

	if(H.body.worn_armor(E.body_part, MELEE) >= 40 + attack_armor_pen)
		to_chat(user, span_notice("You cannot get through that host's protective gear."))
		return

	H.lingering_poison(0.75, 15 SECONDS, src, TRUE)
	H.status_at_least(STAT_PARALYZED, 4)

/mob/living/simple_mob/animal/sif/leech/proc/medicate_host() as null
	if(host)
		open_request(src, /datum/prompt/choice, PROC_REF(meds_chosen), answerer = src, title = "Chemicals", question = "Select a chemical to produce.", choices = produceable_chemicals, timeout = 0)

/mob/living/simple_mob/animal/sif/leech/proc/medicate_host_op(datum/act/op/A) as null
	medicate_host()

/mob/living/simple_mob/animal/sif/leech/proc/meds_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/chem = A.answer.value
	if(chemicals > 50 && !docile)
		inject_meds(chem)

/mob/living/simple_mob/animal/sif/leech/proc/inject_meds(chem as text) as null
	if(host)
		set_chemicals(max(1, chemicals - 50))
		host.reagents.add_reagent(chem, 5)
		to_chat(src, span_alien("We injected \the [host] with five units of [chem]."))

/mob/living/simple_mob/animal/sif/leech/proc/feed_on_organ() as null
	if(host && COOLDOWN_FINISHED(src, feeding_cooldown))
		var/list/host_internal_organs /*: list(/obj/item/organ) */ = host.internal_organ_list()

		for(var/obj/item/organ/internal/O in host_internal_organs)	// Remove organs with maximum damage.
			if(O.damage >= O.max_damage)
				host_internal_organs -= O

		if(client)
			// The old list prompt opened nothing for an empty list, without a cancellation message.
			if(length(host_internal_organs))
				open_request(src, /datum/prompt/choice/leech_feed_organ, PROC_REF(feed_organ_chosen), answerer = src, choices = host_internal_organs)
			return

		if(length(host_internal_organs))
			bite_organ(pick(host_internal_organs))

	else
		to_chat(src, span_warning("We cannot feed now."))

/mob/living/simple_mob/animal/sif/leech/proc/feed_on_organ_op(datum/act/op/A) as null
	feed_on_organ()

/datum/prompt/choice/leech_feed_organ
	timeout = 0
	title = "Organs"
	question = "Select an organ to feed on."

/mob/living/simple_mob/animal/sif/leech/proc/feed_organ_chosen(datum/act/request/A) as null
	if(!A.answer)
		var/datum/request/R = A.request
		if(R.outcome == REQ_CANCELLED && isnull(R.value))
			to_chat(src, span_alien("We decide not to feed."))
		return
	var/obj/item/organ/internal/target = A.answer.value
	if(QDELETED(target))
		return
	if(host && target.owner == host && !docile && COOLDOWN_FINISHED(src, feeding_cooldown))
		bite_organ(target)

/// Feeds on an organ of the host without asking (the leech's own Life): never sleeps.
/mob/living/simple_mob/animal/sif/leech/proc/feed_on_random_organ() as null
	if(docile || !host || !COOLDOWN_FINISHED(src, feeding_cooldown))
		return
	var/list/organs /*: list(/obj/item/organ/internal) */ = list()
	for(var/obj/item/organ/internal/O in host.internal_organ_list())
		if(O.damage < O.max_damage)
			organs += O
	if(length(organs))
		bite_organ(pick(organs))

/mob/living/simple_mob/animal/sif/leech/proc/bite_organ(obj/item/organ/internal/O) as null
	COOLDOWN_START(src, feeding_cooldown, feeding_delay)

	if(O)
		to_chat(src, span_alien("We feed on [O]."))
		O.owner?.injure(INJURY_PIERCE, 2, O, src, flags = prob(10) ? INJURE_SILENT : NONE)
		set_chemicals(min(max_chemicals, chemicals + 60))
		host.apply_body_effect(/datum/body_effect/grievous_wounds, 60 SECONDS)
		mend(TREAT_TISSUE_REPAIR, rand(10,60))
		mend(TREAT_BURN_CARE, rand(10,60))

/datum/decl/mob_organ_names/leech
TYPE_TABLE(/datum/decl/mob_organ_names/leech, mob_organ_hit_zones, list("mouthparts", "central segment", "tail segment"))

#undef LEECH_TREAT_URGENCY

