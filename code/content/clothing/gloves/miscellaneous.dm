/obj/item/clothing/gloves/captain
	desc = "Regal blue gloves, with a nice gold trim. Swanky."
	name = "site manager's gloves"
	icon_state = "captain"
	item_state_slots = list(slot_r_hand_str = "blue", slot_l_hand_str = "blue")

/obj/item/clothing/gloves/cyborg
	desc = "beep boop borp"
	name = "cyborg gloves"
	icon_state = "black"
	item_state = "r_hands"

CAPABILITIES(/obj/item/clothing/gloves/cyborg)
	configure(item_protection(siemens = 1.0))

/obj/item/clothing/gloves/forensic
	desc = "Specially made gloves for forensic technicians. The luminescent threads woven into the material stand out under scrutiny."
	name = "forensic gloves"
	icon_state = "forensic"
	item_state = "black"

	resistance_flags = FIRE_PROOF

CAPABILITIES(/obj/item/clothing/gloves/forensic)
	configure(item_protection(permeability = 0.05, min_cold = GLOVES_MIN_COLD_PROTECTION_TEMPERATURE, max_heat = GLOVES_MAX_HEAT_PROTECTION_TEMPERATURE))

/obj/item/clothing/gloves/swat
	desc = "These tactical gloves are somewhat fire and impact-resistant."
	name = "\improper SWAT Gloves"
	icon_state = "swat"
	item_state = "swat"
	resistance_flags = FIRE_PROOF

CAPABILITIES(/obj/item/clothing/gloves/swat)
	configure(atom_rules(armor_spec = "melee=15;bullet=10;laser=10;energy=10;bomb=5"))
	configure(item_protection(siemens = 0.50, permeability = 0.05, min_cold = GLOVES_MIN_COLD_PROTECTION_TEMPERATURE, max_heat = GLOVES_MAX_HEAT_PROTECTION_TEMPERATURE))

/obj/item/clothing/gloves/combat // Combined effect of SWAT gloves and insulated gloves, with better protective stats.
	desc = "These military-grade tactical gloves protect the user from electrical shocks, fire, high-velocity impacts and varying temperatures." // Updated description.
	name = "combat gloves"
	icon_state = "swat"
	item_state = "swat"
	resistance_flags = FIRE_PROOF

CAPABILITIES(/obj/item/clothing/gloves/combat)
	configure(atom_rules(armor_spec = "melee=20;bullet=15;laser=15;energy=15;bomb=10"))
	configure(item_protection(siemens = 0, permeability = 0.05, min_cold = GLOVES_MIN_COLD_PROTECTION_TEMPERATURE, max_heat = GLOVES_MAX_HEAT_PROTECTION_TEMPERATURE))

/obj/item/clothing/gloves/sterile
	name = "sterile gloves"
	desc = "Sterile gloves."
	icon_state = "latex"
	item_state_slots = list(slot_r_hand_str = "white", slot_l_hand_str = "white")
	fingerprint_chance = 25

/// Sterile gloves start clean: their surface germs read 0 while unset, not GERM_LEVEL_AMBIENT.
/obj/item/clothing/gloves/sterile/germs()
	var/held = STATE_PEEK(src, atom_misc, surface_germs)
	return isnull(held) ? 0 : held

/obj/item/clothing/gloves/sterile/set_germs(value as num)
	STATE_SET(src, atom_misc, surface_germs, value == 0 ? null : value)

CAPABILITIES(/obj/item/clothing/gloves/sterile)
	configure(item_protection(siemens = 1.0, permeability = 0.01))
	configure(item_sounds(drop = SFX_ITEMS_DROP_RUBBER, pickup = SFX_ITEMS_PICKUP_RUBBER))

//TODO: Make inflating gloves a thing
/*/obj/item/clothing/gloves/sterile/proc/Inflate(/mob/living/carbon/human/user)
	user.visible_message(span_infoplain(span_bold("\The [src]") + " expands!"))
	qdel(src)*/

/obj/item/clothing/gloves/sterile/latex
	name = "latex gloves"
	desc = "Sterile latex gloves."

/obj/item/clothing/gloves/sterile/nitrile
	name = "nitrile gloves"
	desc = "Sterile nitrile gloves"
	icon_state = "nitrile"
	item_state = "ngloves"

/obj/item/clothing/gloves/botanic_leather
	desc = "These leather work gloves protect against thorns, barbs, prickles, spikes and other harmful objects of floral origin."
	name = "botanist's leather gloves"
	icon_state = "leather"
	item_state_slots = list(slot_r_hand_str = "lightbrown", slot_l_hand_str = "lightbrown")

CAPABILITIES(/obj/item/clothing/gloves/botanic_leather)
	configure(item_protection(permeability = 0.05, siemens = 0.75))
	configure(item_sounds(drop = SFX_ITEMS_DROP_LEATHER, pickup = SFX_ITEMS_PICKUP_LEATHER))

/obj/item/clothing/gloves/duty
	desc = "These brown duty gloves are made from a durable synthetic."
	name = "work gloves"
	icon_state = "work"
	item_state = "wgloves"

CAPABILITIES(/obj/item/clothing/gloves/duty)
	configure(atom_rules(armor_spec = "melee=10;bullet=10;laser=10;energy=5"))
	configure(item_protection(cold_parts = HANDS, min_cold = GLOVES_MIN_COLD_PROTECTION_TEMPERATURE, heat_parts = HANDS, max_heat = GLOVES_MAX_HEAT_PROTECTION_TEMPERATURE))
// If they resist lasers and energy they should help inulate against heat and cold.
/obj/item/clothing/gloves/tactical
	desc = "These brown tactical gloves are made from a durable synthetic, and have hardened knuckles."
	name = "tactical gloves"
	icon_state = "work"
	item_state = "wgloves"
	punch_force = 3

CAPABILITIES(/obj/item/clothing/gloves/tactical)
	configure(atom_rules(armor_spec = "melee=30;bullet=10;laser=10;energy=15;bomb=20"))
	configure(item_combat(force = 5))
	configure(item_protection(siemens = 0.75, permeability = 0.05))

/obj/item/clothing/gloves/vox
	desc = "These bizarre gauntlets seem to be fitted for... bird claws?"
	name = "insulated gauntlets"
	icon_state = "gloves-vox"
	item_state = "gloves-vox"
	flags = PHORONGUARD

	resistance_flags = FIRE_PROOF

CAPABILITIES(/obj/item/clothing/gloves/vox)
	configure(atom_rules(armor_spec = "melee=20;bullet=15;laser=10;energy=10;bomb=5;bio=30;rad=30"))
	fits_as(FIT_VOX)
	configure(item_protection(siemens = 0, permeability = 0.05, min_cold = GLOVES_MIN_COLD_PROTECTION_TEMPERATURE, max_heat = GLOVES_MAX_HEAT_PROTECTION_TEMPERATURE))
	configure(item_sounds(drop = SFX_ITEMS_DROP_METALBOOTS, pickup = SFX_ITEMS_PICKUP_TOOLBOX))



/obj/item/clothing/gloves/ranger
	var/glovecolor = "white" as text
	name = "ranger gloves"
	desc = "The gloves of the Rangers are the least memorable part. They're not even insulated in the show, so children \
	don't try and take apart a toaster with inadequate protection. They only serve to complete the fancy outfit."
	icon = 'icons/obj/clothing/ranger.dmi'
	icon_state = "ranger_gloves"

/obj/item/clothing/gloves/ranger/proc/apply_ranger_glove_name() as null
	if(icon_state == "ranger_gloves")
		name = "[glovecolor] ranger gloves"

/obj/item/clothing/gloves/ranger/black
	glovecolor = "black"

/obj/item/clothing/gloves/ranger/pink
	glovecolor = "pink"

/obj/item/clothing/gloves/ranger/green
	glovecolor = "green"

/obj/item/clothing/gloves/ranger/cyan
	glovecolor = "cyan"

/obj/item/clothing/gloves/ranger/orange
	glovecolor = "orange"

/obj/item/clothing/gloves/ranger/yellow
	glovecolor = "yellow"

/obj/item/clothing/gloves/waterwings
	name = "water wings"
	desc = "Swim aids designed to help a wearer float in water and learn to swim."
	icon_state = "waterwings"


/obj/item/clothing/gloves/weddingring
	name = "golden wedding ring"
	desc = "For showing your devotion to another person. It has a golden glimmer to it."
	icon_state = "wedring_g"
	item_state = "wedring_g"
	var/partnername = "" as text
	special_handling = TRUE


CAPABILITIES(/obj/item/clothing/gloves/weddingring)
	configure(item_worn(covers = TRAIT_NONE))
	op("engrave", in_hand(), label("Engrave"),
		asks(/datum/prompt/text, keeps = 0, fields = list("question" = "Would you like to change the holoengraving on the ring?", "title" = "Name your betrothed", "default" = "Bae", "max_len" = MAX_NAME_LEN, "name_text" = TRUE, "timeout" = 0)), then(PROC_REF(engraving_picked)))

/obj/item/clothing/gloves/weddingring/proc/engraving_picked(datum/act/op/A) as num
	var/datum/request/picked = A.answer
	set_partnername(text_or_null(picked.value))
	name = "[initial(name)] - [partnername]"
	return OP_OK

/obj/item/clothing/gloves/weddingring/silver
	name = "silver wedding ring"
	icon_state = "wedring_s"
	item_state = "wedring_s"

/obj/item/clothing/gloves/color
	name = "gloves"
	desc = "A pair of gloves, they don't look special in any way."
	item_state_slots = list(slot_r_hand_str = "white", slot_l_hand_str = "white")
	icon_state = "latex"

// Armor Versions Here
/obj/item/clothing/gloves/combat/knight
	desc = "ye olde armored gauntlets"
	name = "knight gauntlets"
	icon_state = "black"
	item_state = "black"

CAPABILITIES(/obj/item/clothing/gloves/combat/knight)
	configure(atom_rules(armor_spec = "melee=80;bullet=50;laser=10"))
	configure(item_protection(siemens = 2, permeability = 0.05, min_cold = GLOVES_MIN_COLD_PROTECTION_TEMPERATURE, max_heat = GLOVES_MAX_HEAT_PROTECTION_TEMPERATURE))

/obj/item/clothing/gloves/combat/knight/brown
	desc = "ye olde armored gauntlets"
	name = "knight gauntlets"
	icon_state = "brown"
	item_state = "brown"

// Costume Versions Here
/obj/item/clothing/gloves/combat/knight_costume
	desc = "ye olde armored gauntlets"
	name = "knight gauntlets"
	icon_state = "black"
	item_state = "black"

CAPABILITIES(/obj/item/clothing/gloves/combat/knight_costume)
	configure(atom_rules(armor_spec = ""))
	configure(item_protection(siemens = 2, permeability = 0.05, min_cold = GLOVES_MIN_COLD_PROTECTION_TEMPERATURE, max_heat = GLOVES_MAX_HEAT_PROTECTION_TEMPERATURE))

/obj/item/clothing/gloves/combat/knight_costume/brown
	desc = "ye olde armored gauntlets"
	name = "knight gauntlets"
	icon_state = "brown"
	item_state = "brown"

/obj/item/clothing/gloves/heavy_engineer
	desc = "Elbow-length insulated gloves, with added reinforcement. They'll keep your fingers and forearms just that little bit safer from things that might try to melt, mangle, or burn them. A tag on the inside of each glove reads \'PROPERTY OF ENGINEERING, RETURN IF FOUND\'."
	name = "heavy-duty engineering gloves"
	icon_state = "heavy_engi"
	item_state = "heavy_engi"
	flags = THICKMATERIAL
	sprite_sheets = list(
		SPECIES_TESHARI = 'icons/inventory/hands/mob_teshari.dmi',
		SPECIES_VOX = 'icons/inventory/hands/mob_vox.dmi',
		SPECIES_WEREBEAST = 'icons/inventory/hands/mob_werebeast.dmi')

CAPABILITIES(/obj/item/clothing/gloves/heavy_engineer)
	configure(atom_rules(armor_spec = "melee=10;bullet=10;laser=10;energy=5;bio=30;rad=30"))
	configure(item_protection(siemens = 0, permeability = 0.05, heat_parts = HANDS|ARMS, cold_parts = HANDS|ARMS, min_cold = GLOVES_MIN_COLD_PROTECTION_TEMPERATURE, max_heat = GLOVES_MAX_HEAT_PROTECTION_TEMPERATURE))


/obj/item/clothing/gloves/black/bloodletter
	desc = "A pair of ordinary looking black gloves. On closer examination, they seem somewhat well-made, with an almost metallic sheen to them."
	special_attack_type = /datum/unarmed_attack/hardclaws

CAPABILITIES(/obj/item/clothing/gloves/black/bloodletter)
	configure(atom_rules(description_fluff = "A prohibited concealed weapon, the Melee Grip Reinforcement system is the product of the military applications of nanotechnology. The striking face of the glove hardens in response to impact, producing monofilament blades from the knuckles to greatly enhance the wearer's close-combat lethality."))

/// Its sprite follows the colour it was given (a custom item with its own sprite keeps it).
/obj/item/clothing/gloves/ranger/draw(datum/look/look)
	..()
	if(look.state_so_far(src) == "ranger_gloves")
		look.state("[glovecolor]_ranger_gloves")

CAPABILITIES(/obj/item/clothing/gloves/ranger)
	setup(PROC_REF(apply_ranger_glove_name))
