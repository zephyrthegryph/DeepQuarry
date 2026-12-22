/mob/living/simple_mob/animal/space/bear
	name = "space bear"
	desc = "A product of Space Russia?"
	tt_desc = "U Ursinae aetherius" //...bearspace? Maybe.
	icon_state = "bear"
	icon_living = "bear"
	icon_dead = "bear_dead"
	icon_gib = "bear_gib"


	endurance = 125

	movement_cooldown = -1

	melee_damage_lower = 15
	melee_damage_upper = 35
	attack_armor_pen = 15
	attack_injury_kind = INJURY_CUT
	melee_attack_delay = 1 SECOND
	attacktext = list("mauled")



CAPABILITIES(/mob/living/simple_mob/animal/space/bear)
	op("berserk", menu(button = "Berserk", bind = "ability_berserk", desc = "Enrage and become vastly stronger for a period of time, however you will be weaker afterwards."), label("Berserk"), needs(req_self()), then(PROC_REF(berserk_op)))
	configure(mob_rules(faction = FACTION_RUSSIAN))
	configure(living_rules(say_list_type = /datum/say_list/bear))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/bearmeat, meat_amount = 8))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE, "allow_mind_transfer" = TRUE))


/datum/say_list/bear
	speak = list("RAWR!","Rawr!","GRR!","Growl!")
	emote_see = list("stares ferociously", "stomps")
	emote_hear = list("rawrs","grumbles","grawls", "growls", "roars")

// Is it time to be mad?
/mob/living/simple_mob/animal/space/bear/life_special(datum/seq_frame/life/F)
	if(((src.ai_brain ? (src.ai_brain.primary_threat ? STANCE_FIGHT : STANCE_IDLE) : STANCE_IDLE) in list(STANCE_APPROACH, STANCE_FIGHT)) && !is_working() && isturf(src.loc))
		if(src.vitality() <= 0.5) // At half health, and fighting someone currently.
			src.berserk()

// So players can use it too.
/mob/living/simple_mob/animal/space/bear/proc/berserk() as null
	apply_body_effect(/datum/body_effect/berserk, 30 SECONDS)

/mob/living/simple_mob/animal/space/bear/proc/berserk_op(datum/act/op/A) as null
	berserk()
