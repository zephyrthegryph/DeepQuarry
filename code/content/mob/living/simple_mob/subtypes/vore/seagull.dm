/datum/category_item/catalogue/fauna/seagull		// TODO: write actual lore if ever needed
	name = "Wildlife - Seagull"
	desc = "Classification: Larus brachyrhynchus\
	<br><br>\
	Gulls, or colloquially seagulls, are seabirds of the family Laridae in the suborder Lari. \
	They are most closely related to the terns and skimmers and only distantly related to auks, and even more distantly to waders."
	value = CATALOGUER_REWARD_TRIVIAL

/mob/living/simple_mob/vore/seagull
	name = "seagull"
	desc = "The most dangerous and hostile scavenger of seashores. Beware!"
	tt_desc = "Larus brachyrhynchus"

	icon_state = "seagull"
	icon_living = "seagull"
	icon_dead = "seagull_dead"
	icon_rest = "seagull"
	icon = 'icons/mob/vore.dmi'

	endurance = 25

	response_help = "pats"
	response_disarm = "gently pushes aside"
	response_harm = "hits"


	harm_intent_damage = 3
	melee_damage_lower = 4
	melee_damage_upper = 6
	attacktext = list("pecked", "pinched", "wingslapped")


	vore_active = 1
	vore_bump_chance = 25
	vore_bump_emote	= "greedily dives at"
	vore_pounce_chance = 70
	vore_default_mode = DM_HOLD
	vore_icons = SA_ICON_LIVING

/datum/say_list/seagull
	speak = list("Ha-Ha-Ha!","Huoh-Huoh-Huoh!","Keow?")
	emote_hear = list("screams!","chirps.")
	emote_see = list("pecks at the ground","looks around hungrily")

CAPABILITIES(/mob/living/simple_mob/vore/seagull)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/fauna/seagull)))
	configure(mob_rules(faction = FACTION_SEAGULL))
	configure(living_rules(vore_capacity = 5, say_list_type = /datum/say_list/seagull))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/meat/chicken, meat_amount = 2))
	configure(mob_nature(belly_size = 2.5))
	on_change(nameof(vore_fullness), ANY, then(PROC_REF(fullness_changed)))

/// A full gull is slow: past two fullness steps it drags its feet, and speeds up again when it empties.
/mob/living/simple_mob/vore/seagull/proc/fullness_changed(datum/act/A) as null
	if(vore_fullness >= 2)
		movement_cooldown = 10
	else if(movement_cooldown == 10)
		movement_cooldown = initial(movement_cooldown)
