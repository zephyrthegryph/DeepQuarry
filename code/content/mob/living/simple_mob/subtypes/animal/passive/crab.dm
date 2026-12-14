//Look Sir, free crabs!
/mob/living/simple_mob/animal/passive/crab
	name = "crab"
	desc = "A hard-shelled crustacean. Seems quite content to lounge around all the time."
	tt_desc = "E Cancer bellianus"

	icon_state = "crab"
	icon_living = "crab"
	icon_dead = "crab_dead"

	mob_size = MOB_SMALL

	response_help  = "pets"
	response_disarm = "gently pushes aside"
	response_harm   = "stomps"
	friendly = list("pinches")

	organ_names = /datum/decl/mob_organ_names/crab



CAPABILITIES(/mob/living/simple_mob/animal/passive/crab)
	configure(mob_rules(faction = FACTION_CRABS))
	configure(living_rules(say_list_type = /datum/say_list/crab))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/crabmeat, meat_amount = 3))

//COFFEE! SQUEEEEEEEEE!
/mob/living/simple_mob/animal/passive/crab/Coffee
	name = "Coffee"
	real_name = "Coffee"
	desc = "It's Coffee, the other pet!"

// Sif!

/datum/category_item/catalogue/fauna/sif_crab
	name = "Sivian Fauna - Shelf Crab"
	desc = "Classification: S Ocypode glacian\
	<br><br>\
	A small crustacean sometimes considered a pest to Sivian fisheries, \
	as the creatures often tend to ignore non-native fish species when feeding. This \
	results in an unfortunate advantage for invasive species. \
	<br>\
	Otherwise, these animals are enjoyed as a reliable source of high-grade meat."
	value = CATALOGUER_REWARD_EASY

/mob/living/simple_mob/animal/passive/crab/sif
	icon = 'icons/mob/fish.dmi'
	tt_desc = "S Ocypode glacian"


CAPABILITIES(/mob/living/simple_mob/animal/passive/crab/sif)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/fauna/sif_crab)))
	rolls(nameof(icon_scale_x), range_of(0.5, 1.2, 0.1))
	rolls(nameof(icon_scale_y), PROC_REF(roll_same_scale), from = list(nameof(icon_scale_x)))

/datum/decl/mob_organ_names/crab
TYPE_TABLE(/datum/decl/mob_organ_names/crab, mob_organ_hit_zones, list("cephalothorax", "abdomen", "left walking legs", "right walking legs", "left swimming legs", "right swimming legs", "left pincer", "right pincer"))
