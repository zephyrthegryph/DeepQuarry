/mob/living/simple_mob/vox
	min_oxy = 0
	max_oxy = 0
	min_tox = 5
	max_tox = 0
	min_co2 = 0
	max_co2 = 5
	min_n2 = 0 //breathe N2
	max_n2 = 0


CAPABILITIES(/mob/living/simple_mob/vox)
	configure(living_rules(species_sounds = "Vox"))
	configure(mob_nature(pain_1p = list("shriek"), pain_3p = list("shrieks")))

/mob/living/simple_mob/vox/armalis
	name = "serpentine alien"
	real_name = "serpentine alien"
	desc = "A one-eyed, serpentine creature, half-machine, easily nine feet from tail to beak!"
	icon = 'icons/mob/vox.dmi'
	icon_state = "armalis"
	icon_living = "armalis"
	endurance = 500
	response_harm = "slashes at the"
	harm_intent_damage = 0
	melee_damage_lower = 30
	melee_damage_upper = 40
	attacktext = list("slammed its enormous claws into")
	movement_cooldown = 2
	attack_sound = SFX_WEAPONS_BLADESLICE
	status_flags = 0
	max_oxy = 0

	var/armour = null //: /obj/item|null
	var/amp = null //: /obj/item|null
	var/quills = 3 as num

/mob/living/simple_mob/vox/armalis

/mob/living/simple_mob/vox/armalis/on_death(gibbed as num)
	. = ..()
	var/turf/gloc = get_turf(loc)
	act_message(src, null, MSG_SELF(span_warning("You feel your body rupture!")), MSG_OTHERS(span_bolddanger("%U% shudders violently and explodes!")))
	gib()
	explosion(gloc, -1, -1, 3, 5)

/mob/living/simple_mob/vox/armalis/proc/fire_quill_ready(datum/act/op/A) /*returns: path*/
	return quills > 0 ? null : MSG(req_silent)

/mob/living/simple_mob/vox/armalis/proc/fire_quill_targets(datum/act/op/A) as /list /*returns: list(text = /mob)*/
	var/list/targets /*: list(text = /mob) */ = list()
	for(var/mob/candidate in exterior_oview(world.view, src))
		targets[candidate.name] = candidate
	return targets

/mob/living/simple_mob/vox/armalis/proc/fire_quill_op(datum/act/op/A) as null
	var/mob/target = fire_quill_targets(A)[A.step_value("target")]
	if(!target)
		return
	to_chat(src, span_warning("You launch a razor-sharp quill at [target]!"))
	for(var/mob/O in oviewers())
		if ((O.client && !( O.blinded )))
			to_chat(O, span_warning("[src] launches a razor-sharp quill at [target]!"))

	var/obj/item/arrow/quill/Q = new(loc)
	Q.add_fingerprint(ckey)
	Q.throw_at(target,10,30)
	set_quills(quills - 1)

	after(src, 10 SECONDS, PROC_REF(regrow_quill))

/mob/living/simple_mob/vox/armalis/proc/message_mob() as null
	var/datum/armalis_commune_review/review = new
	rel_set(review, nameof(review.actor), src)
	review.start()

/mob/living/simple_mob/vox/armalis/proc/message_mob_op(datum/act/op/A) as null
	message_mob()

/datum/armalis_commune_review
	parent_type = /datum/prompt_workflow
	var/mob/living/simple_mob/vox/armalis/actor
	/// The chosen mob's getmobs() name, resolved again after the text is entered.
	var/recipient //: json|path|/datum|/client|/file|list(/turf)|null

CAPABILITIES(/datum/armalis_commune_review)
	ref_one(nameof(actor), /mob/living/simple_mob/vox/armalis)

/datum/prompt/choice/armalis_commune_target
	timeout = 0
	title = "Speak to creature"
	question = "Select a creature!"

/datum/prompt/choice/armalis_commune_target/prepare(datum/act/A)
	choices = getmobs()
	return ..()

/datum/prompt/text/armalis_commune_text
	timeout = 0
	title = "Speak to creature"
	question = "What would you like to say?"

/datum/armalis_commune_review/proc/start() as null
	if(QDELETED(actor))
		retire()
		return
	var/datum/result/result = safe_call(PROC_REF(start_step))
	if(!result.ok)
		stack_trace("[type] start_step: [result.error]")
		retire()

/datum/armalis_commune_review/proc/start_step() as null
	open_request(src, /datum/prompt/choice/armalis_commune_target, PROC_REF(recipient_entered), answerer = actor, asker = actor)

/datum/armalis_commune_review/proc/run_review_step(step as text, datum/act/request/A) as null
	PROC_SLOT(step)
	if(!A.answer || QDELETED(actor))
		retire()
		return
	var/datum/result/result = safe_call(step, A)
	if(!result.ok)
		stack_trace("Armalis commune step [step]: [result.error]")
		retire()

/datum/armalis_commune_review/proc/recipient_entered(datum/act/request/A) as null
	run_review_step(PROC_REF(recipient_step), A)

/datum/armalis_commune_review/proc/recipient_step(datum/act/request/A) as null
	recipient = A.answer.value
	open_request(src, /datum/prompt/text/armalis_commune_text, PROC_REF(text_entered), answerer = actor, asker = actor)

/datum/armalis_commune_review/proc/text_entered(datum/act/request/A) as null
	run_review_step(PROC_REF(text_step), A)

/datum/armalis_commune_review/proc/text_step(datum/act/request/A) as null
	actor.message_mob_answered(recipient, A.answer.value)
	retire()

/mob/living/simple_mob/vox/armalis/proc/message_mob_answered(recipient, text as text) as null
	var/list/targets /*: list(text = /atom) */ = getmobs()
	var/mob/M = targets[recipient]
	if(!M)
		return

	if(istype(M, /mob/observer/dead) || M.stat == DEAD)
		to_chat(src, "Not even the armalis can speak to the dead.")
		return

	to_chat(M, span_notice("Like lead slabs crashing into the ocean, alien thoughts drop into your mind: [text]"))
	if(istype(M,/mob/living/carbon/human))
		var/mob/living/carbon/human/H = M
		if(H.species.name == "Vox")
			return
		to_chat(H, span_warning("Your nose begins to bleed..."))
		H.drip(H.blood_share(1))

CAPABILITIES(/mob/living/simple_mob/vox/armalis)
	op("fire_quill", menu(button = "Fire Quill", bind = "ability_fire_quill", desc = "Fires a viciously pointed quill at a high speed."), label("Fire quill"), needs(req_self(), req(PROC_REF(fire_quill_ready))), asks(/datum/prompt/choice, fields = list("question" = "Fire at whom?", "title" = "Fire quill", "choices" = computed(PROC_REF(fire_quill_targets)), "timeout" = 0), step = "target"), then(PROC_REF(fire_quill_op)))
	op("message_mob", menu(button = "Commune with Creature", desc = "Send a telepathic message to an unlucky recipient."), label("Commune with creature"), needs(req_self()), then(PROC_REF(message_mob_op)))
	configure(living_rules(delete_on_death = TRUE))
	configure(mob_kind(death_message = DEATHGASP_NO_MESSAGE))
	op("armalis_item", item(/obj/item), then(PROC_REF(armalis_interaction_item)))
	immune_to_incapacitation()

/// Old attackby: armour/amp fitting, and its own weapon resistance (never reaches the normal attack).
/mob/living/simple_mob/vox/armalis/proc/armalis_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/O = A.held
	. = OP_OK
	if(istype(O,/obj/item/vox/armalis_armour))
		user.drop_item(O)
		set_armour(O)
		movement_cooldown = 4
		set_endurance(endurance + 200)
		act_message(src, O, MSG_SELF(span_notice("You quickly outfit %U% in %T%.")), MSG_OTHERS(span_notice("%U% is quickly outfitted in %T% by [user].")))
		return
	if(istype(O,/obj/item/vox/armalis_amp))
		user.drop_item(O)
		set_amp(O)
		act_message(src, O, MSG_SELF(span_notice("You quickly outfit %U% in %T%.")), MSG_OTHERS(span_notice("%U% is quickly outfitted in %T% by [user].")))
		return

	set_base_attack_cooldown(5)
	if(combat_of(O).force)
		if(combat_of(O).force >= 25)
			var/damage = combat_of(O).force
			if (combat_of(O).injury_kind == INJURY_PAIN)
				damage = 0
			injure(combat_of(O).injury_kind, damage, null, O)
			for(var/mob/M in exterior_viewers(src, null))
				if ((M.client && !( M.blinded )))
					M.show_message(span_danger("[src] has been attacked with the [O] by [user]. "))
		else
			for(var/mob/M in exterior_viewers(src, null))
				if ((M.client && !( M.blinded )))
					M.show_message(span_danger("The [O] bounces harmlessly off of [src]. "))
	else
		to_chat(user, span_warning("This weapon is ineffective, it does no damage."))
		for(var/mob/M in exterior_viewers(src, null))
			if ((M.client && !( M.blinded )))
				M.show_message(span_warning("[user] gently taps [src] with the [O]. "))

/// The armour and the amplifier it has been fitted with.
/mob/living/simple_mob/vox/armalis/draw(datum/look/look)
	..()
	look.overlay(look_overlay_image('icons/mob/vox.dmi', "armour"), when = !!armour)
	look.overlay(look_overlay_image('icons/mob/vox.dmi', "amplifier"), when = !!amp)

/obj/item/vox/armalis_armour

	name = "strange armour"
	desc = "Hulking reinforced armour for something huge."
	icon = 'icons/inventory/suit/item.dmi'
	icon_state = "armalis_armour"
	item_state = "armalis_armour"

/obj/item/vox/armalis_amp

	name = "strange lenses"
	desc = "A series of metallic lenses and chains."
	icon = 'icons/inventory/head/item.dmi'
	icon_state = "amp"
	item_state = "amp"

/mob/living/simple_mob/vox/armalis/proc/regrow_quill() as null
	to_chat(src, span_warning("You feel a fresh quill slide into place."))
	set_quills(quills + 1)

/// Immune to incapacitation by nature (stun, weakness, paralysis).
