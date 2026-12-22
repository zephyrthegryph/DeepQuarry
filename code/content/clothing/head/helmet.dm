/obj/item/clothing/head/helmet
	name = "helmet"
	desc = "Standard Security gear. Protects the head from impacts."
	icon_state = "helmet"
	valid_accessory_slots = (ACCESSORY_SLOT_HELM_C)
	restricted_accessory_slots = (ACCESSORY_SLOT_HELM_C)
	flags = THICKMATERIAL
	w_class = ITEMSIZE_NORMAL
	ear_protection = 1
	resistance_flags = FIRE_PROOF

/obj/item/clothing/head/helmet/solgov
	name = "\improper Solar Confederate Government helmet"
	desc = "A helmet painted in Peacekeeper blue. Stands out like a sore thumb."
	icon_state = "helmet_sol"
	valid_accessory_slots = NONE

/obj/item/clothing/head/helmet/solgov/command
	name = "command helmet"
	desc = "A helmet with 'Solar Confederate Government' printed on the back in gold lettering."
	icon_state = "helmet_command"

/obj/item/clothing/head/helmet/solgov/security
	name = "security helmet"
	desc = "A helmet with 'MASTER AT ARMS' printed on the back in silver lettering."
	icon_state = "helmet_security"

/obj/item/clothing/head/helmet/nt
	name = "\improper NanoTrasen helmet"
	desc = "A helmet with 'CORPORATE SECURITY' printed on the back in red lettering."
	icon_state = "helmet_nt"

/obj/item/clothing/head/helmet/pcrc
	name = "\improper PCRC helmet"
	desc = "A helmet with 'PRIVATE SECURITY' printed on the back in cyan lettering."
	icon_state = "helmet_pcrc"

/obj/item/clothing/head/helmet/tac
	name = "tactical helmet"
	desc = "A tan helmet made from advanced ceramic. Comfortable and robust."
	icon_state = "helmet_tac"

CAPABILITIES(/obj/item/clothing/head/helmet/tac)
	configure(atom_rules(armor_spec = "melee=50;bullet=60;laser=60;energy=45;bomb=30"))
	configure(item_protection(siemens = 0.6))

/obj/item/clothing/head/helmet/merc
	name = "combat helmet"
	desc = "A heavily reinforced helmet painted with red markings. Feels like it could take a lot of punishment."
	icon_state = "helmet_merc"

CAPABILITIES(/obj/item/clothing/head/helmet/merc)
	configure(atom_rules(armor_spec = "melee=70;bullet=70;laser=70;energy=35;bomb=30"))
	configure(item_protection(siemens = 0.5))

/obj/item/clothing/head/helmet/riot
	name = "riot helmet"
	desc = "It's a helmet specifically designed to protect against close range attacks."
	icon_state = "riot"
	item_state_slots = list(slot_r_hand_str = "swat", slot_l_hand_str = "swat")
	valid_accessory_slots = NONE
	special_handling = TRUE
	var/name_descriptor = "riot helmet" as text // for visor toggle messages

CAPABILITIES(/obj/item/clothing/head/helmet/riot)
	configure(atom_rules(armor_spec = "melee=80;bullet=10;laser=10;energy=10"))
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_visor)))
	configure(item_protection(siemens = 0.7))
	op("riot_visor_self", in_hand(), label("Toggle visor"), then(PROC_REF(riot_visor_self)))

/// Old attack_self.
/obj/item/clothing/head/helmet/riot/proc/riot_visor_self(datum/act/op/A) as null
	var/mob/user = A.actor
	if(src.icon_state == initial(icon_state))
		set_icon_state("[icon_state]up")
		to_chat(user, "You raise the visor on the [name_descriptor].") // Visor toggle messages
	else
		set_icon_state(initial(icon_state))
		to_chat(user, "You lower the visor on the [name_descriptor].") // Visor toggle messages

/obj/item/clothing/head/helmet/laserproof
	name = "ablative helmet"
	desc = "It's a helmet specifically designed to protect against energy projectiles."
	icon_state = "helmet_reflec"
	item_state_slots = list(slot_r_hand_str = "helmet", slot_l_hand_str = "helmet")
	valid_accessory_slots = NONE

CAPABILITIES(/obj/item/clothing/head/helmet/laserproof)
	configure(atom_rules(armor_spec = "melee=10;bullet=10;laser=80;energy=50"))
	configure(item_protection(siemens = 0.1))

/obj/item/clothing/head/helmet/bulletproof
	name = "bullet-resistant helmet"
	desc = "It's a helmet specifically designed to protect against ballistic projectiles."
	icon_state = "helmet_bulletproof"
	item_state_slots = list(slot_r_hand_str = "helmet", slot_l_hand_str = "helmet")
	valid_accessory_slots = NONE

CAPABILITIES(/obj/item/clothing/head/helmet/bulletproof)
	configure(atom_rules(armor_spec = "melee=10;bullet=80;laser=10;energy=10"))
	configure(item_protection(siemens = 0.7))

/obj/item/clothing/head/helmet/combat
	name = "combat helmet"
	desc = "It's a general purpose combat helmet, designed to protect against typical dangers to your head."
	icon_state = "helmet_combat"
	item_state_slots = list(slot_r_hand_str = "helmet", slot_l_hand_str = "helmet")
	valid_accessory_slots = NONE

CAPABILITIES(/obj/item/clothing/head/helmet/combat)
	configure(atom_rules(armor_spec = "melee=50;bullet=50;laser=50;energy=30;bomb=30"))
	configure(item_worn(hides = HIDEEARS|HIDEEYES|BLOCKHEADHAIR))
	configure(item_protection(siemens = 0.6))

/obj/item/clothing/head/helmet/flexitac
	name = "tactical light helmet"
	desc = "A tan helmet made from advanced ceramic with an integrated tactical flashlight."
	icon_state = "flexitac"
	light_overlay = "helmet_light_dual_green"

CAPABILITIES(/obj/item/clothing/head/helmet/flexitac)
	configure(atom_rules(armor_spec = "melee=40;bullet=40;laser=60;energy=35;bomb=30"))
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_head_light)))
	configure(light_glow(range = 6))
	configure(item_protection(siemens = 0.6, min_cold = T0C - 20, cold_parts = HEAD))

/obj/item/clothing/head/helmet/explorer
	name = "explorer hood"
	desc = "An armoured hood for exploring harsh environments."
	icon_state = "explorer"
	flags = THICKMATERIAL

CAPABILITIES(/obj/item/clothing/head/helmet/explorer)
	configure(atom_rules(armor_spec = "melee=30;bullet=20;laser=20;energy=20;bomb=35;bio=75;rad=35"))
	configure(item_protection(min_cold = SPACE_SUIT_MIN_COLD_PROTECTION_TEMPERATURE, siemens = 0.9))

/obj/item/clothing/head/helmet/swat
	name = "\improper SWAT helmet"
	desc = "They're often used by highly trained SWAT Officers."
	icon_state = "swat"

CAPABILITIES(/obj/item/clothing/head/helmet/swat)
	configure(atom_rules(armor_spec = "melee=80;bullet=60;laser=50;energy=25;bomb=50;bio=10"))
	configure(item_worn(hides = HIDEEARS|HIDEEYES|BLOCKHEADHAIR))
	configure(item_protection(cold_parts = HEAD, min_cold = SPACE_HELMET_MIN_COLD_PROTECTION_TEMPERATURE, siemens = 0.5))

/obj/item/clothing/head/helmet/alien
	name = "alien helmet"
	desc = "It's quite larger than your head, but it might still protect it."
	icon_state = "alienhelmet"
	valid_accessory_slots = NONE

CAPABILITIES(/obj/item/clothing/head/helmet/alien)
	configure(atom_rules(armor_spec = "melee=50;bullet=50;laser=50;energy=50;bomb=50;rad=40"))
	configure(item_protection(siemens = 0.4))

/obj/item/clothing/head/helmet/alien/tank
	name = "alien warhelm"

/obj/item/clothing/head/helmet/thunderdome
	name = "\improper Thunderdome helmet"
	desc = span_italics("'Let the battle commence!'")
	icon_state = "thunderdome"

CAPABILITIES(/obj/item/clothing/head/helmet/thunderdome)
	configure(atom_rules(armor_spec = "melee=80;bullet=60;laser=50;energy=10;bomb=25;bio=10"))
	configure(item_protection(cold_parts = HEAD, min_cold = SPACE_HELMET_MIN_COLD_PROTECTION_TEMPERATURE, siemens = 1))

/obj/item/clothing/head/helmet/gladiator
	name = "gladiator helmet"
	desc = "Ave, Imperator, morituri te salutant."
	icon_state = "gladiator"
	item_state_slots = list(slot_r_hand_str = "vhelmet", slot_l_hand_str = "vhelmet")
	valid_accessory_slots = NONE

CAPABILITIES(/obj/item/clothing/head/helmet/gladiator)
	configure(item_worn(hides = HIDEMASK|HIDEEARS|HIDEEYES|BLOCKHAIR))
	configure(item_protection(siemens = 1))

/obj/item/clothing/head/helmet/tactical
	name = "tactical helmet"
	desc = "An armored helmet capable of being fitted with a multitude of attachments."
	icon_state = "swathelm"
	item_state_slots = list(slot_r_hand_str = "swat", slot_l_hand_str = "swat")
	sprite_sheets = list(
		SPECIES_TAJARAN = 'icons/inventory/head/mob_tajaran.dmi',
		SPECIES_UNATHI = 'icons/inventory/head/mob_unathi.dmi',
		)

	valid_accessory_slots = NONE

CAPABILITIES(/obj/item/clothing/head/helmet/tactical)
	configure(atom_rules(armor_spec = "melee=60;bullet=60;laser=60;energy=40;bomb=40"))
	configure(item_worn(hides = HIDEEARS|BLOCKHAIR))
	configure(item_protection(siemens = 0.7))

/obj/item/clothing/head/helmet/augment
	name = "Augment Array"
	desc = "A helmet with optical and cranial augments coupled to it."
	icon_state = "v62"
	item_state_slots = list(slot_r_hand_str = "head_m", slot_l_hand_str = "head_m")
	valid_accessory_slots = NONE

CAPABILITIES(/obj/item/clothing/head/helmet/augment)
	configure(atom_rules(armor_spec = "melee=80;bullet=60;laser=50;energy=25;bomb=50;bio=10"))
	configure(item_worn(hides = HIDEEARS|HIDEEYES|BLOCKHEADHAIR))
	configure(item_protection(cold_parts = HEAD, min_cold = SPACE_HELMET_MIN_COLD_PROTECTION_TEMPERATURE, siemens = 0.5))

//Non-hardsuit ERT helmets.
/obj/item/clothing/head/helmet/ert
	name = "emergency response team helmet"
	desc = "An in-atmosphere helmet worn by members of the NanoTrasen Emergency Response Team. Protects the head from impacts."
	icon_state = "erthelmet_cmd"
	item_state_slots = list(slot_r_hand_str = "syndicate-helm-green", slot_l_hand_str = "syndicate-helm-green")
	valid_accessory_slots = NONE

//Commander
/obj/item/clothing/head/helmet/ert/command
	name = "emergency response team commander helmet"
	desc = "An in-atmosphere helmet worn by the commander of a NanoTrasen Emergency Response Team. Has blue highlights."

//Security
/obj/item/clothing/head/helmet/ert/security
	name = "emergency response team security helmet"
	desc = "An in-atmosphere helmet worn by security members of the NanoTrasen Emergency Response Team. Has red highlights."
	icon_state = "erthelmet_sec"

//Engineer
/obj/item/clothing/head/helmet/ert/engineer
	name = "emergency response team engineer helmet"
	desc = "An in-atmosphere helmet worn by engineering members of the NanoTrasen Emergency Response Team. Has orange highlights."
	icon_state = "erthelmet_eng"

//Medical
/obj/item/clothing/head/helmet/ert/medical
	name = "emergency response team medical helmet"
	desc = "A set of armor worn by medical members of the NanoTrasen Emergency Response Team. Has red and white highlights."
	icon_state = "erthelmet_med"


/obj/item/clothing/head/helmet/solgov
	name = "peacekeeper helmet"
	desc = "A helmet painted in Peacekeeper blue. Stands out like a sore thumb."

/obj/item/clothing/head/helmet/solgov/command
	name = "peacekeeper commander helmet"
	desc = "A more sophisticated helmet painted in Peacekeeper blue. Stands out like a sore thumb."

/obj/item/clothing/head/helmet/combat/USDF
	name = "marine helmet"
	desc = "If you wanna to keep your brain inside yo' head, you'd best put this on!"
	icon_state = "unsc_helm"
	item_state = "unsc_helm"

/obj/item/clothing/head/helmet/combat/imperial
	name = "imperial soldier helmet"
	desc = "Veni, vidi, vici; I came, I saw, I conquered."
	icon_state = "ge_helm"

/obj/item/clothing/head/helmet/combat/imperial/centurion
	name = "imperial centurion helmet"
	desc = "Vendi, vidi, visa; I came, I saw, I realised this hat was too expensive."
	icon_state = "ge_helmcent"

// Armor Versions Here
/obj/item/clothing/head/helmet/combat/crusader
	name = "crusader helmet"
	desc = "ye olde armored helmet"
	icon_state = "crusader"

CAPABILITIES(/obj/item/clothing/head/helmet/combat/crusader)
	configure(atom_rules(armor_spec = "melee=80;bullet=50;laser=10"))
	configure(item_protection(siemens = 2))

/obj/item/clothing/head/helmet/combat/bedevere
	name = "bedevere's helmet"
	desc = "ye olde armored helmet"
	icon_state = "bedevere_helmet"
	tint = TINT_HEAVY

	var/base_state as text|null
	var/up = FALSE as num
	special_handling = TRUE

CAPABILITIES(/obj/item/clothing/head/helmet/combat/bedevere)
	configure(atom_rules(armor_spec = "melee=80;bullet=50;laser=10"))
	configure(item_protection(siemens = 2))
	op("bedevere_visor_self", in_hand(), label("Toggle visor"), then(PROC_REF(bedevere_visor_self)))
	op("bedevere_toggle_verb", inputs(hand(), menu(button = "Adjust helmet visor")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Adjust helmet visor"), when(carried()), then(PROC_REF(bedevere_toggle_verb_op)))

/// The bedevere_toggle_verb op: the verb's effect, as the old resolver ran it.
/obj/item/clothing/head/helmet/combat/bedevere/proc/bedevere_toggle_verb_op(datum/act/op/A) as num
	bedevere_toggle_verb(A.actor, A.held)
	return OP_OK

/// Old attack_self.
/obj/item/clothing/head/helmet/combat/bedevere/proc/bedevere_visor_self(datum/act/op/A) as null
	var/mob/user = A.actor
	bedevere_toggle_verb(user)

/// Old verb "Adjust helmet visor".
/obj/item/clothing/head/helmet/combat/bedevere/proc/bedevere_toggle_verb(mob/user, obj/item/held) as null
	if(!base_state)
		base_state = icon_state

	if(user.canmove && !user.stat && !user.restrained())
		if(src.up)
			src.up = !src.up
			set_body_parts_covered(worn_of(src).covers | ((EYES|FACE)))
			set_flags_inv(worn_of(src).hides | ((HIDEMASK|HIDEEARS|HIDEEYES|HIDEFACE)))
			set_icon_state(base_state)
			tint = initial(tint)
			to_chat(user, "You flip the [src] down to protect yourself from the horrors of this universe. Narry a creature shall harm you with its beams of light.")
			play_sfx(src, SFX_MACHINES_HATCH_OPEN)
		else
			src.up = !src.up
			set_body_parts_covered(worn_of(src).covers & (~(EYES|FACE)))
			set_flags_inv(worn_of(src).hides & (~(HIDEMASK|HIDEEARS|HIDEEYES|HIDEFACE)))
			set_icon_state("[base_state]_up")
			tint = TINT_NONE
			to_chat(user, "You push the [src] up out of your face, ineffectively clearing your vision.")
			play_sfx(src, SFX_MACHINES_HATCH_OPEN)
		user.update_mob_action_buttons()

// Costume Versions Here
/obj/item/clothing/head/helmet/combat/crusader_costume
	name = "crusader costume helmet"
	desc = "ye olde armored helmet"
	icon_state = "crusader"

CAPABILITIES(/obj/item/clothing/head/helmet/combat/crusader_costume)
	configure(atom_rules(armor_spec = ""))
	configure(item_protection(siemens = 1))

/obj/item/clothing/head/helmet/combat/bedevere_costume
	name = "bedevere's costume helmet"
	desc = "ye olde armored helmet"
	icon_state = "bedevere_helmet"
	tint = TINT_HEAVY

	var/base_state as text|null
	var/up = FALSE as num
	special_handling = TRUE

CAPABILITIES(/obj/item/clothing/head/helmet/combat/bedevere_costume)
	configure(atom_rules(armor_spec = ""))
	configure(item_protection(siemens = 1))
	op("bedevere_costume_visor_self", in_hand(), label("Toggle visor"), then(PROC_REF(bedevere_costume_visor_self)))
	op("bedevere_costume_toggle_verb", inputs(hand(), menu(button = "Adjust helmet visor")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Adjust helmet visor"), when(carried()), then(PROC_REF(bedevere_costume_toggle_verb_op)))

/// The bedevere_costume_toggle_verb op: the verb's effect, as the old resolver ran it.
/obj/item/clothing/head/helmet/combat/bedevere_costume/proc/bedevere_costume_toggle_verb_op(datum/act/op/A) as num
	bedevere_costume_toggle_verb(A.actor, A.held)
	return OP_OK

/// Old attack_self.
/obj/item/clothing/head/helmet/combat/bedevere_costume/proc/bedevere_costume_visor_self(datum/act/op/A) as null
	var/mob/user = A.actor
	bedevere_costume_toggle_verb(user)

/// Old verb "Adjust helmet visor".
/obj/item/clothing/head/helmet/combat/bedevere_costume/proc/bedevere_costume_toggle_verb(mob/user, obj/item/held) as null
	if(!base_state)
		base_state = icon_state

	if(user.canmove && !user.stat && !user.restrained())
		if(src.up)
			src.up = !src.up
			set_body_parts_covered(worn_of(src).covers | ((EYES|FACE)))
			set_flags_inv(worn_of(src).hides | ((HIDEMASK|HIDEEARS|HIDEEYES|HIDEFACE)))
			set_icon_state(base_state)
			tint = initial(tint)
			to_chat(user, "You flip the [src] down to protect yourself from the horrors of this universe. Narry a creature shall harm you with its beams of light.")
			play_sfx(src, SFX_MACHINES_HATCH_OPEN)
		else
			src.up = !src.up
			set_body_parts_covered(worn_of(src).covers & (~(EYES|FACE)))
			set_flags_inv(worn_of(src).hides & (~(HIDEMASK|HIDEEARS|HIDEEYES|HIDEFACE)))
			set_icon_state("[base_state]_up")
			tint = TINT_NONE
			to_chat(user, "You push the [src] up out of your face, ineffectively clearing your vision.")
			play_sfx(src, SFX_MACHINES_HATCH_OPEN)
		user.update_mob_action_buttons()

CAPABILITIES(/obj/item/clothing/head/helmet/solgov)
	configure(atom_rules(armor_spec = "melee=50;bullet=50;laser=50;energy=25;bomb=30"))

CAPABILITIES(/obj/item/clothing/head/helmet/alien/tank)
	configure(atom_rules(armor_spec = "melee=70;bullet=70;laser=70;energy=70;bomb=70;rad=40"))

CAPABILITIES(/obj/item/clothing/head/helmet/ert)
	configure(atom_rules(armor_spec = "melee=62;bullet=50;laser=50;energy=35;bomb=10;bio=2"))
