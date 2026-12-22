/obj/effect/anomaly/hallucination
	name = "hallucination anomaly"
	icon_state = "hallucination"
	anomaly_core_type = /obj/item/assembly/signaler/anomaly/hallucination
	danger_mult = 0.9
	/// Time passed since the last effect, increased by seconds_per_tick of the SSobj
	var/ticks = 0 as num
	/// How many seconds between each small hallucination pulses
	var/release_delay = 5 as num
	/// Messages sent to people feeling the pulses
	var/static/list/messages = list( //: list(text)
		span_warning("You feel your conscious mind fall apart!"),
		span_warning("Reality warps around you!"),
		span_warning("Something's whispering around you!"),
		span_warning("You are going insane!"),
	)
	///Do we spawn misleading decoys?
	var/spawn_decoys = TRUE as num

CAPABILITIES(/obj/effect/anomaly/hallucination)
	setup(PROC_REF(start_hallucination))

/obj/effect/anomaly/hallucination/proc/start_hallucination() as null
	apply_wibbly_filters(src)
	generate_decoys()

/obj/effect/anomaly/hallucination/anomalyEffect(seconds_per_tick as num)
	. = ..()
	if(stats)
		return
	ticks += seconds_per_tick
	if(ticks < release_delay)
		return
	ticks -= release_delay
	if(!isturf(loc))
		return

	for(var/mob/living/carbon/human/hallucinator in exterior_viewers(5, src))
		var/susceptibility = GetAnomalySusceptibility(hallucinator)
		if(prob(susceptibility * 100))
			hallucinator.status_adjust(STAT_HALLUCINATING, 10)
			if(prob(20))
				to_chat(hallucinator, pick(messages))
				hallucinator.status_at_least(STAT_CONFUSED, 10)
			if(prob(10))
				to_chat(hallucinator, span_danger("Your nose bleeds!"), type = MESSAGE_TYPE_WARNING)
				hallucinator.drip(hallucinator.blood_share(1))

/obj/effect/anomaly/hallucination/detonate()
	if(isturf(loc))
		return

	for(var/mob/living/carbon/human/hallucinator in exterior_viewers(10, src))
		to_chat(hallucinator, pick(messages))
		hallucinator.status_adjust(STAT_HALLUCINATING, 25)
		to_chat(hallucinator, span_danger("Your nose bleeds!"), type = MESSAGE_TYPE_WARNING)
		hallucinator.drip(hallucinator.blood_share(1))
		hallucinator.status_at_least(STAT_CONFUSED, 15)

/obj/effect/anomaly/hallucination/proc/generate_decoys() as null
	if(!spawn_decoys)
		return

	for(var/turf/floor in exterior_orange(1, src)) // through an exterior page seam (orange() with no live route)
		if(prob(35))
			new /obj/effect/anomaly/hallucination/decoy(floor)

/obj/effect/anomaly/hallucination/decoy
	anomaly_core_type = null
	var/report_text //: text|null

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what a scan of the decoy reports.
/obj/effect/anomaly/hallucination/decoy/proc/roll_report_text(datum/roller/R) as text
	return R.choose(list("[src]'s unstable field is fluctuating along frequency 9999999.99999, code 9999999.99999. No, no, that can't be right?", "It doesn't detect anything. It awaits an input, as if you're pointing it towards nothing at all. What?", "The interface displays [R.choose(list("a bad memory from your past", "the frequency numbers in a language you cannot read", "the first 15 digits of Pi", "yourself, from behind, angled at a 3/4ths isometric perspective"))]. What the hell?", "Nothing happens?", "It reports that you are a [R.choose(list("moron", "idiot", "cretin", "lowlife", "worthless denthead", "gump"))]. Huh?", "It tells you to try again, because you're doing it all wrong. What?", "It occurs to you that the anomaly you're scanning isn't actually there.", "It's not working. You activate %TOOL% again. Still broken. You activate %TOOL%. You activate %TOOL%. Why isn't this working??", "Something happens. You can't tell what. The interface on %TOOL% remains blank.", "What are you even trying to accomplish here? Did you really think that was going to work?", "Someone behind you whispers the frequency code to you, but you can't quite hear them. The interface on %TOOL% remains blank.", "For a brief moment, you see yourself traversing a frozen forest, before snapping back to reality. The interface on %TOOL% remains blank.", "Nothing interesting happens. Are you sure you're actually using it on anything?", "For a moment you can feel your skin falling off, then blink as the sensation vanishes. What the hell did that mean?", "The interface reports that you are a complete failure, and have screwed everything up again. Great work.", "You realize that the formatting of this message is completely wrong, and get confused. Now why would that be?", "%TOOL% stares back at you. It looks dissapointed, its screen practically saying 'You missed the anomaly, you dolt. There's nothing there!'", "Nothing. Weird, maybe %TOOL% must be broken or something?", "You activate %TOOL%. You activate %TOOL%. You activate %TOOL%. You activate %TOOL%. You activate %TOOL%. You activate %TOOL%. You activate %TOOL%. Why isn't it working??",))

/obj/effect/anomaly/hallucination/decoy/anomalyEffect(seconds_per_tick as num)
	if(SPT_PROB(move_chance, seconds_per_tick))
		move_anomaly()

CAPABILITIES(/obj/effect/anomaly/hallucination/decoy)
	op("decoy_analyze", item(/obj/item/analyzer), then(PROC_REF(interaction_decoy_analyze)))
	rolls(nameof(report_text), PROC_REF(roll_report_text))

/// Old attackby: an analyzer on a decoy gives a nonsense reading, then the normal handling carries on.
/obj/effect/anomaly/hallucination/decoy/proc/interaction_decoy_analyze(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/held = A.held
	to_chat(user, span_notice("You activate \the [held]. [replacetext(report_text, "%TOOL%", "[held]")]"))
	return OP_DECLINE

/obj/effect/anomaly/hallucination/decoy/detonate()
	fx_sparks(src, 3)
	return

/obj/effect/anomaly/hallucination/decoy/generate_decoys()
	return

///Subtype for the SM that doesn't spawn decoys, because otherwise the whole area gets flooded with dummies.
/obj/effect/anomaly/hallucination/supermatter
	spawn_decoys = FALSE

/obj/effect/anomaly/hallucination/anomalyPulse()
	if(!..())
		return
	switch(stats.severity)
		if(0 to 15)
			fx_sparks(src, 3)
		else
			anomalyEffect()
