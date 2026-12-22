//TESHARI FACE MASK //Defning all the procs in one go
/obj/item/clothing/mask/synthfacemask
	name = "Synth Face"
	desc = "A round dark muzzle made of LEDs."
	flags = PHORONGUARD //Since it cant easily be removed...
	icon = 'icons/mob/species/teshari/synth_facemask.dmi'
	icon_override = 'icons/mob/species/teshari/synth_facemask.dmi'
	icon_state = "synth_facemask"
	var/lstat as num|null
	var/visor_state = "Neutral" as text //Separating this from lstat so that it could potentially be used for an override system or something
	resistance_flags = FIRE_PROOF | ACID_PROOF | INDESTRUCTIBLE | BOMB_PROOF |FREEZE_PROOF


/// The wearer it is installed on (a relation view); the visor follows their state while set.
/obj/item/clothing/mask/synthfacemask/var/mob/living/carbon/maskmaster

CAPABILITIES(/obj/item/clothing/mask/synthfacemask)
	extend(/datum/act/equip, needs(req_robotic_head()))
	configure(item_worn(flags = AIRTIGHT | FLEXIBLEMATERIAL | BLOCK_GAS_SMOKE_EFFECT))
	ref_one(nameof(maskmaster))
	every(1 SECOND, then(PROC_REF(synthfacemask_step)), when = nameof(maskmaster))

/obj/item/clothing/mask/synthfacemask/equipped()
	..()
	var/atom/container_atom = loc
	if(istype(container_atom, /mob/living/carbon/human))
		var/mob/living/carbon/human/H = container_atom
		if(H.get_equipped_item(SLOT_ID_MASK) == src)
			set_canremove(FALSE)
			rel_set(src, nameof(maskmaster), H)

/obj/item/clothing/mask/synthfacemask/dropped(mob/user, equipping as num, slot as text)
	set_canremove(TRUE)
	rel_clear(src, nameof(maskmaster))
	..()



/obj/item/clothing/mask/synthfacemask/proc/robotic_head(datum/act/op/A) as text
	var/mob/living/carbon/human/H = A.wearer
	if(!istype(H))
		return "you must have a compatible robotic head to install this upgrade"
	var/obj/item/organ/external/E = H.organs_by_name[BP_HEAD]
	return istype(E) && E.is_robotic() ? null : "you must have a compatible robotic head to install this upgrade"

/obj/item/clothing/mask/synthfacemask/draw(datum/look/look)
	..()
	switch(visor_state)
		if("Dead")
			look.state("synth_facemask_dead")
		else
			look.state("synth_facemask")

/obj/item/clothing/mask/synthfacemask/proc/synthfacemask_step(datum/act/timer/A) as null
	if(maskmaster() && lstat != maskmaster().stat)
		lstat = maskmaster().stat
		set_visor_state("Neutral") //This does nothing at the moment, but it's there incase anyone wants to add more states.
		//Maybe a verb that sets an emote override here
		if(lstat == DEAD)
			set_visor_state("Dead")

//LOADOUT ITEM
/datum/gear/mask/synthface/
	display_name = "Synth Facemask (Teshari)"
	path = /obj/item/clothing/mask/synthfacemask
	sort_category = "Xenowear"
	whitelisted = SPECIES_TESHARI
	cost = 1

/datum/gear/mask/synthface/New()
	..()
	legacy_colour_index = length(gear_tweaks) + 1

/// the maskmaster this refers to (a relation view: null once it is deleted).
/obj/item/clothing/mask/synthfacemask/proc/maskmaster() as /mob/living/carbon
	return maskmaster

/proc/req_robotic_head(fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/robotic_head, list()), fails)


/datum/entry/part/req/acceptance_leaf/robotic_head/acceptance_reason(datum/act/op/A)
	var/obj/item/clothing/mask/synthfacemask/I = A.holder // the equip act runs on the item (admission.md wave 8)
	return I.robotic_head(A)


/datum/entry/part/req/acceptance_leaf/robotic_head/read_keys(datum/act/op/A)
	. = list()
	var/mob/wearing_mob = A.wearer
	if(!istype(wearing_mob, /mob/living/carbon/human))
		return
	var/mob/living/carbon/human/H = wearing_mob
	. += list(list(H, SLOT_OCCUPANCY_KEY), list(H, nameof(H.organs)))
	// organs_by_name is a derived external-part cache. Track actual tree-slot
	// owners and membership rather than introducing a second state map.
	for(var/obj/item/organ/external/E as anything in H.organs)
		. += list(list(E, SLOT_OCCUPANCY_KEY), list(E, nameof(E.robotic)), list(E, nameof(E.organ_tag)))
