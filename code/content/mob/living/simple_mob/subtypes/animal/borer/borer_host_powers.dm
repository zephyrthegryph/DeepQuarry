/**
 *  Brain slug proc for voluntary removal of control.
 */
/mob/living/carbon/proc/release_control() as null

	set name = "Release Control"
	set desc = "Release control of your host's body."

	var/mob/living/simple_mob/animal/borer/B = has_brain_worms()
	if(!B)
		return
	if(!B.host_brain)
		return

	to_chat(src, span_alien("You withdraw your probosci, releasing control of [B.host_brain]"))
	B.detatch()

/**
 *  Brain slug proc for tormenting the host.
 */
/mob/living/carbon/proc/punish_host() as null
	set name = "Torment host"
	set desc = "Punish your host with agony."

	var/mob/living/simple_mob/animal/borer/B = has_brain_worms()
	if(!B)
		return
	if(!B.host_brain)
		return
	var/refusal = B.power_docile_refusal()
	if(refusal)
		B.tell_power_refusal(refusal)
		return
	if(!B.use_chems(BORER_POWER_COST_TORTURE))
		return

	to_chat(src, span_alien("You send a punishing spike of psychic agony lancing into your host's brain."))
	if(!B.host_brain.client || !can_feel_pain())
		to_chat(B.host_brain, span_warning("You feel a strange sensation as a foreign influence prods your mind."))
		to_chat(src, span_danger("It doesn't seem to be as effective as you hoped."), type = MESSAGE_TYPE_WARNING)
		return
	to_chat(B.host_brain, span_danger(span_large("Horrific, burning agony lances through you, ripping a soundless scream from your trapped mind!")))

/**
 *  Brain slug proc for spitting up new borers. They are ghostjoin by default, but are infertile.
 */
/mob/living/carbon/proc/spawn_larvae() as null
	set name = "Reproduce"
	set desc = "Spawn several young."

	var/mob/living/simple_mob/animal/borer/B = has_brain_worms()
	if(!B)
		return
	var/refusal = B.power_controlling_host_refusal() || B.power_docile_refusal()
	if(refusal)
		B.tell_power_refusal(refusal)
		return
	if(!B.antag)
		to_chat(src, span_warning("You cannot reproduce, you are infertile!"))
		return
	if(!B.use_chems(BORER_POWER_COST_REPRODUCE))
		return

	to_chat(src, span_alien("Your host twitches and quivers as you rapidly excrete a larva from your sluglike body."))
	act_message(src, null, null, MSG_OTHERS(span_danger("%U% heaves violently, expelling a rush of vomit and a wriggling, sluglike creature!")), chat_type = MESSAGE_TYPE_WARNING)

	do_vomit(lost_nutrition = 1) // Needs to be instant
	new /mob/living/simple_mob/animal/borer/non_antag(get_turf(src))
	B.has_reproduced = TRUE
