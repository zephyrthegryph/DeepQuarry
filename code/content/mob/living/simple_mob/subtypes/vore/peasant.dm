/mob/living/simple_mob/vore/peasant
	name = "peasant"
	desc = "They're just about getting by."
	tt_desc = "Homo Sapiens"

	icon_state = "peasantfa"
	icon = 'icons/mob/vore.dmi'

	harm_intent_damage = 2
	melee_damage_lower = 1
	melee_damage_upper = 2

	response_help = "pats"
	response_disarm = "pushes"
	response_harm = "punches"

	attacktext = list("punched","kicked")


	var/random_skin = 1 as num
	var/list/skins //: list(text)


CAPABILITIES(/mob/living/simple_mob/vore/peasant)
	per_type(nameof(skins), PROC_REF(build_skins), copy_on_write = TRUE)
	configure(mob_rules(faction = FACTION_PEASANT))
	configure(living_rules(say_list_type = /datum/say_list/peasant))
	rolls(nameof(icon_living), nameof(skins), when = nameof(random_skin))
	look_from(nameof(icon_living), rest = "*asleep", dead = "*-dead", only_if = nameof(random_skin))

// Activate Noms!
/mob/living/simple_mob/vore/peasant
	vore_active = 1
	vore_bump_chance = 10
	vore_pounce_chance = 20
	vore_standing_too = 1
	vore_ignores_undigestable = 0
	vore_default_mode = DM_HOLD
	vore_digest_chance = 25 // But don't you dare try to escape...
	vore_icons = SA_ICON_LIVING | SA_ICON_REST

/datum/say_list/peasant
	speak = list("Fine day!","What was I doing again? Oh yeah, nothing.","How are ya?","I sure do love bread.","Where did I leave my scraps of cloth?","Sure is a good time to exist, I guess.")
	emote_hear = list("yawns","'s stomach grumbles","shuffles")
	emote_see = list("exists","just stands there","smiles","looks around")

/mob/living/simple_mob/vore/peasant/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.name = "stomach"
	B.desc = "You've somehow managed to get yourself eaten by one of the local peasants. After jamming you down into their stomach, you find yourself cramped up tight in a space that clearly shouldn't be able to accept you. They let out a relieved sigh as they heft around their new found weight, giving it a hearty pat, clearly content to get a good meal for once. The world around you groans and grumbles, but the gut is far from harmful to you right now, even as the walls clench down on your body."
	B.set_mode_flags(DM_FLAG_THICKBELLY)
	B.set_belly_fullscreen("VBO_fleshs")
	B.set_digest_brute(1)
	B.set_digest_burn(1)
	B.set_digest_oxy(0)
	B.set_digestchance(25)
	B.set_absorbchance(0)
	B.set_escapechance(15)
	B.set_selective_preference(DM_HOLD)
	B.escape_stun = 5

/mob/living/simple_mob/vore/peasant/proc/build_skins() as /list /*returns: list(text)*/
	return list(
			"peasantfa",
			"peasantfb",
			"peasantfc",
			"peasantma",
			"peasantmb"
		)
