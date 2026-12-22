/datum/category_item/catalogue/fauna/startreader
	name = "Alien Wildlife - Star Treader"
	desc = "A hard shelled creature that lives on asteroids.\
	It is quite durable and very opportunistic in its feeding habits.\
	It is vulnerable to extreme vibrations, and from the bottom."
	value = CATALOGUER_REWARD_EASY


/mob/living/simple_mob/vore/alienanimals/startreader
	name = "asteroid star treader"
	desc = "A slow, hard shelled creature that stalks asteroids."
	tt_desc = "Testudines Stellarus"

	icon = 'icons/mob/alienanimals_x32.dmi'
	icon_state = "startreader"
	icon_living = "startreader"
	icon_dead = "startreader_dead"

	endurance = 1000
	movement_cooldown = 10

	see_in_dark = 10

	response_help  = "pets"
	response_disarm = "gently pushes aside"
	response_harm   = "punches"

	harm_intent_damage = 1
	melee_damage_lower = 1
	melee_damage_upper = 10
	attacktext = list("chomped", "bashed", "monched", "bumped")


	min_oxy = 0
	max_oxy = 0
	min_tox = 0
	max_tox = 0
	min_co2 = 0
	max_co2 = 0
	min_n2 = 0
	max_n2 = 0
	minbodytemp = 0
	maxbodytemp = 900

	loot_list = list(/obj/random/underdark/uncertain = 25)


	speak_emote = list("rumbles")


	vore_active = 1
	vore_bump_chance = 25
	vore_ignores_undigestable = 0
	vore_default_mode = DM_DRAIN
	vore_icons = SA_ICON_LIVING
	vore_stomach_name = "gastric sac"
	vore_default_contamination_flavor = "Wet"
	vore_default_contamination_color = "grey"
	vore_default_item_mode = IM_DIGEST

	var/flipped = FALSE as num
	var/flip_cooldown = 0 as num

CAPABILITIES(/mob/living/simple_mob/vore/alienanimals/startreader)
	configure(atom_rules(armor_spec = "melee=100;bullet=100;laser=100;energy=100;bio=100;rad=100", catalogue_data = list(/datum/category_item/catalogue/fauna/startreader)))
	configure(mob_rules(faction = FACTION_SPACE_TURTLE))
	configure(living_rules(vore_capacity = 2, say_list_type = /datum/say_list/startreader))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE))


/datum/say_list/startreader
	emote_see = list("bobs", "digs around","gnashes at something","yawns","snaps at something")
	emote_hear = list("thrumms","clicks","rattles","groans","burbles")


/mob/living/simple_mob/vore/alienanimals/startreader/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.name = "gastric sac"
	B.desc = "It's cramped and hot! You're forced into a small ball as your shape is squeezed into the slick, wet chamber. Despite being swallowed into the creature, you find that you actually stretch out of the top a ways, and can JUST BARELY wiggle around..."
	B.set_mode_flags(40)
	B.set_digest_brute(0.5)
	B.set_digest_burn(0.5)
	B.set_digestchance(10)
	B.set_absorbchance(0)
	B.set_escapechance(15)

/mob/living/simple_mob/vore/alienanimals/startreader/apply_melee_effects(mob/living/L)
	if(!isliving(L))
		return
	if(L.has_status(STAT_WEAKENED)) //Don't stun people while they're already stunned! That's SILLY!
		return
	if(prob(15))
		act_message(src, L, null, MSG_OTHERS(span_danger("%U% trips %T%!")))
		L.status_adjust(STAT_WEAKENED, rand(1,10))

/mob/living/simple_mob/vore/alienanimals/startreader/life_type_post_due()
	return TRUE

/mob/living/simple_mob/vore/alienanimals/startreader/life_type_post(datum/seq_frame/life/F)
	..()
	if(src.flip_cooldown == 1)
		src.flip_cooldown = 0
		src.flipped = FALSE
		src.handle_flip()
		act_message(src, null, null, MSG_OTHERS(span_notice("%U% rights itself!!!")))
		return
	if(src.flip_cooldown)
		src.flip_cooldown --
		src.status_set(STAT_STUNNED, 2)

/mob/living/simple_mob/vore/alienanimals/startreader/proc/handle_flip() as null
	if(flipped)
		set_armor(armor_none())
		set_icon_living("startreader_flipped")
		status_adjust(STAT_STUNNED, flip_cooldown)
	else
		set_armor(make_armor(list(MELEE = 100, BULLET = 100, LASER = 100, ENERGY = 100, BIO = 100, ARMOR_RAD = 100)))
		set_icon_living("startreader")
		status_set(STAT_STUNNED, 0)

