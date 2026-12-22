MATERIAL_MIX(/obj/item/rig/ch/precursor, list(MAT_PLASTEEL = 1200, MAT_GOLD = 500, MAT_GRAPHITE = 800, MAT_OSMIUM = 300, MAT_PLASTIC = 600, MAT_VERDANTIUM = 750, MAT_MORPHIUM = 2000))
/obj/item/rig/ch/precursor
	name = "xenotech hardsuit control module"
	desc = "A purple hardsuit gleaming with energy and alien metals."
	suit_type = "precursor hardsuit"
	icon = 'icons/obj/rig_modules_ch.dmi'
	icon_state = "precursor_rig"
	var/block_chance = 15 as num

	chest_type = /obj/item/clothing/suit/space/rig/ch/precursor
	helm_type = /obj/item/clothing/head/helmet/space/rig/ch/precursor
	glove_type = /obj/item/clothing/gloves/gauntlets/rig/ch/precursor
	boot_type = /obj/item/clothing/shoes/magboots/rig/ch/precursor

	req_access = list()
	req_one_access = list()

CAPABILITIES(/obj/item/rig/ch/precursor)
	configure(atom_rules(armor_spec = "melee=50;bullet=50;laser=70;energy=70;bomb=60;bio=100;rad=80"))
	configure(item_worn(worn_factors = TRAIT_NONE))

/obj/item/clothing/suit/space/rig/ch/precursor
	name = "protective vest"
	icon = 'icons/obj/clothing/spacesuits_ch.dmi'
	icon_state = "precursor_rig"
	desc = "Light weight but oddly protective plating."
	var/block_chance = 15 as num

/obj/item/clothing/head/helmet/space/rig/ch/precursor
	name = "helmet"
	icon = 'icons/obj/clothing/hats_ch.dmi'
	icon_state = "precursor_rig"
	desc = "A protective dome for your head."
	var/block_chance = 15 as num

/obj/item/clothing/gloves/gauntlets/rig/ch/precursor
	name = "gloves"
	icon = 'icons/obj/clothing/gloves_ch.dmi'
	icon_state = "precursor_rig"
	desc = "Gloves created with alien tech"
	var/block_chance = 15 as num

/obj/item/clothing/shoes/magboots/rig/ch/precursor
	name = "boots"
	icon = 'icons/obj/clothing/shoes_ch.dmi'
	icon_state = "precursor_rig"
	desc = "A pair of grabby boots"
	var/block_chance = 15 as num

/obj/item/rig/ch/precursor/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(prob(block_chance))
		user.visible_message(span_danger("\The [src] completely absorbs [attack_text]!"))
		return TRUE
	return FALSE

/obj/item/clothing/suit/space/rig/ch/precursor/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(prob(block_chance))
		user.visible_message(span_danger("\The [src] completely absorbs [attack_text]!"))
		return TRUE
	return FALSE

/obj/item/clothing/head/helmet/space/rig/ch/precursor/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(prob(block_chance))
		user.visible_message(span_danger("\The [src] completely absorbs [attack_text]!"))
		return TRUE
	return FALSE

/obj/item/clothing/gloves/gauntlets/rig/ch/precursor/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(prob(block_chance))
		user.visible_message(span_danger("\The [src] completely absorbs [attack_text]!"))
		return TRUE
	return FALSE

/obj/item/clothing/shoes/magboots/rig/ch/precursor/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(prob(block_chance))
		user.visible_message(span_danger("\The [src] completely absorbs [attack_text]!"))
		return TRUE
	return FALSE
