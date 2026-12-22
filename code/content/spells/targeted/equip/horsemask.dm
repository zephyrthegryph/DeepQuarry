/datum/spell/targeted/equip_item/horsemask
	name = "Curse of the Horseman"
	desc = "This spell triggers a curse on a target, causing them to wield an unremovable horse head mask. They will speak like a horse! Any masks they are wearing will be disintegrated. This spell does not require robes."
	school = "transmutation"
	charge_type = Sp_RECHARGE
	charge_max = 150
	charge_counter = 0
	spell_flags = 0
	invocation = "KN'A FTAGHU, PUCK 'BTHNK!"
	invocation_type = SpI_SHOUT
	range = 7
	max_targets = 1
	cooldown_min = 30 //30 deciseconds reduction per rank
	selection_type = "range"

	compatible_mobs = list(/mob/living/carbon/human)

	hud_state = "wiz_horse"

/datum/spell/targeted/equip_item/horsemask/New()
	..()
	equipped_summons = list("[SLOT_ID_MASK]" = /obj/item/clothing/mask/horsehead)

/datum/spell/targeted/equip_item/horsemask/cast(list/targets /*: list(/atom) */, mob/user)
	..()
	for(var/mob/living/target in targets)
		act_message(target, null, MSG_SELF(span_danger("Your face burns up, and shortly after the fire you realise you have the face of a horse!")), \
			MSG_OTHERS(span_danger("%U%'s face  lights up in fire, and after the event a horse's head takes its place!")), chat_type = MESSAGE_TYPE_WARNING)
		target.flash_eyes()

/datum/spell/targeted/equip_item/horsemask/summon_item(new_type /*: path */)
	var/obj/item/new_item = new new_type
	new_item.set_canremove(FALSE) //curses!
	new_item.set_unacidable(TRUE)
	if(istype(new_item, /obj/item/clothing/mask/horsehead))
		var/obj/item/clothing/mask/horsehead/magichead = new_item
		magichead.set_flags_inv(null)//so you can still see their face
		magichead.voicechange = 1	//NEEEEIIGHH
		magichead.say_verbs = list("neighs", "whinnys", "snorts")
		magichead.say_messages = list("NEEEEIGH", "KEECHOOOW", "WHIIIINNNY", "NEEEEEEIGHHHH", "KEECHOOOWWW")
	return new_item
