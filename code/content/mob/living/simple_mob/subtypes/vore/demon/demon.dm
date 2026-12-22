/mob/living/simple_mob/vore/demon
	name = "Rift Walker"
	desc = "A large bipedal creature, its body has a mixture of dark fur and scales. Marks on the creature's body pulse slowly with red light."

	icon_state = "boxfox"
	icon_living = "boxfox"
	icon_dead = "boxfox_dead"
	icon_rest = "boxfox_rest"
	icon = 'icons/mob/demon_vr.dmi'
	vis_height = 47

	endurance = 200
	movement_cooldown = 0

	see_in_dark = 10
	has_hands = TRUE
	seedarkness = FALSE
	attack_sound = SFX_MISC_DEMONATTACK
	has_langs = list(LANGUAGE_GALCOM,LANGUAGE_DAEMON,LANGUAGE_SHADEKIN,LANGUAGE_CULT)

	melee_damage_lower = 20
	melee_damage_upper = 15
	var/poison_chance = 50 as num
	var/poison_type = REAGENT_ID_MINDBREAKER as text
	var/poison_per_bite = 3 as num

	min_oxy = 0
	max_oxy = 0
	min_tox = 0
	max_tox = 0
	min_co2 = 0
	max_co2 = 0
	min_n2 = 0
	max_n2 = 0
	minbodytemp = 0
	maxbodytemp = 323

	response_help = "touches"
	response_disarm = "pushes"
	response_harm = "hits"

	attacktext = list("mauled","slashed","clawed")
	friendly = list("pokes", "scratches", "rurrs softly at", "sniffs on")

	vore_active = TRUE
	swallowTime = 2 SECOND
	vore_pounce_chance = 15
	vore_icons = SA_ICON_LIVING
	vore_escape_chance = 25

	var/shifted_out = FALSE as num
	var/shift_state = AB_SHIFT_NONE as num
	var/last_shift = 0 as num
	var/blood_spawn = 0 as num
	var/is_shifting = FALSE as num

	var/enable_autolaugh = FALSE as num //Whether user controlled mob will laugh when interacting automatically.
	var/laugh = SFX_MISC_DEMONLAUGH as text //Yknow maybe someone wants a custom laugh, you never know.
	injury_enrages = TRUE

	var/list/alt_demon_appearances //: list(text)

/mob/living/simple_mob/vore/demon/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.name = "Stomach"
	B.desc = "You slide down the slick, slippery gullet of the creature. It's warm, and the air is thick. You can feel the doughy walls of the creatures gut push and knead into your form! Slimy juices coat your form stinging against your flesh as they waste no time to start digesting you. The creature's heartbeat and the gurgling of their stomach are all you can hear as your jostled about, treated like nothing but food."

/mob/living/simple_mob/vore/demon/UnarmedAttack()
	if(shifted_out)
		return FALSE
	. = ..()

/mob/living/simple_mob/vore/demon/can_fall()
	if(shifted_out)
		return FALSE
	. = ..()

/mob/living/simple_mob/vore/demon/zMove(direction as num)
	if(shifted_out)
		var/turf/destination = (direction == UP) ? GetAbove(src) : GetBelow(src)
		if(destination)
			forceMove(destination)
		return TRUE
	. = ..()

/mob/living/simple_mob/vore/demon/life_type_post_due()
	return TRUE

/mob/living/simple_mob/vore/demon/life_type_post(datum/seq_frame/life/F)
	..()
	if(src.shifted_out)
		src.set_density(FALSE)

/mob/living/simple_mob/vore/demon/life_environment_due()
	return TRUE

/// TODO - Refactor demons to use is_incorporeal()
/mob/living/simple_mob/vore/demon/life_environment_exchange(datum/gas_mixture/environment)
	if(src.shifted_out)
		return
	. = ..()

/mob/living/simple_mob/vore/demon/update_canmove()
	if(is_shifting)
		set_canmove(FALSE)
		return canmove
	. = ..()

/mob/living/simple_mob/vore/demon/apply_melee_effects(atom/A)
	if(isliving(A))
		var/mob/living/L = A
		if(L.reagents)
			var/target_zone = pick(BP_TORSO,BP_TORSO,BP_TORSO,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_HEAD)
			if(!L.inject_refusal(src, target_zone))
				inject_poison(L, target_zone)

/mob/living/simple_mob/vore/demon/proc/inject_poison(mob/living/L, target_zone as text) as null
	if(prob(poison_chance))
		to_chat(L, span_warning("You feel a tiny prick."))
		L.reagents.add_reagent(poison_type, poison_per_bite)

/mob/living/simple_mob/vore/demon/on_death(gibbed as num)
	laugh()
	..()

CAPABILITIES(/mob/living/simple_mob/vore/demon)
	per_type(nameof(alt_demon_appearances), PROC_REF(build_alt_demon_appearances), copy_on_write = TRUE)
	op("alt_appearance", menu(button = "Toggle Alternate Appearance", desc = "Change your sprite to an alternative one.", category = ABILITY_CATEGORY_GENERAL), label("Toggle Alernate Appearance"), needs(req_self(), req(PROC_REF(alt_appearance_ready))), then(PROC_REF(alt_appearance_op)))
	op("sizespell", menu(button = "Shrink/Grow Prey", desc = "Shrink/Grow someone nearby! (60 second cooldown)"), label("Shrink/Grow Prey"), needs(req_self(), req(PROC_REF(grabbed_prey_ready))), then(PROC_REF(sizespell_op)))
	op("demon_bite", menu(button = "Mindbreaker Bite", bind = "ability_demon_bite", desc = "Inject mindbreaker into your grabbed prey!"), label("Mindbreaker Bite"), needs(req_self(), req(PROC_REF(grabbed_prey_ready))), then(PROC_REF(demon_bite_op)))
	op("toggle_sizespell", menu(button = "Shrink/Grow Amount", desc = "Changes the amount you grow/shrink people."), label("Shrink/Grow Amount"), needs(req_self()), then(PROC_REF(toggle_sizespell_op)))
	op("manual_laugh", menu(button = "Laugh", desc = "Plays the laugh track."), label("Laugh"), needs(req_self()), then(PROC_REF(manual_laugh_op)))
	op("toggle_laugh", menu(button = "Toggle Auto Laugh", desc = "Toggles whether the demon will automatically laugh when interacted with.", category = ABILITY_CATEGORY_GENERAL), label("Toggle Auto Laugh"), needs(req_self()), then(PROC_REF(toggle_laugh_op)))
	op("blood_burst", menu(button = "Blood Burst", bind = "ability_blood_burst", desc = "Spawn bloody remains from your past hunts."), label("Blood burst"), needs(req_self(), req(PROC_REF(blood_burst_ready))), then(PROC_REF(blood_burst_op)))
	op("demonic_phase_shift", menu(button = "Phase Shift", bind = "ability_demonic_phase_shift", desc = "Shift out of reality temporarily"), label("Phase Shift"), needs(req_self(), req(PROC_REF(demonic_phase_shift_ready))), then(PROC_REF(demonic_phase_shift_op)))
	op("blood_crawl", menu(button = "Bloodcrawl", bind = "ability_blood_crawl", desc = "Shift out of reality using blood as your gateway"), label("Bloodcrawl"), needs(req_self(), req(PROC_REF(blood_crawl_ready))), then(PROC_REF(blood_crawl_op)))
	configure(mob_rules(faction = FACTION_DEMON))
	on_notice(/datum/notice/hit/projectile, then(PROC_REF(laugh_at_hit)))
	on_notice(/datum/notice/hit, then(PROC_REF(laugh_at_thrown)))
	op("demon_interaction_laugh", inputs(hand(), item(/obj/item)), ungated(), label("Demon interaction laugh"), then(PROC_REF(demon_interaction_laugh)))

/mob/living/simple_mob/vore/demon/proc/laugh_at_hit(datum/act/A) as null
	laugh()

/// A thrown thing is the generic hit: the laugh is for this entry alone.
/mob/living/simple_mob/vore/demon/proc/laugh_at_thrown(datum/notice/hit/A) as null
	var/datum/notice/hit/N = A
	if(N.packet.entry == DAMAGE_ENTRY_THROWN)
		laugh()

/// Old attack_hand / attackby: laugh, then the touch or hit carries on as normal (FALSE).
/mob/living/simple_mob/vore/demon/proc/demon_interaction_laugh(datum/act/op/A) as num
	laugh()
	return OP_DECLINE
//This below proc could be improved by 1. add a bool for overriding the check (if we directly call the proc for example)
//and possibly adding a switch that checks a string given by the above procs so that we can have uniwue sounds if needed
/mob/living/simple_mob/vore/demon/proc/laugh() as null
	if(!src.ckey || enable_autolaugh)
		playsound(src, laugh, 50, 1)

//Fire heals demons instead.
//This should include all fire sources assuming they dont weirdly make their own damage handling.
//Yes this also means that negative fire is bad for them...
/mob/living/simple_mob/vore/demon/injure(kind as num, amount as num, zone /*: text|/obj/item/organ|/datum/robot_component|null */ = null, datum/source = null, armor_pen = 0 as num, affliction /*: path */ = null, flags = NONE as num)
	if(kind != INJURY_BURN)
		return ..()
	if(amount <= 0 || in_godmode(src))
		return 0
	mend(TREAT_TISSUE_REPAIR, amount)
	mend(TREAT_BURN_CARE, amount)
	return 0


/mob/living/simple_mob/vore/demon/proc/alt_appearance_ready(datum/act/op/A) as text
	return LAZYLEN(alt_demon_appearances) ? null : span_warning("There are no alternative apperances selectable!")

/mob/living/simple_mob/vore/demon/proc/alt_appearance() as null
	open_request(src, /datum/prompt/choice, PROC_REF(alt_appearance_chosen), answerer = src, title = "Variant Sprite", question = "Please select which alternate appearance you want to swap to.", choices = alt_demon_appearances, timeout = 0)

/mob/living/simple_mob/vore/demon/proc/alt_appearance_op(datum/act/op/A) as null
	alt_appearance()

/mob/living/simple_mob/vore/demon/proc/alt_appearance_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/alternate_selection = A.answer.value
	alternate_selection = lowertext(alternate_selection)

	//Change the all the icon info.
	set_icon('icons/mob/demon_vr.dmi') //Mass majority of the sprites use this icon
	set_icon_state("[alternate_selection]")
	set_icon_living("[alternate_selection]")
	set_icon_dead("dead")
	set_icon_rest("[alternate_selection]_rest")
	set_vis_height(47) //Mass majority of sprites use vis_height = 47. If its different, its done below.
	set_pixel_x(0)
	set_vore_icons(FALSE) //No stomach sprites unless specifically specified!
	//This is where we handle the special ones!
	switch(alternate_selection)
		if("boxfox")
			set_vore_icons(SA_ICON_LIVING)
			set_vore_capacity(1)

		if("wendigo")
			set_vore_icons(SA_ICON_LIVING)
			set_vore_capacity(1)
			set_icon_dead("[alternate_selection]_dead")

		//These are the larger variants, so we do some different stuff here!
		if("brutola")
			set_pixel_x(-8)
			set_vis_height(64)
			set_vore_icons(SA_ICON_LIVING | SA_ICON_REST)
			set_vore_capacity(2)
			set_icon_dead("[alternate_selection]_dead")
			set_icon('icons/mob/demon_alt.dmi')

		if("ignia")
			set_pixel_x(-8)
			set_vis_height(64)
			set_vore_icons(SA_ICON_LIVING)
			set_vore_capacity(2)
			set_icon_dead("[alternate_selection]_dead")
			set_icon('icons/mob/demon_alt.dmi')

// Tracked inputs of the Life presentation reactions (HUD, sight, canmove; living_systems.dm): their setters publish.

/mob/living/simple_mob/vore/demon/proc/build_alt_demon_appearances() as /list /*returns: list(text)*/
	return list("boxfox","eater","engorge","wendigo","zellic","avarn","covern","ira","ire","laxel","lutra","brutola","ignia")
