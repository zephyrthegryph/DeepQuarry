/mob/living/simple_mob/vore/vampire
	name = "vampire"
	desc = "A large creature with a humanoid upperbody and more feral formed lower body, with four legs and two arms."

	icon_state = "count"
	icon = 'icons/mob/vore.dmi'

	harm_intent_damage = 8
	melee_damage_lower = 3
	melee_damage_upper = 7
	endurance = 150

	response_help = "caresses"
	response_disarm = "wafts"
	response_harm = "bites"

	attacktext = list("bites","sucks","drinks from")


	var/random_skin = 1 as num
	var/list/skins //: list(text)


CAPABILITIES(/mob/living/simple_mob/vore/vampire)
	per_type(nameof(skins), PROC_REF(build_skins), copy_on_write = TRUE)
	configure(mob_rules(faction = FACTION_VAMPIRE))
	configure(living_rules(say_list_type = /datum/say_list/count))
	rolls(nameof(icon_living), nameof(skins), when = nameof(random_skin))
	look_from(nameof(icon_living), rest = "*asleep", dead = "*-dead", only_if = nameof(random_skin))

// Activate Noms!
/mob/living/simple_mob/vore/vampire
	vore_active = 1
	vore_bump_chance = 10
	vore_pounce_chance = 50
	vore_standing_too = 1
	vore_ignores_undigestable = 0
	vore_default_mode = DM_DRAIN
	vore_digest_chance = 25
	vore_icons = SA_ICON_LIVING | SA_ICON_REST

/datum/say_list/count
	speak = list("I vant to suck your-","I'm going to get a bite to drink.","All I have is time.","Your presence here is crypt-ic.","I like my coffee decoffinated.","There is bad blood between us.")
	emote_hear = list("laughs maniacally","croans","hisses")
	emote_see = list("wafts about","licks their lips","flaps a bit")

/mob/living/simple_mob/vore/vampire/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.name = "stomach"
	B.desc = "Having been rapidly gulped up by the vampire, you find yourself tightly contained with a set of groaning, wrinkled walls. It seems that the beast has decided against draining your lifeforce through you blood, and instead taking a more direct approach as it saps your strength from all around you. Your attacker seems content to just take that essence for now, but it is a gut afterall and struggling may set it off."
	B.set_mode_flags(DM_FLAG_THICKBELLY)
	B.set_belly_fullscreen("VBO_fleshs")
	B.set_digest_brute(3)
	B.set_digest_burn(0)
	B.set_digest_oxy(1)
	B.set_digestchance(25)
	B.set_absorbchance(0)
	B.set_escapechance(10)
	B.set_selective_preference(DM_DRAIN)
	B.escape_stun = 5

/mob/living/simple_mob/vore/vampire/count
	random_skin = 0
	icon_state = "count"
	icon_living = "count"
	icon_rest = "countasleep"
	icon_dead = "count-dead"

/mob/living/simple_mob/vore/vampire/countess
	random_skin = 0
	icon_state = "countess"
	icon_living = "countess"
	icon_rest = "countessasleep"
	icon_dead = "countess-dead"

/mob/living/simple_mob/vore/vampire/count_nude
	random_skin = 0
	icon_state = "countnude"
	icon_living = "countnude"
	icon_rest = "countnudeasleep"
	icon_dead = "countnude-dead"

/mob/living/simple_mob/vore/vampire/countess_nude
	random_skin = 0
	icon_state = "countessnude"
	icon_living = "countessnude"
	icon_rest = "countessnudeasleep"
	icon_dead = "countessnude-dead"

/mob/living/simple_mob/vore/vampire/queen
	random_skin = 0
	icon_state = "countessqueen"
	icon_living = "countessqueen"
	icon_rest = "countessqueenasleep"
	icon_dead = "countessqueen-dead"
	size_multiplier = 2
	harm_intent_damage = 10
	melee_damage_lower = 5
	melee_damage_upper = 9
	endurance = 350
	vore_pounce_chance = 75

/mob/living/simple_mob/vore/vampire/proc/build_skins() as /list /*returns: list(text)*/
	return list(
			"count",
			"countess",
			"countnude",
			"countessnude"
		)
