////////////////////////////
//			Shade
////////////////////////////

/mob/living/simple_mob/construct/shade
	name = "Shade"
	real_name = "Shade"
	desc = "A bound spirit"
	icon_state = "shade"
	icon_living = "shade"
	icon_dead = "shade_dead"

	response_help  = "puts their hand through"
	response_disarm = "flails at"
	response_harm   = "punches"

	melee_damage_lower = 5
	melee_damage_upper = 15
	attack_armor_pen = 100	//It's a ghost/horror from beyond, I ain't gotta explain 100 AP
	attacktext = list("drained the life from")

	organ_names = /datum/decl/mob_organ_names/shade

	minbodytemp = 0
	maxbodytemp = 4000
	min_oxy = 0
	max_co2 = 0
	max_tox = 0

	universal_speak = 1

	loot_list = list(/obj/item/ectoplasm = 100)

CAPABILITIES(/mob/living/simple_mob/construct/shade)
	configure(living_rules(delete_on_death = TRUE))
	op("shade_item", item(/obj/item), then(PROC_REF(shade_interaction_item)))

/// Old attackby: soulstone capture.
/mob/living/simple_mob/construct/shade/proc/shade_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/O = A.held
	. = OP_OK
	if(istype(O, /obj/item/soulstone))
		var/obj/item/soulstone/S = O;
		S.transfer_soul("SHADE", src, user)
		return
	return OP_DECLINE

/mob/living/simple_mob/construct/shade

/mob/living/simple_mob/construct/shade/on_death(gibbed as num)
	..()
	for(var/mob/M in exterior_viewers(src, null))
		if((M.client && !( M.blinded )))
			M.show_message(span_red("[src] lets out a contented sigh as their form unwinds."))

	ghostize()

/datum/decl/mob_organ_names/shade
TYPE_TABLE(/datum/decl/mob_organ_names/shade, mob_organ_hit_zones, list("spectral robe", "featureless visage", "haunting glow"))
