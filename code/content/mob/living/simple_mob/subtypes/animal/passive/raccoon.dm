//raccoon
/mob/living/simple_mob/animal/passive/raccoon
	name = "raccoon"
	desc = "A raccoon, also known as a trash panda."
	tt_desc = "E purgamentum raccoonus"
	icon = 'icons/mob/animal_vr.dmi'
	icon_state = "raccoon"
	item_state = "raccoon"
	icon_living = "raccoon"
	icon_dead = "raccoon_dead"
	icon_rest = "raccoon_rest"


	see_in_dark = 6
	movement_cooldown = 3

	response_help  = "pets"
	response_disarm = "gently pushes aside"
	response_harm   = "kicks"
	has_hands = TRUE

	min_oxy = 16 //Require atleast 16kPA oxygen
	minbodytemp = 223		//Below -50 Degrees Celsius
	maxbodytemp = 323	//Above 50 Degrees Celsius


	vore_active = TRUE
	vore_icons = SA_ICON_LIVING | SA_ICON_REST
	center_offset = 0


CAPABILITIES(/mob/living/simple_mob/animal/passive/raccoon)
	configure(living_rules(species_sounds = "Raccoon"))
	configure(living_rules(vore_capacity = 1, say_list_type = /datum/say_list/raccoon))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/meat, meat_amount = 1))
	configure(mob_nature(pain_1p = list("chitter"), pain_3p = list("chitters")))
	after_init(0, then(PROC_REF(raccoon_ghostjoin_ready)))

/mob/living/simple_mob/animal/passive/raccoon/proc/raccoon_ghostjoin_ready(datum/act/timer/A) as null
	set_ghostjoin(1)

/datum/say_list/raccoon
	speak = list("HSSSSS")
	emote_see = list("shakes their head", "shivers","grooms self", "nibbles on some trash")
	emote_hear = list("purrs")

DECLARE_REGISTRY(/mob/living/simple_mob/animal/passive/raccoon, REGISTRY_GHOST_PODS)
