#define TECHNOMANCER_INSTABILITY_DECAY				0.97	// Multipler for how much instability is lost per Life() tick.
// Numbers closer to 1.0 make instability decay slower.  Instability will never decay if it's at 1.0.
// When set to 0.98, it has a half life of roughly 35 Life() ticks, or 1.1 minutes.
// For 0.97, it has a half life of about 23 ticks, or 46 seconds.
// For 0.96, it is 17 ticks, or 34 seconds.
// 0.95 is 14 ticks.
#define TECHNOMANCER_INSTABILITY_MIN_DECAY			0.1 	// Minimum removed every Life() tick, always.
#define TECHNOMANCER_INSTABILITY_PRECISION			0.1 	// Instability is rounded to this.



// Proc: adjust_instability()
// Parameters: 0
// Description: Does nothing, because inheritence.
/mob/living/proc/adjust_instability(amount as num) as null
	set_instability(between(0, round(instability + amount, TECHNOMANCER_INSTABILITY_PRECISION), 200))

// Proc: adjust_instability()
// Parameters: 1 (amount - how much instability to give)
// Description: Adds or subtracks instability to the mob, then updates the hud.
/mob/living/carbon/human/adjust_instability(amount as num)
	..()
	instability_update_hud()

// Proc: instability_update_hud()
// Parameters: 0
// Description: Sets the HUD icon to the correct state.
/mob/living/carbon/human/proc/instability_update_hud() as null
	if(client && hud_used)
		if(!hud_used.wiz_instability_display)
			if(!instability)
				return // no meter until there is something to show
			instability_hud_make()
		switch(instability)
			if(0 to 10)
				hud_used?.wiz_instability_display?.icon_state = "instability-1"
			if(10 to 30)
				hud_used?.wiz_instability_display?.icon_state = "instability0"
			if(30 to 50)
				hud_used?.wiz_instability_display?.icon_state = "instability1"
			if(50 to 100)
				hud_used?.wiz_instability_display?.icon_state = "instability2"
			if(100 to 200)
				hud_used?.wiz_instability_display?.icon_state = "instability3"

/// The instability meter on the HUD, made the first time this mob has instability (the human HUD does not start with one).
/mob/living/carbon/human/proc/instability_hud_make() as null
	var/atom/movable/screen/wizard/instability/meter = new()
	meter.screen_loc = ui_wiz_instability_display
	rel_set(hud_used, nameof(/datum/hud::wiz_instability_display), meter)
	client_screen_include(client, meter)

// Instability system: makes instability decay.  instability_effects() handles the bad effects for having instability.  It will also hold back
// from causing bad effects more than one every ten seconds, to prevent sudden death from angry RNG.
/// Continuous while there is instability to decay.
/mob/living/proc/life_instability_due() as num
	return src.instability

/mob/living/proc/life_instability(datum/seq_frame/life/F) as null
	src.set_instability(between(0, round(src.instability, TECHNOMANCER_INSTABILITY_PRECISION), 200))
	STATE_SET(src, tm_instability, last_instability, src.instability)

	//This should cushon against really bad luck.
	if(src.instability && world.time - STATE_GET(src, tm_instability, last_instability_event) > 5 SECONDS && prob(50))
		src.instability_effects()

	var/instability_decayed = abs( round(src.instability * TECHNOMANCER_INSTABILITY_DECAY, TECHNOMANCER_INSTABILITY_PRECISION) - src.instability )
	instability_decayed = max(instability_decayed, TECHNOMANCER_INSTABILITY_MIN_DECAY)

	src.adjust_instability(-instability_decayed)
	src.radiate_instability(instability_decayed)

/mob/living/carbon/human/life_instability(datum/seq_frame/life/F)
	..()
	src.instability_update_hud()

/*
[16:18:08] <PsiOmegaDelta> Sparks
[16:18:10] <PsiOmegaDelta> Wormholes
[16:18:16] <PsiOmegaDelta> Random spells firing off on their own
[16:18:22] <PsiOmegaDelta> The possibilities are endless
[16:19:00] <PsiOmegaDelta> Random objects phasing into reality, only to disappear again
[16:19:05] <PsiOmegaDelta> Things briefly duplicating
[16:20:56] <PsiOmegaDelta> Glass cracking, eventually breaking
*/
// Proc: instability_effects()
// Parameters: 0
// Description: Does a variety of bad effects to the entity holding onto the instability, with more severe effects occuring if they have
// a lot of instability.
/mob/living/proc/instability_effects() as null
	STATE_SET(src, tm_instability, last_instability_event, world.time)
	look_flash(src, look_image('icons/obj/spells.dmi', "instability"), 0.4 SECONDS)

/mob/living/silicon/instability_effects()
	if(instability)
		var/rng = 0
		..()
		switch(instability)
			if(1 to 10) //Harmless
				return
			if(11 to 30) //Minor
				rng = rand(0,1)
				switch(rng)
					if(0)
						fx_sparks(loc, 5, FALSE)
						act_message(src, null, others = span_warning("Electrical sparks manifest from nowhere around %U%!"))
					if(1)
						return

			if(31 to 50) //Moderate
				rng = rand(0,4)
				switch(rng)
					if(0)
						electrocute_act(instability * 0.3, null, 0.75)
					if(1)
						injure(INJURY_BURN, instability * 0.15) //7.5 burn @ 50 instability
						to_chat(src, span_danger("Your chassis alerts you to overheating from an unknown external force!"), type = MESSAGE_TYPE_WARNING)
					if(2)
						injure(INJURY_BLUNT, instability * 0.15) //7.5 brute @ 50 instability
						to_chat(src, span_danger("Your chassis makes the sound of metal groaning!"), type = MESSAGE_TYPE_WARNING)
					if(3)
						safe_blink(src, range = 6)
						to_chat(src, span_warning("You're teleported against your will!"))
					if(4)
						emp_act(EMP_LIGHT)

			if(51 to 100) //Severe
				rng = rand(0,3)
				switch(rng)
					if(0)
						electrocute_act(instability * 0.5, null, 0.75)
					if(1)
						emp_act(EMP_MEDIUM)
					if(2)
						injure(INJURY_BURN, instability * 0.3) //30 burn @ 100 instability
						to_chat(src, span_danger("Your chassis alerts you to extreme overheating from an unknown external force!"), type = MESSAGE_TYPE_WARNING)
					if(3)
						injure(INJURY_BLUNT, instability * 0.3) //30 brute @ 100 instability
						to_chat(src, span_danger("Your chassis makes the sound of metal groaning and tearing!"), type = MESSAGE_TYPE_WARNING)

			if(101 to 200) //Lethal
				rng = rand(0,4)
				switch(rng)
					if(0)
						electrocute_act(instability, null, 0.75)
					if(1)
						emp_act(EMP_HEAVY)
					if(2)
						injure(INJURY_BURN, instability * 0.4) //40 burn @ 100 instability
						to_chat(src, span_danger("Your chassis alerts you to extreme overheating from an unknown external force!"), type = MESSAGE_TYPE_WARNING)
					if(3)
						injure(INJURY_BLUNT, instability * 0.4) //40 brute @ 100 instability
						to_chat(src, span_danger("Your chassis makes the sound of metal groaning and tearing!"), type = MESSAGE_TYPE_WARNING)

/mob/living/carbon/human/instability_effects()
	if(instability)
		var/rng = 0
		..()
		switch(instability)
			if(1 to 10) //Harmless
				return
			if(10 to 30) //Minor
				rng = rand(0,1)
				switch(rng)
					if(0)
						fx_sparks(loc, 5, FALSE)
						act_message(src, null, others = span_warning("Electrical sparks manifest from nowhere around %U%!"))
					if(1)
						return

			if(30 to 50) //Moderate
				rng = rand(0,8)
				switch(rng)
					if(0)
						apply_effect(instability * 0.3, IRRADIATE)
					if(1)
						return
					if(2)
						if(can_feel_pain())
							apply_effect(instability * 0.3, AGONY)
							to_chat(src, span_danger("You feel a sharp pain!"), type = MESSAGE_TYPE_WARNING)
					if(3)
						apply_effect(instability * 0.3, EYE_BLUR)
						to_chat(src, span_danger("Your eyes start to get cloudy!"), type = MESSAGE_TYPE_WARNING)
					if(4)
						electrocute_act(instability * 0.3, null)
					if(5)
						injure(INJURY_BURN, instability * 0.15) //7.5 burn @ 50 instability
						to_chat(src, span_danger("You feel your skin burn!"), type = MESSAGE_TYPE_WARNING)
					if(6)
						injure(INJURY_BLUNT, instability * 0.15) //7.5 brute @ 50 instability
						to_chat(src, span_danger("You feel a sharp pain as an unseen force harms your body!"), type = MESSAGE_TYPE_WARNING)
					if(7)
						injure(INJURY_TOXIN, instability * 0.15, affliction = /datum/affliction/flux_sickness) //7.5 tox @ 50 instability
					if(8)
						safe_blink(src, range = 6)
						to_chat(src, span_warning("You're teleported against your will!"))

			if(50 to 100) //Severe
				rng = rand(0,8)
				switch(rng)
					if(0)
						apply_effect(instability * 0.7, IRRADIATE)
					if(1)
						return
					if(2)
						if(can_feel_pain())
							apply_effect(instability * 0.7, AGONY)
							to_chat(src, span_danger("You feel an extremly angonizing pain from all over your body!"), type = MESSAGE_TYPE_WARNING)
					if(3)
						apply_effect(instability * 0.5, EYE_BLUR)
						to_chat(src, span_danger("Your eyes start to get cloudy!"), type = MESSAGE_TYPE_WARNING)
					if(4)
						electrocute_act(instability * 0.5, null)
					if(5)
						fire_act()
						to_chat(src, span_danger("You spontaneously combust!"), type = MESSAGE_TYPE_WARNING)
					if(6)
						injure(INJURY_CELLULAR, instability * 0.05, affliction = /datum/affliction/flux_sickness) //5 genetic damage @ 100 instability
						to_chat(src, span_danger("You feel your body slowly degenerate."), type = MESSAGE_TYPE_WARNING)
					if(7)
						injure(INJURY_TOXIN, instability * 0.25, affliction = /datum/affliction/flux_sickness) //25 tox @ 100 instability

			if(100 to 200) //Lethal
				rng = rand(0,8)
				switch(rng)
					if(0)
						apply_effect(instability, IRRADIATE)
					if(1)
						act_message(src, null, MSG_SELF(span_danger("You suddenly feel very light-headed, and faint!")), \
							MSG_OTHERS(span_warning("%U% suddenly collapses!")), chat_type = MESSAGE_TYPE_WARNING)
						status_at_least(STAT_PARALYZED, instability * 0.1)
						status_at_least(STAT_SLEEPING, instability * 0.1)
					if(2)
						if(can_feel_pain())
							apply_effect(instability, AGONY)
							to_chat(src, span_danger("You feel an extremly angonizing pain from all over your body!"), type = MESSAGE_TYPE_WARNING)
					if(3)
						apply_effect(instability, EYE_BLUR)
						to_chat(src, span_danger("Your eyes start to get cloudy!"), type = MESSAGE_TYPE_WARNING)
					if(4)
						electrocute_act(instability, null)
					if(5)
						fire_act()
						to_chat(src, span_danger("You spontaneously combust!"), type = MESSAGE_TYPE_WARNING)
					if(6)
						injure(INJURY_CELLULAR, instability * 0.10, affliction = /datum/affliction/flux_sickness) //5 genetic damage @ 100 instability
						to_chat(src, span_danger("You feel your body slowly degenerate."), type = MESSAGE_TYPE_WARNING)
					if(7)
						injure(INJURY_TOXIN, instability * 0.40, affliction = /datum/affliction/flux_sickness) //40 tox @ 100 instability

/mob/living/proc/radiate_instability(amount as num) as null
	var/distance = round(sqrt(instability / 2))
	if(instability < TECHNOMANCER_INSTABILITY_MIN_GLOW)
		distance = 0
	if(distance)
		for(var/mob/living/L in exterior_range(src, distance) )
			if(L == src) // This instability is radiating away from them, so don't include them.
				continue
			var/radius = max(exterior_dist(L, src), 1)
			// People next to the source take all of the radiated amount.  Further distance decreases the amount absorbed.
			var/outgoing_instability = (amount) * ( 1 / (radius**2) )

			L.receive_radiated_instability(outgoing_instability)
			src.adjust_instability(-outgoing_instability) //This should prevent feedback loops

// This should only be used for EXTERNAL sources of instability, such as from someone or something glowing.
/mob/living/proc/receive_radiated_instability(amount as num) as null
	// Energy armor like from the AMI RIG can protect from this.
	var/armor = injury_armor(INJURY_ELECTRIC, null)
	var/armor_factor = abs( (armor - 100) / 100)
	amount = amount * armor_factor
	if(amount && prob(10))
		if(HAS_SYNTHETIC_BIOLOGY(src))
			to_chat(src, span_cult(span_huge("Warning: Anomalous field detected.")))
		else
			to_chat(src, span_cult(span_huge("The purple glow makes you feel strange...")))
	adjust_instability(amount)

#undef TECHNOMANCER_INSTABILITY_DECAY
#undef TECHNOMANCER_INSTABILITY_MIN_DECAY
#undef TECHNOMANCER_INSTABILITY_PRECISION
