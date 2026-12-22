/obj/item/clothing/accessory/knuckledusters
	name = "knuckle dusters"
	desc = "A pair of brass knuckles. Generally used to enhance the user's punches."
	icon_state = "knuckledusters"
	slot = ACCESSORY_SLOT_RING
	MATERIAL_BULK(MAT_STEEL, 500)
	punch_force = 5	//added to base punch strength when added as a glove accessory
	icon = 'icons/inventory/hands/item.dmi'
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_gloves.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_gloves.dmi',
		)

CAPABILITIES(/obj/item/clothing/accessory/knuckledusters)
	configure(item_worn(slots = SLOT_GLOVES))
	configure(item_combat(attack_verbs = list("punched", "beaten", "struck"), force = 10))
	configure(item_protection(siemens = 1))
	configure(item_sounds(drop = SFX_ITEMS_DROP_METALBOOTS, pickup = SFX_ITEMS_PICKUP_TOOLBOX))

//bracelets

/obj/item/clothing/accessory/bracelet
	name = "bracelet"
	desc = "A simple silver bracelet with a clasp."
	icon = 'icons/inventory/accessory/item.dmi'
	icon_state = "bracelet"
	w_class = ITEMSIZE_TINY
	slot = ACCESSORY_SLOT_WRIST

CAPABILITIES(/obj/item/clothing/accessory/bracelet)
	configure(item_worn(slots = SLOT_GLOVES | SLOT_TIE))

/obj/item/clothing/accessory/bracelet/friendship
	name = "friendship bracelet"
	desc = "A beautiful friendship bracelet in all the colors of the rainbow."
	icon_state = "friendbracelet"

CAPABILITIES(/obj/item/clothing/accessory/bracelet/friendship)
	op("friendship_dedicate_bracelet_verb", item(/obj/item/pen), label("Dedicate Bracelet"), needs(carried()), asks(/datum/prompt/text, fields = list("question" = "Who do you want to dedicate the bracelet to?", "title" = "Friendship Bracelet", "max_len" = MAX_NAME_LEN, "encode" = FALSE, "name_text" = TRUE, "timeout" = 0), step = "a1"), then(PROC_REF(friendship_dedicate_bracelet_verb)))

/// Old verb "Dedicate Bracelet": the answer is who the bracelet is dedicated to.
/obj/item/clothing/accessory/bracelet/friendship/proc/friendship_dedicate_bracelet_verb(datum/act/op/A) as null
	var/mob/M = A.actor
	if(!M.mind)
		return
	var/_answer_a1 = A.step_value("a1")
	if(isnull(_answer_a1))
		return
	var/input = sanitizeSafe(_answer_a1, MAX_NAME_LEN)

	if(input && !M.stat && in_range(M,src))
		desc = "A beautiful friendship bracelet in all the colors of the rainbow. It's dedicated to [input]."
		to_chat(M, "You dedicate the bracelet to [input], remembering the times you've had together.")

/obj/item/clothing/accessory/bracelet/material
	icon_state = "materialbracelet"
	material_slowdown_multiplier = 0

TYPE_TABLE_DECLARE_AS(/obj/item/clothing/accessory/bracelet/material, bracelet_forced_material, as text, null)

/// The material it is made of (derives(), at init, before find_material reads it): the type's forced one, else its default.
/obj/item/clothing/accessory/bracelet/material/proc/forced_material() as text
	return TYPE_TABLE_GET(src, bracelet_forced_material) || default_material

/// A material bracelet is made of its material (steel when it names none); one with no such material is discarded.
/obj/item/clothing/accessory/bracelet/material/proc/find_material(mapload as num) as num
	material = get_material_by_name(default_material || MAT_STEEL)
	if(!istype(material))
		return INITIALIZE_HINT_QDEL

/obj/item/clothing/accessory/bracelet/material/proc/show_material_identity() as null
	name = "[material.display_name] bracelet"
	desc = "A bracelet made from [material.display_name]."
	set_color(material.icon_colour)

/obj/item/clothing/accessory/bracelet/material/get_material()
	return material

TYPE_TABLE(/obj/item/clothing/accessory/bracelet/material/wood, bracelet_forced_material, MAT_WOOD)

TYPE_TABLE(/obj/item/clothing/accessory/bracelet/material/plastic, bracelet_forced_material, MAT_PLASTIC)

TYPE_TABLE(/obj/item/clothing/accessory/bracelet/material/iron, bracelet_forced_material, MAT_IRON)

TYPE_TABLE(/obj/item/clothing/accessory/bracelet/material/steel, bracelet_forced_material, MAT_STEEL)

TYPE_TABLE(/obj/item/clothing/accessory/bracelet/material/silver, bracelet_forced_material, MAT_SILVER)

TYPE_TABLE(/obj/item/clothing/accessory/bracelet/material/gold, bracelet_forced_material, MAT_GOLD)

TYPE_TABLE(/obj/item/clothing/accessory/bracelet/material/platinum, bracelet_forced_material, MAT_PLATINUM)

TYPE_TABLE(/obj/item/clothing/accessory/bracelet/material/phoron, bracelet_forced_material, MAT_PHORON)

TYPE_TABLE(/obj/item/clothing/accessory/bracelet/material/glass, bracelet_forced_material, MAT_GLASS)

//wristbands

/obj/item/clothing/accessory/wristband
	name = "wristband"
	desc = "A simple plastic wristband."
	icon = 'icons/inventory/accessory/item.dmi'
	icon_state = "wristband"
	w_class = ITEMSIZE_TINY
	slot = ACCESSORY_SLOT_WRIST

CAPABILITIES(/obj/item/clothing/accessory/wristband)
	configure(item_worn(slots = SLOT_GLOVES  | SLOT_TIE))

/obj/item/clothing/accessory/wristband/spiked
	name = "wristband (spiked)"
	desc = "A black wristband with short spikes around it."
	icon_state = "wristband_spiked"

/obj/item/clothing/accessory/wristband/collection
	name = "wristband collection"
	desc = "A mix of colourable plastic wristbands."
	icon_state = "wristband_collection"

/obj/item/clothing/accessory/wristband/collection/pink
	name = "wristband collection"
	desc = "A mix of colourable plastic wristbands."
	icon_state = "wristband_collection2"

/obj/item/clothing/accessory/wristband/collection/les
	name = "wristband collection"
	desc = "A mix of colourable plastic wristbands."
	icon_state = "wristband_collection3"

/obj/item/clothing/accessory/wristband/collection/trans
	name = "wristband collection"
	desc = "A mix of colourable plastic wristbands."
	icon_state = "wristband_collection4"

/obj/item/clothing/accessory/wristband/collection/bi
	name = "wristband collection"
	desc = "A mix of colourable plastic wristbands."
	icon_state = "wristband_collection5"

/obj/item/clothing/accessory/wristband/collection/ace
	name = "wristband collection"
	desc = "A mix of colourable plastic wristbands."
	icon_state = "wristband_collection6"

CAPABILITIES(/obj/item/clothing/accessory/bracelet/material)
	configure(item_worn(worn_factors = TRAIT_NONE))
	param(nameof(default_material), pos = 1, overrides = TRUE)
	derives(nameof(default_material), PROC_REF(forced_material))
	setup(PROC_REF(find_material), mapload = TRUE)
	setup(PROC_REF(show_material_identity))
