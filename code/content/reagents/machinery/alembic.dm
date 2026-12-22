/obj/machinery/alembic
	name = "Alembic"
	desc = "A piece of glass chemical apparatus that is used to distill and concentrate chemicals."
	icon = 'icons/obj/chemical.dmi'
	icon_state = "alembic"
	use_power = FALSE
	anchored = TRUE
	density = FALSE
	layer = ABOVE_WINDOW_LAYER
	vis_flags = VIS_HIDE

	/// The potion material put in (held inside), or null.
	var/obj/item/potion_material/potion_reagent
	var/bubbling = 0 as num
	/// The base put in (held inside), or null.
	var/obj/item/base_reagent
	/// The potion the material makes, and the base it needs (read from the material when it goes in).
	var/product_potion = null //: path /obj/item|null
	var/expected_base = null //: path /obj/item|null

/// The icon_state suffix for the alembic's fill/bubbling stage.
/obj/machinery/alembic/proc/appearance_stage() as text
	if(!potion_reagent && !base_reagent) //Empty
		return ""
	if(!potion_reagent || !base_reagent) //Has only one of potion reagent / base
		return "-base"
	if(bubbling) //is actively bubbling
		return "-bubble"
	return "-full" //Has both but is not turned on

/obj/machinery/alembic/draw(datum/look/look)
	..()
	look.state("alembic[appearance_stage()]")

/obj/machinery/alembic/proc/alembic_no_reagent(datum/act/op/A) /*returns: path*/
	return (!potion_reagent) ? null : MSG(alembic/alembic_no_reagent)

/obj/machinery/alembic/proc/interaction_load_reagent(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/potion_material/O = A.held
	src.expected_base = O.base_reagent
	src.product_potion = O.product_potion
	user.drop_item()
	move_into(src, nameof(src.potion_reagent), O, user)
	to_chat(user, span_notice("You place the [O] in the alembic."))
	return TRUE

/obj/machinery/alembic/proc/alembic_no_base(datum/act/op/A) /*returns: path*/
	return (!base_reagent) ? null : MSG(alembic/alembic_no_base)

/obj/machinery/alembic/proc/interaction_load_base(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/O = A.held
	user.drop_item()
	move_into(src, nameof(src.base_reagent), O, user)
	to_chat(user, span_notice("You place the [O] in the alembic."))
	return TRUE

/obj/machinery/alembic/proc/interaction_no_use(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_warning("This item is no use in the alembic."))
	return TRUE

/obj/machinery/alembic/proc/brew_done(mob/user) as null
	set_bubbling(0)
	to_chat(user, span_notice("The alembic finishes brewing the potion!"))
	spawn_potion()
	rel_clear(src, nameof(potion_reagent), OWN_DELETE) // boiled away into the potion
	rel_clear(src, nameof(base_reagent), OWN_DELETE)

/obj/machinery/alembic/proc/interaction_brew(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!potion_reagent || !base_reagent) //If there is nothing in there
		to_chat(user, span_warning("The alembic is not yet full!"))
		return TRUE
	else if(potion_reagent && base_reagent && !bubbling) //if there is something in there and it's not bubbling yet
		set_bubbling(1)
		to_chat(user, span_notice("The alembic begins boiling the [potion_reagent] in the [base_reagent]."))
		after(src, 3 SECONDS, PROC_REF(brew_done), with = list(user))
		return TRUE
	else if(bubbling)
		to_chat(user, span_warning("The alembic is already boiling!"))
		return TRUE
	return TRUE

/obj/machinery/alembic/proc/interaction_take_reagent(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!potion_reagent)
		to_chat(user, span_warning("There is nothing in the alembic!"))
		return TRUE
	else if(potion_reagent && !bubbling) //if there is something in there and it's not bubbling yet
		if(!user.incapacitated() && Adjacent(user))
			var/obj/item/potion_material/taken = rel_take(src, nameof(potion_reagent))
			user.put_in_hands(taken)
		else
			return TRUE
	else if(bubbling)
		to_chat(user, span_warning("The alembic is already boiling, it's too late to get your reagent back!"))
		return TRUE
	return TRUE

/obj/machinery/alembic/proc/spawn_potion() as null
	if(istype(base_reagent,expected_base))
		new product_potion(loc)
	else
		var/failed_product = pick(/obj/item/reagent_containers/glass/bottle/potion/plain,
								/obj/item/reagent_containers/glass/bottle/potion/ethanol,
								/obj/item/reagent_containers/glass/bottle/potion/sugar,
								/obj/item/reagent_containers/glass/bottle/potion/capsaicin,
								/obj/item/reagent_containers/glass/bottle/potion/soporific,
								/obj/item/reagent_containers/glass/bottle/potion/lipostipo,
								/obj/item/reagent_containers/glass/bottle/potion/phoron)
		new failed_product(loc)

//The actual ingredients!

/obj/item/potion_material
	name = "blood ruby"
	desc = "An extremely hard but oddly brittle gem with a beautiful red colouration."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "blood_ruby"
	var/base_reagent = /obj/item/potion_base/ichor //: path
	var/product_potion = /obj/item/reagent_containers/glass/bottle/potion/healing //: path

/obj/item/potion_material/blood_ruby

/obj/item/potion_material/ruby_eye
	name = "ruby eye"
	desc = "An odd gem in the shape of an eye, it has a strange static charge to the surface."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "ruby_eye"
	base_reagent = /obj/item/potion_base/ichor
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/greater_healing

/obj/item/potion_material/golden_scale
	name = "golden scale"
	desc = "A reptilian scale with an almost metalic texture and a shining gold surface."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "golden_scale"
	base_reagent = /obj/item/potion_base/alkahest
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/fire_resist

/obj/item/potion_material/frozen_dew
	name = "frozen dew"
	desc = "A bitter leaf with a small droplet of crystalised dew attached to it."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "frozen_dew"
	base_reagent = /obj/item/potion_base/ichor
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/antidote

/obj/item/potion_material/living_coral
	name = "living coral"
	desc = "Some coral that appears to be friving outside of the water, it has an oddly metallic scent."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "living_coral"
	base_reagent = /obj/item/potion_base/aqua_regia
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/water

/obj/item/potion_material/rare_horn
	name = "rare horn"
	desc = "A sharp, straight horn from some unknown animal."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "rare_horn"
	base_reagent = /obj/item/potion_base/alkahest
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/regeneration

/obj/item/potion_material/moldy_bread
	name = "moldy bread"
	desc = "A slice of bread that's clearly been left out for far too long."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "moldy_bread"
	base_reagent = /obj/item/potion_base/aqua_regia
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/panacea

/obj/item/potion_material/glowing_gem
	name = "glowing gem"
	desc = "An pretty but rough gem that is literally glowing green, it tingles to touch."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "glowing_gem"
	base_reagent = /obj/item/potion_base/alkahest
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/magic

/obj/item/potion_material/giant_toe
	name = "giant toe"
	desc = "One really large severed toe, in some state of suspended decomposition. It's gross and stinks."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "giant_toe"
	base_reagent = /obj/item/potion_base/aqua_regia
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/lightness

/obj/item/potion_material/flesh_of_the_stars
	name = "flesh of the stars"
	desc = "A rare slab of meat with an unknown origin, said to have fallen from the sky."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "flesh_of_the_stars"
	base_reagent = /obj/item/potion_base/aqua_regia
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/bonerepair

/obj/item/potion_material/spinning_poppy
	name = "spinning poppy"
	desc = "A small poppy flower that seems inclined to twirl without aid."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "spinning_poppy"
	base_reagent = /obj/item/potion_base/aqua_regia
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/pain

/obj/item/potion_material/salt_mage
	name = "salt mage"
	desc = "A statuette made from salt crystals, it's adorned with a little mages hat."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "salt_mage"
	base_reagent = /obj/item/potion_base/alkahest
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/shrink

/obj/item/potion_material/golden_grapes
	name = "golden grapes"
	desc = "A bunch of grapes with a shining golden skin, they smell strongly of some sort of solvent."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "golden_grapes"
	base_reagent = /obj/item/potion_base/alkahest
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/growth

/obj/item/potion_material/fairy_house
	name = "fairy house"
	desc = "A moderately large mushroom with a speckled red cap and... a door on the front?"
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "fairy_house"
	base_reagent = /obj/item/potion_base/ichor
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/faerie

/obj/item/potion_material/thorny_bulb
	name = "thorny bulb"
	desc = "A flesh green plant bulb covered in thorns, it has a sulfur rich aroma."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "thorny_bulb"
	base_reagent = /obj/item/potion_base/aqua_regia
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/relaxation

/obj/item/potion_material/ancient_egg
	name = "ancient egg"
	desc = "An egg, but seemingly really really old and long past rotten."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "ancient_egg"
	base_reagent = /obj/item/potion_base/aqua_regia
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/speed

/obj/item/potion_material/crown_stem
	name = "crown stem"
	desc = "An odd little flower that looks like a crown, the leaves have a minty aroma."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "crown_stem"
	base_reagent = /obj/item/potion_base/alkahest
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/attractiveness

/obj/item/potion_material/red_ingot
	name = "red ingot"
	desc = "An oddly red coloured block of iron, it seems rather brittle and wouldn't make for a good smithing material."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "red_ingot"
	base_reagent = /obj/item/potion_base/alkahest
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/boyjuice

/obj/item/potion_material/soft_diamond
	name = "soft diamond"
	desc = "A gem that looks much like a diamond, but is squishy to the touch."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "soft_diamond"
	base_reagent = /obj/item/potion_base/ichor
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/girljuice

/obj/item/potion_material/solid_mist
	name = "solid mist"
	desc = "A small purple stone that seems to be radiating some sort of mist."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "solid_mist"
	base_reagent = /obj/item/potion_base/ichor
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/badpolymorph

/obj/item/potion_material/spider_leg
	name = "spider leg"
	desc = "A severed limb from a spider, it seems to be oozing with green... something."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "spider_leg"
	base_reagent = /obj/item/potion_base/aqua_regia
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/SOP

/obj/item/potion_material/folded_dark
	name = "folded dark"
	desc = "A folded material that appears to be made of pure dark."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "folded_dark"
	base_reagent = /obj/item/potion_base/ichor
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/truepolymorph

/obj/item/potion_material/glamour_shard
	name = "glamour shard"
	desc = "A shard of hardened white crystal that seems to change shapes as you hold it."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "glamour_shard"
	base_reagent = /obj/item/potion_base/aqua_regia
	product_potion = /obj/item/reagent_containers/glass/bottle/potion/glamour

//base ingredients

/obj/item/potion_base/aqua_regia
	name = "aqua regia"
	desc = "A mixture of concentrated acids, be careful not to spill it! A base ingredient of many potions."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "aqua_regia"
	w_class = ITEMSIZE_TINY

/obj/item/potion_base/ichor
	name = "ichor"
	desc = "A thick and heavy red reagent said to be tinged with the blood of gods. A base ingredient of many potions."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "ichor"
	w_class = ITEMSIZE_TINY

/obj/item/potion_base/alkahest
	name = "alkahest"
	desc = "Also known as the universal solvent, said to be capable of dissolving metal rapidly. A base ingredient of many potions."
	icon = 'icons/obj/chemical_potionreagents.dmi'
	icon_state = "alkahest"
	w_class = ITEMSIZE_TINY

MSG_DEF_SELF(alembic/alembic_no_base, "There is already a base in the alembic.")
MSG_DEF_SELF(alembic/alembic_no_reagent, "There is already a reagent in the alembic.")

CAPABILITIES(/obj/machinery/alembic)
	owns_one(nameof(potion_reagent), /obj/item/potion_material, on_destroy = ON_DESTROY_CONTAINED)
	owns_one(nameof(base_reagent), /obj/item, on_destroy = ON_DESTROY_CONTAINED)
	configure(movable_motion(unacidable = TRUE))
	configure(machine_usage(interface_sound = SFX_BUTTON, click_volume = 60))
	op("load_reagent", item(/obj/item/potion_material), label("Place reagent"), needs(req(PROC_REF(alembic_no_reagent))), then(PROC_REF(interaction_load_reagent)))
	op("load_base", item(/obj/item/potion_base), label("Place base"), needs(req(PROC_REF(alembic_no_base))), then(PROC_REF(interaction_load_base)))
	op("no_use", item(/obj/item), label("Use"), then(PROC_REF(interaction_no_use)))
	op("brew", hand(), ungated(), label("Boil"), then(PROC_REF(interaction_brew)))
	op("take_reagent", hand(), ungated(), gesture(GESTURE_ALT), label("Take reagent"), then(PROC_REF(interaction_take_reagent)))
