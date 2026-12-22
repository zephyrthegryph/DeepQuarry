/mob/proc/flash_pain() as null
	flick("hud_used?.pain",hud_used?.pain)

/datum/body
	COOLDOWN_KEYED_DECLARE(medical_notices) //: list(text = num)
	COOLDOWN_DECLARE(next_medical_notice)
	COOLDOWN_DECLARE(next_tremor)
	/// Latest injury cue for body diagnostics.
	var/last_pain_message = "" as text
	/// COOLDOWN: the next pain message.
	var/next_pain_time = 0 as num
	/// COOLDOWN: the next message about a hurt limb, so several hurt limbs don't spam.
	var/multilimb_pain_time = 0 as num


// message is the custom message to be displayed
// power decides how much painkillers will stop the message
// Explicit alerts share a cooldown across all body parts.
/mob/living/carbon/proc/custom_pain(message as text, power as num, force as num) as num
	if(!body)
		return 0
	if((!message || stat || !can_feel_pain() || src.analgesia > power) && !synth_cosmetic_pain)
		return 0
	// Rotating injured limbs must not bypass the limit. The body still
	// records the event for mechanics, without scripting a response.
	if(COOLDOWN_FINISHED(body, next_pain_time))
		body.last_pain_message = message
		COOLDOWN_START(body, next_pain_time, 10 SECONDS)
		COOLDOWN_START(body, multilimb_pain_time, max(1 SECOND, 10 SECONDS - power))
		if(force)
			medical_notice("injury", span_warning("Injury alert."), TRUE)
		return 1
	return 0

// Pain messages (doc/rewrite/body_migration.md, slice 4). How much a body hurts is derived in its vitals; what the
// person is told about it is periodic, so it is an every(LIFE_CYCLE) per human gated by STAT_PAIN_FELT, which the body
// holds while it carries afflictions and is alive.

/// TRUE while the body has afflictions to hurt from: the body holds it.
STAT(/mob/living/carbon/human, pain_felt, ANY)

/// The pain messages' entries, for the human's CAPABILITIES block: `active` is STAT_PAIN_FELT.
/proc/pain_clock(active as num) as /datum/entry
	return every(LIFE_CYCLE, then(TYPE_PROC_REF(/mob/living/carbon/human, pain_tick)), when = active)

/mob/living/carbon/human/proc/pain_tick(datum/act/timer/A) as null
	pain_step()

/mob/living/carbon/human/proc/pain_refresh() as null
	if(QDELETED(src))
		return
	body_hold_flag(STAT_PAIN_FELT, is_alive() && LAZYLEN(body?.afflictions))

/// Pain messages from limbs and organs.
/mob/living/carbon/human/proc/pain_step() as null
	var/mob/living/carbon/human/self = src
	if(self.stat)
		return

	if(!self.can_feel_pain() && !self.synth_cosmetic_pain)
		return

	if(!COOLDOWN_FINISHED(self.body, multilimb_pain_time)) //prevents spam in case of multi-limb injuries.
		return
	var/maxdam = 0
	var/obj/item/organ/external/damaged_organ = null
	for(var/obj/item/organ/external/E in self.organs)
		if(!E.organ_can_feel_pain() && !self.synth_cosmetic_pain) continue
		var/dam = E.get_damage()
		// make the choice of the organ depend on damage,
		// but also sometimes use one of the less damaged ones
		if(dam > maxdam && (maxdam == 0 || prob(70)) )
			damaged_organ = E
			maxdam = dam
	// D22: the species scaling applies once, after the pick (inside the loop it compared scaled
	// against unscaled damage), and the level is rounded so fractions still hit a message band.
	maxdam = round(maxdam * (self.species ? self.species.trauma_mod : 1))
	if(damaged_organ && self.analgesia < maxdam)
		if(maxdam > 10 && self.has_status(STAT_PARALYZED))
			self.status_adjust(STAT_PARALYZED, -round(maxdam/10))
		if(maxdam > 50 && prob(maxdam / 5))
			self.drop_item()
		if(maxdam > 90)
			self.flash_pain()
		else if(maxdam > 10)
			self.flash_weak_pain()
		if(maxdam > 0)
			self.body.last_pain_message = "[damaged_organ.name] injury"
			COOLDOWN_START(self.body, multilimb_pain_time, max(1 SECOND, 10 SECONDS - maxdam))

/// Only gates unsolicited output. Never use this to gate damage, timers, or examination results.
/datum/body/proc/admit_medical_notice(topic as text, urgent = FALSE as num) as num
	if(COOLDOWN_KEYED_RUNNING(src, medical_notices, topic))
		return FALSE
	if(!urgent && COOLDOWN_RUNNING(src, next_medical_notice))
		return FALSE
	COOLDOWN_KEYED_START(src, medical_notices, topic, 20 SECONDS)
	COOLDOWN_START(src, next_medical_notice, 4 SECONDS)
	return TRUE

/mob/living/proc/medical_notice(topic as text, line as text, urgent = FALSE as num) as null
	if(!body || body.admit_medical_notice(topic, urgent))
		to_chat(src, line, type = MESSAGE_TYPE_WARNING)

/mob/living/proc/medical_emote(topic as text, line = null as text, urgent = FALSE as num) as null
	if(body && !body.admit_medical_notice(topic, urgent))
		return
	if(line)
		automatic_custom_emote(VISIBLE_MESSAGE, line, check_stat = TRUE)
	else
		emote(topic)

/mob/living/proc/symptom_tremor(severity as num) as null
	if(!body || stat != CONSCIOUS || COOLDOWN_RUNNING(body, next_tremor) || status_units(STAT_JITTERY) > 100)
		return
	COOLDOWN_START(body, next_tremor, 8 SECONDS)
	var/origin = pixel_x
	var/amount = severity >= 75 ? 2 : 1
	animate(src, pixel_x = origin + amount, time = 1 DECISECONDS, flags = ANIMATION_PARALLEL)
	animate(pixel_x = origin - amount, time = 1 DECISECONDS)
	animate(pixel_x = origin, time = 1 DECISECONDS)
