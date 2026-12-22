/obj/item/organ/internal/appendix/horror
	name = "mass"
	color = "#660000"
	desc = "A twisted, warped version of a appendix covered in thick, red, pulsating tendrils."
	decays = FALSE
	can_reject = FALSE
	meat_type = /obj/item/reagent_containers/food/snacks/meat/worm
CAPABILITIES(/obj/item/organ/internal/appendix/horror)
	after_init(0, then(PROC_REF(horror_appendix_scale)))

/obj/item/organ/internal/appendix/horror/proc/horror_appendix_scale(datum/act/timer/A) as null
	adjust_scale(1.5,1.5)

/obj/item/organ/internal/appendix/horror/organ_tick(cycles as num)
	..()
	if(!owner) return
	if(is_bruised()) //They heal theirselves.
		owner?.mend(TREAT_RESTORATION, 1, src)
	if(prob((10) * cycles / 60))
		to_chat(owner, span_cult("You hear a whispering coming from your torso... " + pick("'You should come back'", "'Come back'", "'We're so empty without you'", "'You could stay forever'", "'Become one with us'")))

/obj/item/organ/internal/eyes/horror
	name = "orbits"
	color = "#660000"
	desc = "A twisted, warped version of eyes covered in thick, red, pulsating tendrils."
	innate_flash_protection = FLASH_PROTECTION_VULNERABLE //It's VERY good at seeing things...And it doesn't like light.
	decays = FALSE
	can_reject = FALSE
	meat_type = /obj/item/reagent_containers/food/snacks/meat/worm

/obj/item/organ/internal/eyes/horror/organ_tick(cycles as num)
	..()
	if(!owner)
		return
	if(is_bruised()) //They heal theirselves.
		owner?.mend(TREAT_RESTORATION, 1, src)
	//Get our spooky vision
	if(!owner.has_body_effect(/datum/body_effect/redsight))
		owner.apply_body_effect(/datum/body_effect/redsight)
	if(prob((5) * cycles / 60))
		owner.drip(owner.blood_share(1))
		to_chat(owner, span_cult("Your eyes tear up and blood drips down your face."))
		owner.automatic_custom_emote(VISIBLE_MESSAGE, "blinks, a drop of blood trailing from their eye!", check_stat = FALSE)

/obj/item/organ/internal/heart/horror
	name = "mass"
	color = "#660000"
	desc = "A twisted, warped version of a heart covered in thick, red, pulsating tendrils."
	standard_pulse_level = PULSE_NONE //It's just quivering and pushing blood through in some strange method.
	decays = FALSE
	can_reject = FALSE
	meat_type = /obj/item/reagent_containers/food/snacks/meat/worm

/obj/item/organ/internal/heart/horror/organ_tick(cycles as num)
	..()
	if(!owner)
		return
	if(is_bruised()) //They heal theirselves.
		owner?.mend(TREAT_RESTORATION, 1, src)
	if(prob((5) * cycles / 20))
		owner.reagents.add_reagent(REAGENT_ID_NUMBENZYME, 0.2) //Lasts for 20 ticks. Their health hud will randomly go '?'
	owner.reagents.add_reagent(REAGENT_ID_SPACEACILLIN, cycles / 60) //Keeping its host alive: 1u every 60 cycles

/obj/item/organ/internal/intestine/horror
	name = "mass"
	color = "#660000"
	desc = "A twisted, warped version of intestines covered in thick, red, pulsating tendrils."
	decays = FALSE
	can_reject = FALSE
	meat_type = /obj/item/reagent_containers/food/snacks/meat/worm
	var/escaping = FALSE as num
	var/escaping_attempts = 0 as num
	var/entering_vent = FALSE as num
	/// The vent we're escaping into: a relation view, null once it is deleted.
	var/obj/machinery/atmospherics/unary/vent_pump/entry_vent

CAPABILITIES(/obj/item/organ/internal/intestine/horror)
	ref_one(nameof(entry_vent), /obj/machinery/atmospherics/unary/vent_pump)

/obj/item/organ/internal/intestine/horror/organ_tick(cycles as num)
	..()
	if(!owner && !escaping) return
	if(is_bruised()) //They heal theirselves.
		owner?.mend(TREAT_RESTORATION, 1, src)
	if(escaping && entry_vent)
		if(exterior_dist(src, entry_vent) <= 1 && !entering_vent)
			audible_message("[src] slithers into the [entry_vent.name]!", "You hear a wet, squelching sound.")
			entering_vent = TRUE
			mouse_opacity = 0 //No clicky
			fade_towards(entry_vent,45)
			expire(45)
		else if(!entering_vent)
			escaping_attempts += 1
			if(escaping_attempts >= 5)
				rel_clear(src, nameof(entry_vent))
				escaping = FALSE //We tried and failed...
				escaping_attempts = 0
				audible_message("[src] stops squirming around.")

/obj/item/organ/internal/intestine/horror/handle_organ_mod_special(removed = FALSE as num)
	..()
	if(removed)
		for(var/obj/machinery/atmospherics/unary/vent_pump/v in exterior_seen(7,src))
			if(!is_welded(v))
				rel_set(src, nameof(entry_vent), v)
				audible_message("[src] tries to slither away!")
				walk_to(src, v, 1, 5)
				escaping = TRUE
				break

/obj/item/organ/internal/kidneys/horror
	name = "mass"
	color = "#660000"
	desc = "A twisted, warped version of kidneys covered in thick, red, pulsating tendrils."
	decays = FALSE
	can_reject = FALSE
	meat_type = /obj/item/reagent_containers/food/snacks/meat/worm

/obj/item/organ/internal/kidneys/horror/organ_tick(cycles as num)
	..()
	if(!owner) return
	if(is_bruised()) //They heal theirselves.
		owner?.mend(TREAT_RESTORATION, 1, src)

	var/datum/reagent/coffee = locate_in_list(owner.reagents.reagent_list, /datum/reagent/drink/coffee)
	if(coffee && owner.ingested)
		for(var/datum/reagent/drink/coffee/R in owner.ingested.reagent_list)
			R.holder.remove_reagent(REAGENT_ID_COFFEE, REM)
			owner.bloodstr.add_reagent(REAGENT_ID_HYPERZINE, REM)

/obj/item/organ/internal/liver/horror
	name = "mass"
	color = "#660000"
	desc = "A twisted, warped version of a liver covered in thick, red, pulsating tendrils."
	decays = FALSE
	can_reject = FALSE
	meat_type = /obj/item/reagent_containers/food/snacks/meat/worm

/obj/item/organ/internal/liver/horror/organ_tick(cycles as num)
	..()
	if(!owner)
		return
	if(is_bruised()) //They heal theirselves.
		owner?.mend(TREAT_RESTORATION, 1, src)
	var/datum/reagent/toxin/toxins = locate_in_list(owner.reagents.reagent_list, /datum/reagent/toxin)
	if(toxins)
		for(var/datum/reagent/toxin/R in owner.bloodstr.reagent_list)
			R.holder.remove_reagent(R.id, REM)
			owner.bloodstr.add_reagent(REAGENT_ID_NECROXADONE, REM*5) //5 multiplier of toxins to biomass
			owner.bloodstr.add_reagent(REAGENT_ID_MORTIFERIN, REM*3) //3x multiplier

/obj/item/organ/internal/lungs/horror
	name = "mass"
	color = "#660000"
	desc = "A twisted, warped version of lungs covered in thick, red, pulsating tendrils."
	decays = FALSE
	can_reject = FALSE
	meat_type = /obj/item/reagent_containers/food/snacks/meat/worm

/obj/item/organ/internal/lungs/horror/organ_tick(cycles as num)
	..()
	if(!owner)
		return
	if(is_bruised()) //They heal theirselves.
		owner?.mend(TREAT_RESTORATION, 1, src)
	if(prob((10) * cycles / 60))
		to_chat(owner, span_cult("You feel something quivering in your chest, making breathing impossible!"))
		owner.AdjustLosebreath(10)
		owner.medical_emote("gasp", "gasps for air!")

/obj/item/organ/internal/spleen/horror
	name = "mass"
	color = "#660000"
	desc = "A twisted, warped version of a spleen covered in thick, red, pulsating tendrils."
	decays = FALSE
	can_reject = FALSE
	meat_type = /obj/item/reagent_containers/food/snacks/meat/worm
	spleen_efficiency = 5

/obj/item/organ/internal/spleen/horror/organ_tick(cycles as num)
	..()
	if(!owner)
		return
	if(is_bruised()) //They heal theirselves.
		owner?.mend(TREAT_RESTORATION, 1, src)
	if(owner.vessel.total_volume < owner.vessel.maximum_volume) //Bloodloss
		owner.bloodstr.add_reagent(REAGENT_ID_SYNTHBLOOD, REM) //Get a little bit of blood added into your blood stream (that then metabolizes into actual blood)

/obj/item/organ/internal/stomach/horror
	name = "mass"
	color = "#660000"
	desc = "A twisted, warped version of a stomach covered in thick, red, pulsating tendrils."
	decays = FALSE
	can_reject = FALSE
	meat_type = /obj/item/reagent_containers/food/snacks/meat/worm
	var/spider_chance = 10 as num //for admemes

/obj/item/organ/internal/stomach/horror/organ_tick(cycles as num)
	..()
	if(!owner)
		return
	if(is_bruised()) //They heal theirselves.
		owner?.mend(TREAT_RESTORATION, 1, src)
	if(prob((spider_chance) * cycles / 60))
		var/turf/T = get_turf(owner)
		if(T)
			to_chat(owner, span_cult("You feel something quivering in your chest!"))
			owner.vomit(10, TRUE)
			var/spiders_to_spawn = rand(3,5)
			for(var/i = 0 to spiders_to_spawn)
				var/obj/effect/spider/spiderling/non_growing/horror/spider = new /obj/effect/spider/spiderling/non_growing/horror(T)
				spider.faction = mob_rules_of(owner).faction
				spider.set_color("[owner.species.blood_color]")
				spider.name = "writhing tendril mass"
				spider.desc = "A small, writhing mass of flesh and tendrils."

/obj/item/organ/internal/voicebox/horror
	name = "mass"
	color = "#660000"
	desc = "A twisted, warped version of a voicebox covered in thick, red, pulsating tendrils."
	decays = FALSE
	can_reject = FALSE
	meat_type = /obj/item/reagent_containers/food/snacks/meat/worm
	will_assist_languages = list(LANGUAGE_REDSPACE)
	var/speak_chance = 25 as num //25% chance to speak Daemon every 10 ticks
	var/datum/language/redspace
	mute = TRUE //You can only speak the hivemind language~

/obj/item/organ/internal/voicebox/horror/proc/prepare_redspace_language() as null
	redspace = GLOB.all_languages[LANGUAGE_REDSPACE]

/obj/item/organ/internal/voicebox/horror/replaced(mob/living/carbon/human/target,obj/item/organ/external/affected)
	..()
	target.add_language(LANGUAGE_REDSPACE)
	rel_set(target, nameof(target.default_language), redspace)

/obj/item/organ/internal/voicebox/horror/organ_tick(cycles as num)
	..()
	if(!owner)
		return
	if(is_bruised()) //They heal theirselves.
		owner?.mend(TREAT_RESTORATION, 1, src)
	if(prob((speak_chance) * cycles / 10))
		if(prob(5)) //1/20 on a 1/4 chance. 1/80 chance every 10 ticks.
			owner.say(pick("; Accept our gift.", "; Become one with us.", "; Join our embrace.", "; Come to us.", "; We welcome all that can hear.", "; You can be just like us."))

// This organ has work every organ_tick(), so the body's organ clock stays running for it.
/obj/item/organ/internal/appendix/horror/life_step_idle()
	return FALSE

/obj/item/organ/internal/eyes/horror/life_step_idle()
	return FALSE

/obj/item/organ/internal/heart/horror/life_step_idle()
	return FALSE

/obj/item/organ/internal/intestine/horror/life_step_idle()
	return FALSE

/obj/item/organ/internal/kidneys/horror/life_step_idle()
	return FALSE

/obj/item/organ/internal/liver/horror/life_step_idle()
	return FALSE

/obj/item/organ/internal/lungs/horror/life_step_idle()
	return FALSE

/obj/item/organ/internal/spleen/horror/life_step_idle()
	return FALSE

/obj/item/organ/internal/stomach/horror/life_step_idle()
	return FALSE

/obj/item/organ/internal/voicebox/horror/life_step_idle()
	return FALSE


CAPABILITIES(/obj/item/organ/internal/voicebox/horror)
	setup(PROC_REF(prepare_redspace_language))
