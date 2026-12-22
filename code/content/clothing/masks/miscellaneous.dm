/obj/item/clothing/mask/muzzle
	name = "muzzle"
	desc = "To stop that awful noise."
	icon_state = "muzzle"
	w_class = ITEMSIZE_SMALL
	voicechange = 1
	say_messages = list("Mmfph!", "Mmmf mrrfff!", "Mmmf mnnf!")
	say_verbs = list("mumbles", "says")

/obj/item/clothing/mask/muzzle/tape
	name = "length of tape"
	desc = "It's a robust DIY muzzle!"
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "tape_cross"
	item_state_slots = list(slot_r_hand_str = null, slot_l_hand_str = null)
	w_class = ITEMSIZE_TINY

// Clumsy folks can't take the mask off themselves.
CAPABILITIES(/obj/item/clothing/mask/muzzle)
	configure(item_worn(covers = FACE))
	configure(item_protection(gas_transfer = 0.90))
	op("muzzle_worn_hand", hand(), then(PROC_REF(muzzle_worn_hand)))

/// Old attack_hand.
/obj/item/clothing/mask/muzzle/proc/muzzle_worn_hand(datum/act/op/A) as num
	var/mob/living/user = A.actor
	if(user.get_equipped_item(SLOT_ID_MASK) == src && !user.IsAdvancedToolUser())
		return TRUE
	return OP_DECLINE

/obj/item/clothing/mask/surgical
	name = "sterile mask"
	desc = "A sterile mask designed to help prevent the spread of diseases."
	icon_state = "sterile"
	item_state_slots = list(slot_r_hand_str = "sterile", slot_l_hand_str = "sterile")
	w_class = ITEMSIZE_SMALL
	var/hanging = 0 as num

/obj/item/clothing/mask/surgical/proc/adjust_mask(mob/user) as null
	if(user.canmove && !user.stat)
		src.hanging = !src.hanging
		if (src.hanging)
			set_gas_transfer_coefficient(1)
			set_body_parts_covered(worn_of(src).covers & ~FACE)
			set_armor(armor_none())
			set_icon_state("steriledown")
			to_chat(user, "You pull the mask below your chin.")
		else
			set_gas_transfer_coefficient(protection_of_type(type).gas_transfer)
			set_body_parts_covered(worn_of_type(type).covers)
			set_icon_state(initial(icon_state))
			set_armor(null)
			to_chat(user, "You pull the mask up to cover your face.")
		worn_protection_changed()

CAPABILITIES(/obj/item/clothing/mask/surgical)
	configure(atom_rules(armor_spec = "bio=60"))
	configure(item_worn(covers = FACE, flags = FLEXIBLEMATERIAL))
	configure(item_protection(gas_transfer = 0.90, permeability = 0.01))
	op("surgical_toggle_verb", inputs(hand(), menu(button = "Adjust mask")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Adjust mask"), when(carried()), then(PROC_REF(surgical_toggle_verb)))

/// Old verb "Adjust mask".
/obj/item/clothing/mask/surgical/proc/surgical_toggle_verb(datum/act/op/A) as null
	var/mob/user = A.actor
	adjust_mask(user)

/obj/item/clothing/mask/surgical/white
	icon_state = "sterilew"
	item_state_slots = list(slot_r_hand_str = "sterilew", slot_l_hand_str = "sterilew")

/obj/item/clothing/mask/surgical/dust
	name = "dust mask"
	desc = "A dust mask designed to protect the wearer against construction and/or custodial particulate."
	icon_state = "dust"
	item_state_slots = list(slot_r_hand_str = "dust", slot_l_hand_str = "dust")

/obj/item/clothing/mask/surgical/cloth
	name = "cloth mask"
	desc = "A cloth mask designed to protect the wearer against allergens, illnesses, and social interaction."
	icon_state = "cloth"
	item_state_slots = list(slot_r_hand_str = "cloth", slot_l_hand_str = "cloth")

/obj/item/clothing/mask/fakemoustache
	name = "fake moustache"
	desc = "Warning: moustache is fake."
	icon_state = "fake-moustache"

CAPABILITIES(/obj/item/clothing/mask/fakemoustache)
	configure(item_worn(hides = HIDEFACE, covers = 0))

/obj/item/clothing/mask/snorkel
	name = "Snorkel"
	desc = "For the Swimming Savant."
	icon_state = "snorkel"

CAPABILITIES(/obj/item/clothing/mask/snorkel)
	configure(item_worn(hides = HIDEFACE, covers = 0))

//scarves (fit in in mask slot)
//None of these actually have on-mob sprites...
/* //Lost to time.
/obj/item/clothing/mask/bluescarf
	name = "blue neck scarf"
	desc = "A blue neck scarf."
	icon_state = "blueneckscarf"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/bluescarf)
	configure(item_worn(covers = FACE, flags = FLEXIBLEMATERIAL))
	configure(item_protection(gas_transfer = 0.90))

/obj/item/clothing/mask/redscarf
	name = "red scarf"
	desc = "A red and white checkered neck scarf."
	icon_state = "redwhite_scarf"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/redscarf)
	configure(item_worn(covers = FACE, flags = FLEXIBLEMATERIAL))
	configure(item_protection(gas_transfer = 0.90))

/obj/item/clothing/mask/greenscarf
	name = "green scarf"
	desc = "A green neck scarf."
	icon_state = "green_scarf"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/greenscarf)
	configure(item_worn(covers = FACE, flags = FLEXIBLEMATERIAL))
	configure(item_protection(gas_transfer = 0.90))
*/
/obj/item/clothing/mask/ninjascarf
	name = "ninja scarf"
	desc = "A stealthy, dark scarf."
	icon_state = "s-ninja"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/ninjascarf)
	configure(item_worn(covers = FACE, flags = FLEXIBLEMATERIAL))
	configure(item_protection(gas_transfer = 0.90, siemens = 0))

/obj/item/clothing/mask/pig
	name = "pig mask"
	desc = "A rubber pig mask."
	icon_state = "pig"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/pig)
	configure(item_worn(hides = HIDEFACE|BLOCKHAIR, covers = HEAD|FACE|EYES))
	configure(item_protection(siemens = 0.9))

/obj/item/clothing/mask/shark
	name = "shark mask"
	desc = "A rubber shark mask."
	icon_state = "shark"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/shark)
	configure(item_worn(hides = HIDEFACE, covers = HEAD|FACE|EYES))
	configure(item_protection(siemens = 0.9))

/obj/item/clothing/mask/dolphin
	name = "dolphin mask"
	desc = "A rubber dolphin mask."
	icon_state = "dolphin"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/dolphin)
	configure(item_worn(hides = HIDEFACE, covers = HEAD|FACE|EYES))
	configure(item_protection(siemens = 0.9))

/obj/item/clothing/mask/goblin
	name = "goblin mask"
	desc = "A rubber goblin mask."
	icon_state = "goblin"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/goblin)
	configure(item_worn(hides = HIDEFACE, covers = HEAD|FACE|EYES))
	configure(item_protection(siemens = 0.9))

/obj/item/clothing/mask/demon
	name = "demon mask"
	desc = "A rubber demon mask."
	icon_state = "demon"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/demon)
	configure(item_worn(hides = HIDEFACE, covers = HEAD|FACE|EYES))
	configure(item_protection(siemens = 0.9))

/obj/item/clothing/mask/horsehead
	name = "horse head mask"
	desc = "A mask made of soft vinyl and latex, representing the head of a horse."
	icon_state = "horsehead"
	w_class = ITEMSIZE_SMALL
	// The horse mask does not change voices by default; wizard spells enable and replace these tables.
	say_messages = list("NEEIIGGGHHHH!", "NEEEIIIIGHH!", "NEIIIGGHH!", "HAAWWWWW!", "HAAAWWW!")
	say_verbs = list("whinnies", "neighs", "says")

CAPABILITIES(/obj/item/clothing/mask/horsehead)
	configure(item_worn(hides = HIDEFACE|BLOCKHAIR, covers = HEAD|FACE|EYES))
	configure(item_protection(siemens = 0.9))
/* //Lost to time.
/obj/item/clothing/mask/nock_scarab
	name = "nock mask (blue, scarab)"
	desc = "To Nock followers, masks symbolize rebirth and a new persona. Damaging the wearer's mask is generally considered an attack on their person itself."
	icon_state = "nock_scarab"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/nock_scarab)
	configure(item_worn(covers = HEAD|FACE))

/obj/item/clothing/mask/nock_demon
	name = "nock mask (purple, demon)"
	desc = "To Nock followers, masks symbolize rebirth and a new persona. Damaging the wearer's mask is generally considered an attack on their person itself."
	icon_state = "nock_demon"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/nock_demon)
	configure(item_worn(covers = HEAD|FACE))

/obj/item/clothing/mask/nock_life
	name = "nock mask (green, life)"
	desc = "To Nock followers, masks symbolize rebirth and a new persona. Damaging the wearer's mask is generally considered an attack on their person itself."
	icon_state = "nock_life"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/nock_life)
	configure(item_worn(covers = HEAD|FACE))

/obj/item/clothing/mask/nock_ornate
	name = "nock mask (red, ornate)"
	desc = "To Nock followers, masks symbolize rebirth and a new persona. Damaging the wearer's mask is generally considered an attack on their person itself."
	icon_state = "nock_ornate"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/nock_ornate)
	configure(item_worn(covers = HEAD|FACE))
*/
/obj/item/clothing/mask/ai
	name = "camera MIU"
	desc = "Allows for direct mental connection to accessible camera networks."
	icon_state = "s-ninja"
	item_state_slots = list(slot_r_hand_str = "mime", slot_l_hand_str = "mime")
	var/mob/observer/eye/aiEye/eye

CAPABILITIES(/obj/item/clothing/mask/ai)
	configure(item_worn(hides = HIDEFACE, covers = 0))
	owns_one(nameof(eye), starts = /mob/observer/eye/aiEye)

/obj/item/clothing/mask/ai/equipped(mob/user, slot as text)
	..(user, slot)
	if(slot == SLOT_ID_MASK)
		user.take_eye(eye)

		for(var/datum/chunk/c in eye.visibleChunks)
			c.remove(eye)
		eye.setLoc(user)

/obj/item/clothing/mask/ai/dropped(mob/user, equipping as num, slot as text)
	..()
	if(eye?.eye_owner() == user)
		for(var/datum/chunk/c in eye.visibleChunks)
			c.remove(eye)

		rel_set(eye, nameof(eye.eye_looker), null)

/obj/item/clothing/mask/bandana
	name = "black bandana"
	desc = "A fine black bandana with nanotech lining. Can be worn on the head or face."
	w_class = ITEMSIZE_TINY
	icon_state = "bandblack"
	item_state_slots = list(slot_r_hand_str = "bandblack", slot_l_hand_str = "bandblack")

CAPABILITIES(/obj/item/clothing/mask/bandana)
	configure(item_worn(hides = HIDEFACE, slots = SLOT_MASK|SLOT_HEAD, covers = FACE))

/obj/item/clothing/mask/bandana/equipped(mob/user, slot as text)
	switch(slot)
		if(SLOT_ID_MASK) //Mask is the default for all the settings
			set_flags_inv(worn_of_type(type).hides)
			set_body_parts_covered(worn_of_type(type).covers)
			set_icon_state(initial(icon_state))

		if(SLOT_ID_HEAD)
			set_flags_inv(0)
			set_body_parts_covered(HEAD)
			set_icon_state("[initial(icon_state)]_up")

	return ..()

/obj/item/clothing/mask/bandana/red
	name = "red bandana"
	desc = "A fine red bandana with nanotech lining. Can be worn on the head or face."
	icon_state = "bandred"
	item_state_slots = list(slot_r_hand_str = "bandred", slot_l_hand_str = "bandred")

/obj/item/clothing/mask/bandana/blue
	name = "blue bandana"
	desc = "A fine blue bandana with nanotech lining. Can be worn on the head or face."
	icon_state = "bandblue"
	item_state_slots = list(slot_r_hand_str = "bandblue", slot_l_hand_str = "bandblue")

/obj/item/clothing/mask/bandana/green
	name = "green bandana"
	desc = "A fine green bandana with nanotech lining. Can be worn on the head or face."
	icon_state = "bandgreen"
	item_state_slots = list(slot_r_hand_str = "bandgreen", slot_l_hand_str = "bandgreen")

/obj/item/clothing/mask/bandana/gold
	name = "gold bandana"
	desc = "A fine gold bandana with nanotech lining. Can be worn on the head or face."
	icon_state = "bandgold"
	item_state_slots = list(slot_r_hand_str = "bandgold", slot_l_hand_str = "bandgold")

/obj/item/clothing/mask/bandana/skull
	name = "skull bandana"
	desc = "A fine black bandana with nanotech lining and a skull emblem. Can be worn on the head or face."
	icon_state = "bandskull"
	item_state_slots = list(slot_r_hand_str = "bandskull", slot_l_hand_str = "bandskull")

/obj/item/clothing/mask/veil
	name = "black veil"
	desc = "A black veil, typically worn at funerals or by goths."
	w_class = ITEMSIZE_TINY
	icon_state = "veil"

CAPABILITIES(/obj/item/clothing/mask/veil)
	configure(item_worn(covers = FACE))

/obj/item/clothing/mask/paper
	name = "paper mask"
	desc = "A neat, circular mask made out of paper. Perhaps you could try drawing on it with a pen!"
	w_class = ITEMSIZE_SMALL
	icon_state = "papermask"
	var/list/papermask_designs //: list(text = /image)
	special_handling = TRUE

/// The papermask_designs table, one per type (per_type()).
/obj/item/clothing/mask/paper/proc/build_papermask_designs() as /list /*returns: list(text = /image)*/
	. = list(
		"Blank" = image(icon = src.icon, icon_state = "papermask"),
		"Neutral" = image(icon = src.icon, icon_state = "neutralmask"),
		"Eyes" = image(icon = src.icon, icon_state = "eyemask"),
		"Sleeping" = image(icon = src.icon, icon_state = "sleepingmask"),
		"Heart" = image(icon = src.icon, icon_state = "heartmask"),
		"Core" = image(icon = src.icon, icon_state = "coremask"),
		"Plus" = image(icon = src.icon, icon_state = "plusmask"),
		"Square" = image(icon = src.icon, icon_state = "squaremask"),
		"Bullseye" = image(icon = src.icon, icon_state = "bullseyemask"),
		"Vertical" = image(icon = src.icon, icon_state = "verticalmask"),
		"Horizontal" = image(icon = src.icon, icon_state = "horizontalmask"),
		"X" = image(icon = src.icon, icon_state = "xmask"),
		"Bugeyes" = image(icon = src.icon, icon_state = "bugmask"),
		"Double" = image(icon = src.icon, icon_state = "doublemask"),
		"Mark" = image(icon = src.icon, icon_state = "markmask"),
		"Line" = image(icon = src.icon, icon_state = "linemask"),
		"Minus" = image(icon = src.icon, icon_state = "minusmask"),
		"Four" = image(icon = src.icon, icon_state = "fourmask"),
		"Diamond" = image(icon = src.icon, icon_state = "diamondmask"),
		"Cat" = image(icon = src.icon, icon_state = "catmask"),
		"Big Eyes" = image(icon = src.icon, icon_state = "bigeyemask"),
		"Good" = image(icon = src.icon, icon_state = "goodmask"),
		"Bad" = image(icon = src.icon, icon_state = "badmask"),
		"Happy" = image(icon = src.icon, icon_state = "happymask"),
		"Sad" = image(icon = src.icon, icon_state = "sadmask")
		)

CAPABILITIES(/obj/item/clothing/mask/paper)
	configure(item_rules(actions_types = list(/datum/action/item_action/hands_free/redraw_design)))
	configure(item_worn(covers = FACE))
	per_type(nameof(papermask_designs), PROC_REF(build_papermask_designs))
	op("paper_mask_design_self", in_hand(), label("Change design"),
		asks(/datum/prompt/choice, fields = list("choices" = computed(PROC_REF(papermask_choices)), "anchor" = computed(PROC_REF(design_anchor)), "radius" = 36, "require_near" = TRUE, "radial" = TRUE, "autopick_single_option" = TRUE, "timeout" = 0), step = "design", when_proc = PROC_REF(design_changeable)),
		then(PROC_REF(paper_mask_design_self)))

/// Only someone able to act changes a mask's design.
/obj/item/clothing/mask/proc/design_changeable(datum/act/op/A) as num
	var/mob/user = A.actor
	return istype(user) && !user.incapacitated()

/// The design radial rings the mask.
/obj/item/clothing/mask/proc/design_anchor(datum/act/op/A) as /obj/item/clothing/mask
	return src

/obj/item/clothing/mask/paper/proc/papermask_choices(datum/act/op/A) as /list /*returns: list(text = /image)*/
	return papermask_designs || list()

/// Old attack_self: the design the radial was answered with.
/obj/item/clothing/mask/paper/proc/paper_mask_design_self(datum/act/op/A) as null
	var/mob/user = A.actor
	var/datum/request/answer = A.answer
	if(!answer)
		return
	var/choice = answer.value
	var/static/list/options /*: list(text = text) */ = list("Blank" = "papermask", "Neutral" = "neutralmask", "Eyes" = "eyemask",
							"Sleeping" ="sleepingmask", "Heart" = "heartmask", "Core" = "coremask",
							"Plus" = "plusmask", "Square" ="squaremask", "Bullseye" = "bullseyemask",
							"Vertical" = "verticalmask", "Horizontal" = "horizontalmask", "X" ="xmask",
							"Bugeyes" = "bugmask", "Double" = "doublemask", "Mark" = "markmask",
							"Line" = "linemask", "Minus" = "minusmask", "Four" = "fourmask",
							"Diamond" = "diamondmask", "Cat" = "catmask", "Big Eyes" = "bigeyemask",
							"Good" = "goodmask", "Bad" = "badmask", "Happy" = "happymask", "Sad" = "sadmask"
							)
	if(!istype(user) || !choice || !options[choice] || user.incapacitated() || !in_range(user, src))
		return
	set_icon_state(options[choice])
	user.update_mob_action_buttons()
	to_chat(user, span_notice("Your paper mask now is now [choice]."))

/obj/item/clothing/mask/emotions
	name = "emotional mask"
	desc = "Express your happiness or hide your sorrows with this modular cutout. Draw your current emotions onto it with a pen!"
	w_class = ITEMSIZE_SMALL
	icon_state = "joy"
	var/list/joymask_designs //: list(text = /image)
	special_handling = TRUE


/// The joymask_designs table, one per type (per_type()).
/obj/item/clothing/mask/emotions/proc/build_joymask_designs() as /list /*returns: list(text = /image)*/
	. = list(
		"Joy" = image(icon = src.icon, icon_state = "joy"),
		"Flushed" = image(icon = src.icon, icon_state = "flushed"),
		"Pensive" = image(icon = src.icon, icon_state = "pensive"),
		"Angry" = image(icon = src.icon, icon_state = "angry"),
		)

CAPABILITIES(/obj/item/clothing/mask/emotions)
	configure(item_rules(actions_types = list(/datum/action/item_action/hands_free/redraw_design)))
	configure(item_worn(covers = FACE))
	per_type(nameof(joymask_designs), PROC_REF(build_joymask_designs))
	op("emotion_mask_design_self", in_hand(), label("Change emotion"),
		asks(/datum/prompt/choice, fields = list("choices" = computed(PROC_REF(joymask_choices)), "anchor" = computed(PROC_REF(design_anchor)), "radius" = 36, "require_near" = TRUE, "radial" = TRUE, "autopick_single_option" = TRUE, "timeout" = 0), step = "design", when_proc = PROC_REF(design_changeable)),
		then(PROC_REF(emotion_mask_design_self)))

/obj/item/clothing/mask/emotions/proc/joymask_choices(datum/act/op/A) as /list /*returns: list(text = /image)*/
	return joymask_designs

/// Old attack_self: the design the radial was answered with.
/obj/item/clothing/mask/emotions/proc/emotion_mask_design_self(datum/act/op/A) as null
	var/mob/user = A.actor
	var/datum/request/answer = A.answer
	if(!answer)
		return
	var/choice = answer.value
	var/static/list/options /*: list(text = text) */ = list("Joy" = "joy", "Flushed" = "flushed", "Pensive" = "pensive","Angry" ="angry")
	if(istype(user) && choice && options[choice] && !user.incapacitated() && in_range(user, src))
		set_icon_state(options[choice])
		user.update_mob_action_buttons()
		to_chat(user, span_notice("Your [src] now displays a [choice] emotion."))

/obj/item/clothing/mask/mouthwheat
	name = "mouth wheat"
	desc = "100% synthetic \"Country Girls LLC.\" brand mouth wheat. Warning: not for actual consumption."
	icon_state = "mouthwheat"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/mouthwheat)
	configure(item_worn(covers = 0))


/obj/item/clothing/mask/lacemask
	name = "lace mask"
	desc = "A sheer lace mask that rests above the nose and trails down below the chin."
	icon_state = "lace_mask"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/mask/lacemask)
	configure(item_worn(flags = FLEXIBLEMATERIAL))


/obj/item/clothing/mask/costume/ghost
	name = "ghostly blanket"
	desc = "Boo!"
	icon = 'icons/inventory/face/item.dmi'
	icon_override = 'icons/inventory/face/mob.dmi'
	icon_state = "ghost"

CAPABILITIES(/obj/item/clothing/mask/costume/ghost)
	configure(item_worn(covers = HEAD|FACE, flags = FLEXIBLEMATERIAL, hides = HIDEFACE|BLOCKHAIR))

CAPABILITIES(/obj/item/clothing/mask/surgical/dust)
	configure(atom_rules(armor_spec = "bio=30"))

CAPABILITIES(/obj/item/clothing/mask/surgical/cloth)
	configure(atom_rules(armor_spec = "bio=20"))
