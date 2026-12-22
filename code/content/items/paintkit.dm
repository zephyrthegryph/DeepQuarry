/obj/item/kit
	icon_state = "modkit"
	icon = 'icons/obj/device.dmi'
	w_class = ITEMSIZE_SMALL
	var/new_name = "custom item" as text
	var/new_desc = "A custom item." as text
	var/new_icon as text|null
	var/new_icon_file //: /icon|null
	var/new_icon_override_file //: /icon|null
	var/uses = 1 as num        // Uses before the kit deletes itself.
	var/list/allowed_types //: list(null|path|text)

/obj/item/kit/examine()
	. = ..()
	. += "It has [uses] use\s left."

/obj/item/kit/proc/use(amt as num, mob/user) as null
	uses -= amt
	play_sfx(src, SFX_ITEMS_SCREWDRIVER)
	if(uses<1)
		user.drop_item()
		consume(src, user)

/obj/item/kit/proc/can_customize(obj/item/I) as num
	return is_type_in_list(I, allowed_types)

/obj/item/kit/proc/set_info(kit_name as text, kit_desc as text, kit_icon as text, kit_icon_file /*: /icon */ = CUSTOM_ITEM_OBJ, kit_icon_override_file /*: /icon */ = CUSTOM_ITEM_MOB, additional_data as text) as null
	new_name = kit_name
	new_desc = kit_desc
	new_icon = kit_icon
	new_icon_file = kit_icon_file
	new_icon_override_file = kit_icon_override_file

	for(var/path in splittext(additional_data, ", "))
		var/allowed_path = text2type(path)
		LAZYOR(allowed_types, allowed_path)

/obj/item/kit/proc/customize(obj/item/I, mob/user) as null
	if(can_customize(I))
		I.name = new_name ? new_name : I.name
		I.desc = new_desc ? new_desc : I.desc
		I.set_icon(new_icon_file ? new_icon_file : I.icon)
		I.set_icon_override(new_icon_override_file ? new_icon_override_file : I.icon_override)
		if(new_icon)
			I.set_icon_state(new_icon)
		if(istype(I, /obj/item/clothing/under))
			var/obj/item/clothing/under/U = I
			U.worn_state = I.icon_state
			U.update_rolldown_status()
		use(1, user)

/**
 * Generic use: a customisation kit on any item (the kit_customize ops of CAPABILITIES(/obj/item)). It goes ahead of every other item
 * interaction, as the old /obj/item/attackby override ran before the converted ones,
 * except on suits whose own handling ran first and could refuse it (a worn voidsuit,
 * a protean rig): there it goes last.
 */
/obj/item/proc/kit_goes_last(datum/act/A) /*returns: path*/
	var/static/list/kit_last_types /*: list(path) */ = list(
		/obj/item/clothing/head/helmet/space/void,
		/obj/item/clothing/suit/space/void,
		/obj/item/clothing/suit/storage/hooded,
		/obj/item/rig,
	)
	for(var/kit_last_type in kit_last_types)
		if(ispath(type, kit_last_type))
			return null
	return /datum/msg/req_failed

/// Requirement: the kit goes ahead of the item's other uses (everything but the suits above).
/obj/item/proc/kit_goes_first(datum/act/A) /*returns: path*/
	return isnull(kit_goes_last(A)) ? /datum/msg/req_failed : null

/// Old attackby: a kit customises the item if it can. Either way nothing else handles the kit.
/obj/item/proc/interaction_kit_customize(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/kit/K = A.held
	K.customize(src, user)
	return OP_PASS

// Root hardsuit kit defines.
// Icons for modified hardsuits need to be in the proper .dmis because suit cyclers may cock them up.
/obj/item/kit/suit
	name = "voidsuit modification kit"
	desc = "A kit for modifying a voidsuit."
	uses = 2
	var/new_light_overlay as text|null

/obj/item/kit/suit/can_customize(obj/item/I)
	return istype(I, /obj/item/clothing/head/helmet/space/void) || istype(I, /obj/item/clothing/suit/space/void) || istype(I, /obj/item/clothing/suit/storage/hooded)

/obj/item/kit/suit/set_info(kit_name as text, kit_desc as text, kit_icon as text, kit_icon_file /*: /icon */ = CUSTOM_ITEM_OBJ, kit_icon_override_file /*: /icon */ = CUSTOM_ITEM_MOB, additional_data as text)
	..()

	new_light_overlay = text_or_null(additional_data)

/obj/item/kit/suit/customize(obj/item/I, mob/user)
	if(can_customize(I))
		if(istype(I, /obj/item/clothing/head/helmet/space/void))
			var/obj/item/clothing/head/helmet/space/void/helmet = I
			helmet.name = "[new_name] suit helmet"
			helmet.desc = new_desc
			helmet.set_icon_state("[new_icon]_helmet")
			helmet.set_item_state("[new_icon]_helmet")
			if(new_icon_file)
				helmet.set_icon(new_icon_file)
			if(new_icon_override_file)
				helmet.set_icon_override(new_icon_override_file)
			if(new_light_overlay)
				helmet.set_light_overlay(new_light_overlay)
			to_chat(user, "You set about modifying the helmet into [helmet].")
			var/mob/living/carbon/human/H = user
			if(istype(H))
				helmet.restrict_fit(list(H.species.get_bodytype(H)))
		else if(istype(I, /obj/item/clothing/suit/storage/hooded))
			var/obj/item/clothing/suit/storage/hooded/suit = I
			suit.name = "[new_name] suit"
			suit.desc = new_desc
			suit.set_icon_state("[new_icon]_suit")
			suit.set_toggleicon("[new_icon]_suit")
			var/obj/item/clothing/head/hood/S = suit.hood
			S.set_icon_state("[new_icon]_helmet")
			if(new_icon_file)
				suit.set_icon(new_icon_file)
				S.set_icon(new_icon_file)
			if(new_icon_override_file)
				suit.set_icon_override(new_icon_override_file)
				S.set_icon_override(new_icon_override_file)
			to_chat(user, "You set about modifying the suit into [suit].")
		else
			var/obj/item/clothing/suit/space/void/suit = I
			suit.name = "[new_name] voidsuit"
			suit.desc = new_desc
			suit.set_icon_state("[new_icon]_suit")
			suit.set_item_state("[new_icon]_suit")
			if(new_icon_file)
				suit.set_icon(new_icon_file)
			if(new_icon_override_file)
				suit.set_icon_override(new_icon_override_file)
			to_chat(user, "You set about modifying the suit into [suit].")
			if(istype(user, /mob/living/carbon/human))
				var/mob/living/carbon/human/H = user
				suit.restrict_fit(list(H.species.get_bodytype(H)))
		use(1,user)

/obj/item/kit/suit/rig
	name = "rig modification kit"
	desc = "A kit for modifying a rigsuit."
	uses = 1

/obj/item/kit/suit/rig/customize(obj/item/I, mob/user)
	var/obj/item/rig/RIG = I
	RIG.suit_state = new_icon
	RIG.set_item_state(new_icon)
	RIG.suit_type = "customized [initial(RIG.suit_type)]"
	RIG.name = "[new_name]"
	RIG.desc = new_desc
	RIG.set_icon(new_icon_file)
	RIG.set_icon_state(new_icon)
	RIG.set_icon_override(new_icon_override_file)
	for(var/obj/item/piece in list(RIG.gloves,RIG.helmet,RIG.boots,RIG.chest))
		if(!istype(piece))
			continue
		piece.name = "[RIG.suit_type] [initial(piece.name)]"
		piece.desc = "It seems to be part of a [RIG.name]."
		piece.set_icon_state("[RIG.suit_state]")
		if(istype(piece, /obj/item/clothing/shoes))
			piece.set_icon('icons/mob/custom_items_rig_boots.dmi')
			piece.set_icon_override('icons/mob/custom_items_rig_boots.dmi')
		if(istype(piece, /obj/item/clothing/suit))
			piece.set_icon('icons/mob/custom_items_rig_suit.dmi')
			piece.set_icon_override('icons/mob/custom_items_rig_suit.dmi')
		if(istype(piece, /obj/item/clothing/head))
			piece.set_icon('icons/mob/custom_items_rig_helmet.dmi')
			piece.set_icon_override('icons/mob/custom_items_rig_helmet.dmi')
		if(istype(piece, /obj/item/clothing/gloves))
			piece.set_icon('icons/mob/custom_items_rig_gloves.dmi')
			piece.set_icon_override('icons/mob/custom_items_rig_gloves.dmi')
	if(RIG.helmet && istype(RIG.helmet, /obj/item/clothing/head/helmet) && new_light_overlay)
		var/obj/item/clothing/head/helmet/H = RIG.helmet
		H.set_light_overlay(new_light_overlay)
	use(1,user)

/obj/item/kit/suit/rig/can_customize(obj/item/I)
	return istype(I, /obj/item/rig)

/obj/item/kit/suit/rig/debug
	new_name = "debug suit"
	new_desc = "This is a test"
	new_icon = "debug"
	new_icon_file = CUSTOM_ITEM_OBJ
	new_icon_override_file = CUSTOM_ITEM_MOB

/obj/item/kit/paint
	name = "mecha customisation kit"
	desc = "A kit containing all the needed tools and parts to repaint a mech."
	var/removable = null //: num|null

/obj/item/kit/paint/can_customize(obj/mecha/M)
	if(!istype(M))
		return 0

	for(var/type in allowed_types)
		if(type == M.mecha_base_state())
			return 1

/obj/item/kit/paint/set_info(kit_name as text, kit_desc as text, kit_icon as text, kit_icon_file /*: /icon */ = CUSTOM_ITEM_OBJ, kit_icon_override_file /*: /icon */ = CUSTOM_ITEM_MOB, additional_data as text)
	..()

	allowed_types = splittext(additional_data, ", ")

/obj/item/kit/paint/examine()
	. = ..()
	. += "This kit will convert an exosuit into: [new_name]."
	. += "This kit can be used on the following exosuit models:"
	for(var/exotype in allowed_types)
		. += "- [capitalize(exotype)]"

/obj/item/kit/paint/customize(obj/mecha/M, mob/user)
	if(!can_customize(M))
		to_chat(user, "That kit isn't meant for use on this class of exosuit.")
		return

	if(M?.slot_item(MECHA_SLOT_PILOT))
		to_chat(user, "You can't customize a mech while someone is piloting it - that would be unsafe!")
		return

	act_message(user, src, others = "%U% opens %T% and spends some quality time customising [M].")
	M.name = new_name
	M.desc = new_desc
	if(new_icon_file)
		M.set_icon(new_icon_file)
	M.set_initial_icon(new_icon)
	use(1, user)

/// Old /obj/mecha/attackby override: a paint kit customises the mech. Declared in mecha.dm.
/obj/mecha/proc/interaction_mecha_paint_kit(mob/user, obj/item/W) as num
	if(!istype(W, /obj/item/kit/paint))
		return FALSE
	var/obj/item/kit/paint/P = W
	P.customize(src, user)
	return TRUE

//Ripley APLU kits.
/obj/item/kit/paint/ripley
	name = "\"Classic\" APLU customisation kit"
	new_name = "APLU \"Classic\""
	new_desc = "A very retro APLU unit; didn't they retire these back in 2543?"
	new_icon = "ripley-old"
	allowed_types = list("ripley")
	var/showpilot = TRUE as num

/obj/item/kit/paint/ripley/customize(obj/mecha/M, mob/user)
	if(!istype(M)) //Kicks it back and gives proper error text.
		return ..()
	if(showpilot)
		M.set_show_pilot(TRUE)
		M.set_pilot_lift(5)
	else
		M.set_show_pilot(FALSE)
		M.set_pilot_lift(0)
	. = ..() //Has to be done AFTER show_pilot being set in order to update the icon properly.

/obj/item/kit/paint/ripley/death
	name = "\"Reaper\" APLU customisation kit"
	new_name = "APLU \"Reaper\""
	new_desc = "A terrifying, grim power loader. Why do those clamps have spikes?"
	new_icon = "deathripley"
	allowed_types = list("ripley","firefighter")
	showpilot = FALSE

/obj/item/kit/paint/ripley/flames_red
	name = "\"Firestarter\" APLU customisation kit"
	new_name = "APLU \"Firestarter\""
	new_desc = "A standard APLU exosuit with stylish orange flame decals."
	new_icon = "ripley_flames_red"
	showpilot = FALSE

/obj/item/kit/paint/ripley/flames_blue
	name = "\"Burning Chrome\" APLU customisation kit"
	new_name = "APLU \"Burning Chrome\""
	new_desc = "A standard APLU exosuit with stylish blue flame decals."
	new_icon = "ripley_flames_blue"
	showpilot = FALSE

// Durand kits.
/obj/item/kit/paint/durand
	name = "\"Classic\" Durand customisation kit"
	new_name = "Durand \"Classic\""
	new_desc = "An older model of Durand combat exosuit. This model was retired for rotating a pilot's torso 180 degrees."
	new_icon = "old_durand"
	allowed_types = list("durand")

/obj/item/kit/paint/durand/seraph
	name = "\"Cherubim\" Durand customisation kit"
	new_name = "Durand \"Cherubim\""
	new_desc = "A Durand combat exosuit modelled after ancient Earth entertainment. Your heart goes doki-doki just looking at it."
	new_icon = "old_durand"

/obj/item/kit/paint/durand/phazon
	name = "\"Sypher\" Durand customisation kit"
	new_name = "Durand \"Sypher\""
	new_desc = "A Durand combat exosuit with some very stylish neons and decals. Seems to blur slightly at the edges; probably an optical illusion."
	new_icon = "phazon"

// Gygax kits.
/obj/item/kit/paint/gygax
	name = "\"Jester\" Gygax customisation kit"
	new_name = "Gygax \"Jester\""
	new_desc = "A Gygax exosuit modelled after the infamous combat-troubadors of Earth's distant past. Terrifying to behold."
	new_icon = "honker"
	allowed_types = list("gygax")

/obj/item/kit/paint/gygax/darkgygax
	name = "\"Silhouette\" Gygax customisation kit"
	new_name = "Gygax \"Silhouette\""
	new_desc = "An ominous Gygax exosuit modelled after the fictional corporate 'death squads' that were popular in pulp action-thrillers back in 2554."
	new_icon = "darkgygax"

/obj/item/kit/paint/gygax/recitence
	name = "\"Gaoler\" Gygax customisation kit"
	new_name = "Durand \"Gaoler\""
	new_desc = "A bulky silver Gygax exosuit. The extra armour appears to be painted on, but it's very shiny."
	new_icon = "recitence"
