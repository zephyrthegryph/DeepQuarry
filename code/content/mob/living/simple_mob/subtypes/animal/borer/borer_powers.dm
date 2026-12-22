/**
 * Put a nearby target to sleep to allow for infestation.
 */
/mob/living/simple_mob/animal/borer/proc/knockout_victim_ready(datum/act/op/A) as text
	if(ELAPSED(src, used_dominate, CLOCK_WORLD) < 150)
		return span_warning("You cannot use that ability again so soon.")
	if(src?.borer_host())
		return span_warning("You cannot do that from within a host body.")
	return stat ? span_warning("You cannot do that in your current state.") : null

/mob/living/simple_mob/animal/borer/proc/knockout_victim() as null
	var/attack_range = 5
	var/list/choices /*: list(/mob/living/carbon/human) */ = list()
	for(var/mob/living/carbon/human/attackable in exterior_seen(attack_range,src))
		if(attackable.stat != DEAD && !attackable.has_brain_worms())
			choices += attackable
	if(ELAPSED(src, used_dominate, CLOCK_WORLD) < 150)
		to_chat(src, span_warning("You cannot use that ability again so soon."))
		return

	if(!choices.len)
		to_chat(src, span_notice("There are no viable targets within range..."))
		return
	if(choices.len > 1)
		open_request(src, /datum/prompt/choice, PROC_REF(knockout_target_chosen), answerer = src, title = "Target Choice", question = "Who do you wish to dominate?", choices = choices, ask_flags = ASK_CONSCIOUS, timeout = 0)
		return
	psychic_knockout(choices[1])

/mob/living/simple_mob/animal/borer/proc/knockout_victim_op(datum/act/op/A) as null
	knockout_victim()

/mob/living/simple_mob/animal/borer/proc/knockout_target_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	psychic_knockout(A.answer.value)

/mob/living/simple_mob/animal/borer/proc/psychic_knockout(mob/living/carbon/human/attack_target) as null
	var/attack_range = 5
	if(ELAPSED(src, used_dominate, CLOCK_WORLD) < 150 || src?.borer_host())
		return
	if(!(attack_target in exterior_seen(attack_range,src)))
		to_chat(src, span_warning("\The [attack_target] escaped your influence..."))
		return
	if(attack_target.has_brain_worms())
		to_chat(src, span_warning("You cannot influence someone who is already infested!"))
		return

	to_chat(src, span_alien("You focus your psychic lance on [attack_target] and freeze their limbs with a wave of terrible dread."))
	to_chat(attack_target, span_vdanger("You feel a creeping, horrible sense of dread come over you, freezing your limbs and setting your heart racing."))
	attack_target.status_at_least(STAT_SLEEPING, 10) // This was paralyze, but it resulted in players instantly screaming over radio. So get slept nerds.
	STAMP(src, used_dominate, CLOCK_WORLD)
	add_attack_logs(src, attack_target, "psychic knockout (borer)")

/**
 * Crawls inside of a target mob, and adds the borer as an implant to the mob's brain. If no brain exists the body will become a borer husk zombie.
 */
/mob/living/simple_mob/animal/borer/proc/infest_host_ready(datum/act/op/A) as text
	if(src?.borer_host())
		return span_warning("You are already within a host.")
	return stat ? span_warning("You cannot infest a target in your current state.") : null

/mob/living/simple_mob/animal/borer/proc/infest() as null
	var/list/choices /*: list(/mob/living/carbon/human) */ = list()
	for(var/mob/living/carbon/human/check_target in exterior_seen(1,src))
		if(Adjacent(check_target) && !check_target.has_brain_worms())
			choices += check_target
	if(!choices.len)
		to_chat(src, span_warning("There are no viable hosts within range..."))
		return

	if(choices.len > 1)
		open_request(src, /datum/prompt/choice/borer_infest, PROC_REF(infest_target_chosen), answerer = src, choices = choices)
		return
	infest_target(choices[1])

/mob/living/simple_mob/animal/borer/proc/infest_host_op(datum/act/op/A) as null
	infest()

/// Re-checked on the answer: still conscious and hostless, and next to the one picked.
/datum/prompt/choice/borer_infest
	value = null //: /mob/living/carbon/human|null
	title = "Target Choice"
	question = "Who do you wish to infest?"
	ask_flags = ASK_CONSCIOUS
	timeout = 0

/datum/prompt/choice/borer_infest/recheck_extra()
	var/reason = ..()
	if(reason)
		return reason
	var/mob/living/simple_mob/animal/borer/B = answerer
	var/mob/living/carbon/human/selected = value
	if(QDELETED(selected))
		return "gone"
	return (!B.borer_host() && B.Adjacent(selected)) ? null : "unable"

/mob/living/simple_mob/animal/borer/proc/infest_target_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	infest_target(A.answer.value)

/// The "infest" op was interrupted: the target moved away, or the borer did.
/mob/living/simple_mob/animal/borer/proc/infest_dislodged(datum/act/op/A) as null
	to_chat(src, span_danger("As [A.target] moves away, you are dislodged and fall to the ground."), type = MESSAGE_TYPE_WARNING)

/// The start of the "infest" op: what the borer and its target are told, by whether a helmet is in the way.
/mob/living/simple_mob/animal/borer/proc/infest_started(datum/act/op/A) as null
	var/mob/living/carbon/human/infest_target = A.target
	if(infest_target.check_head_coverage())
		to_chat(src, span_alien("You begin to flatten and squirm into \the [infest_target]'s helmet to find a way inside them."))
		to_chat(infest_target, span_vdanger("Something slimy begins trying to find a way past your helmet..."))
	else
		to_chat(infest_target, span_vdanger("Something slimy begins probing at the opening of your ear canal..."))
		to_chat(src, span_alien("You slither up to \the [infest_target] and begin probing at their ear canal..."))

/// How long entering takes: longer past a helmet.
/mob/living/simple_mob/animal/borer/proc/infest_wait(datum/act/op/A) as num
	var/mob/living/carbon/human/infest_target = A.target
	return infest_target.check_head_coverage() ? 5.5 SECONDS : 3 SECONDS

/// Refuses entering a target while the borer is not conscious or the target has no brain to bond to (checked before the wait and again at its end;
/// reach() keeps the target in range).
/mob/living/simple_mob/animal/borer/proc/infest_refusal(datum/act/op/A) as text
	var/mob/living/carbon/human/infest_target = A.target
	if(stat)
		return span_warning("You cannot infest \the [infest_target] in your current state.")
	if(istype(infest_target) && !infest_target.organ_in(O_BRAIN)) // See section below about replace_brain() being disabled
		return span_danger("\The [infest_target] has no brain to bond to!")
	return null

/mob/living/simple_mob/animal/borer/proc/infest_done(datum/act/op/A) as null
	var/mob/living/carbon/human/infest_target = A.target
	var/mob/living/carbon/human/host
	if(!infest_target || QDELETED(src))
		return

	to_chat(src, span_alien("You wiggle into [infest_target]'s ear."))
	if(!infest_target.stat)
		to_chat(infest_target, span_vdanger("Something disgusting and slimy wiggles into your ear!"))
	take_host(infest_target) // also lists us in the head organ's implants
	host = infest_target
	forceMove(host)

	//Update their traitor status.
	if(host.mind)
		antag_borers().add_antagonist_mind(host.mind, 1, antag_borers().faction_role_text, antag_borers().faction_welcome)

	/* This is likely not desired, and has some major issues with ghost behavior. Disabling for now
	// No brain organ, so the borer moves in and replaces it permanently.
	if(!host.organ_in(O_BRAIN))
		add_attack_logs(src, host, "merged with brainless body (borer)")
		replace_brain()
		return
	*/

	add_attack_logs(src, host, "infested target (borer)")

/mob/living/simple_mob/animal/borer/proc/infest_target(mob/living/carbon/human/infest_target) as null
	if(!istype(infest_target))
		to_chat(src, span_warning("\The [infest_target] is not suitable for infestation..."))
		return
	if(!(Adjacent(infest_target)))
		to_chat(src, span_warning("\The [infest_target] has escaped your range..."))
		return
	if(infest_target.has_brain_worms())
		to_chat(src, span_warning("You cannot infest someone who is already infested!"))
		return

	var/obj/item/organ/external/E = infest_target.organs_by_name[BP_HEAD]
	if(!E || E.is_stump())
		to_chat(src, span_warning("\The [infest_target] does not have a head!"))
		return

	if(!infest_target.should_have_organ(O_BRAIN))
		to_chat(src, span_warning("\The [infest_target] does not seem to have an ear canal to breach."))
		return
	perform_op(src, infest_target, "infest", null, ORIGIN_AI, AUTH_AI)


/**
 * Releases chemicals from the borer into their host. Can be used as a standalone chemist in your head for an antag cooperating with their borer.
 */
/mob/living/simple_mob/animal/borer/proc/secrete_chemicals_ready(datum/act/op/A) /*returns: text|path*/
	var/refusal = power_in_host_refusal() || power_docile_refusal()
	if(refusal)
		return refusal
	return controlling ? span_warning("You cannot do that while in full control of a host.") : null

/mob/living/simple_mob/animal/borer/proc/secrete_chemicals() as null
	open_request(src, /datum/prompt/choice, PROC_REF(secrete_chemical_chosen), answerer = src, title = "Chemicals", question = "Select a chemical to secrete.", choices = borer_chem_list, timeout = 0)

/mob/living/simple_mob/animal/borer/proc/secrete_chemicals_op(datum/act/op/A) as null
	secrete_chemicals()

/mob/living/simple_mob/animal/borer/proc/secrete_chemical_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/injection_choice = A.answer.value
	var/mob/living/carbon/human/host = src?.borer_host() // may have changed while choosing
	if(!host)
		return
	if(injection_choice == "Revive Dead Host")
		var/revive_refusal = power_in_host_refusal()
		if(revive_refusal)
			tell_power_refusal(revive_refusal)
			return
		if(controlling)
			to_chat(src, span_warning("You cannot do that while in full control of a host."))
			return
		revive_refusal = power_docile_refusal()
		if(revive_refusal)
			tell_power_refusal(revive_refusal)
			return
		if(host.stat != DEAD)
			to_chat(src, span_danger("Your host must be dead!"), type = MESSAGE_TYPE_WARNING)
			return
		if(host.has_mutation(HUSK))
			to_chat(src, span_danger("Your host is too destroyed to revive."), type = MESSAGE_TYPE_WARNING)
			return
		if(!STATE_GET(host, human_misc, can_defib))
			to_chat(src, span_vdanger("Your host's brain is not connected to its body!"))
			return
		if(!use_chems(BORER_POWER_COST_SECRETE))
			return
		to_chat(src, span_alien("You squirt an intense mix of chemicals from your reservoirs into [host]'s bloodstream."))
		add_attack_logs(src, host, "jumpstart host (borer)")
		host.jumpstart()
		return

	// Is this even legal to do still? We had to wait for a selection...
	var/refusal = power_in_host_refusal() || power_docile_refusal()
	if(refusal)
		tell_power_refusal(refusal)
		return
	if(controlling)
		to_chat(src, span_warning("You cannot do that while in full control of a host."))
		return

	// Get the chem we're injecting
	var/list/injection_data = borer_chem_list[injection_choice]
	if(!injection_data) //Sanity check.
		return
	var/injecting_chem = injection_data[1]
	var/injectsize = injection_data[2]
	if(!injecting_chem || !injectsize)
		return

	// Finally get to injecting
	if(!use_chems(BORER_POWER_COST_SECRETE))
		return
	var/datum/reagent/inject_reagent = SSchemistry.ready().chemical_reagents[injecting_chem]
	if(!inject_reagent)
		CRASH("Invalid chem reagent [injecting_chem], in borer chemical injection.")

	add_attack_logs(src, host, "chemical injection [inject_reagent] (borer)")
	to_chat(src, span_alien("You squirt a measure of [inject_reagent] from your reservoirs into [host]'s bloodstream."))
	host.bloodstr.add_reagent(injecting_chem, injectsize)

/// Does some basic regeneration on a host
/mob/living/carbon/human/proc/jumpstart() as null
	set name = "Revive Host"
	set desc = "Send a jolt of electricity through your host, reviving them."

	// This is meant to be a bit silly, cause borers don't have much options otherwise
	act_message(src, null, null, MSG_OTHERS(span_danger("With a hideous, rattling moan, %U% shudders back to life!")), chat_type = MESSAGE_TYPE_WARNING)

	// Dump damage or we won't be able to revive properly
	mend(TREAT_ANALGESIC, 1000)
	mend(TREAT_OXYGENATION, 1000)
	mend(TREAT_TISSUE_REPAIR, 20)
	mend(TREAT_BURN_CARE, 20)
	adjust_nutrition(-200)

	// Boilerplate revivial
	rejuvenate()
	restore_blood()
	fixblood()
	update_canmove()

	// Get some healing in us
	bloodstr.add_reagent(REAGENT_BICARIDINE, 5)
	bloodstr.add_reagent(REAGENT_KELOTANE, 5)
	bloodstr.add_reagent(REAGENT_ID_TRAMADOL, 5)
	bloodstr.add_reagent(REAGENT_ID_ALKYSINE, 5)
