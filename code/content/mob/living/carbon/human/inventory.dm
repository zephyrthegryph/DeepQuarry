/*
Add fingerprints to items when we put them in our hands.
This saves us from having to call add_fingerprint() any time something is put in a human's hands programmatically.
*/

/mob/living/carbon/human/verb/quick_equip() as null
	set name = "quick-equip"
	set hidden = 1

	if(ishuman(src))
		var/mob/living/carbon/human/H = src
		var/obj/item/I = H.get_active_hand()
		if(!I)
			to_chat(H, span_notice("You are not holding anything to equip."))
			return

		var/moved = FALSE

		// Try an equipment slot
		if(H.equip_to_appropriate_slot(I))
			moved = TRUE

		// No? Try a storage item.
		else if(H.equip_to_storage(I, TRUE))
			moved = TRUE

		// No?! Well, give up.
		if(!moved)
			to_chat(H, span_warning("You are unable to equip that."))

/mob/living/carbon/human/equip_to_storage(obj/item/newitem, user_initiated = FALSE as num)
	// Try put it in their belt first
	var/obj/item/equipped_item = get_equipped_item(SLOT_ID_BELT)
	if(istype(equipped_item, /obj/item/storage))
		var/obj/item/storage/wornbelt = equipped_item
		if(!wornbelt.insert_refusal(newitem, user_initiated ? src : null))
			if(user_initiated)
				wornbelt.handle_item_insertion(newitem)
			else
				store_in(newitem, wornbelt)
			return wornbelt

	return ..()

/mob/living/carbon/human/proc/equip_in_one_of_slots(obj/item/W, list/slots, del_on_fail = 1 as num) /*returns: element(slots)*/
	for (var/slot in slots)
		if (equip_to_slot_if_possible(W, slots[slot], del_on_fail = 0))
			return slot
	if (del_on_fail)
		spent(W)
	return null

/mob/living/carbon/human/proc/has_organ(name as text) as num
	var/obj/item/organ/external/O = organs_by_name[name]
	return (O && !O.is_stump())

/mob/living/carbon/human/inventory_slot_changed(slot_id as text, atom/movable/thing, inserted as num)
	..()
	switch(slot_id)
		if(SLOT_ID_MASK)
			// If this is how the internals are connected, disable them
			if(!inserted && internal && !(worn_of(get_equipped_item(SLOT_ID_HEAD)).flags & AIRTIGHT))
				if(hud_used?.internals)
					hud_used?.internals?.icon_state = "internal0"
				rel_clear(src, nameof(internal))
		if(SLOT_ID_ID)
			flag_hud_update(ID_HUD)
			flag_hud_update(WANTED_HUD)

/mob/living/carbon/human/equipped_to_slot(obj/item/W, slot as text, mob/new_player/lobby = null)
	..(W, slot, lobby)
	if(slot == SLOT_ID_EAR_L || slot == SLOT_ID_EAR_R)
		equip_offear(W, slot)

/// A two-ear item fills the other ear with a placeholder.
/mob/living/carbon/human/proc/equip_offear(obj/item/W, slot as text) as null
	var/datum/type_trait/item_worn/worn = worn_of(W)
	if(!(worn.slots & SLOT_TWOEARS) || istype(W, /obj/item/clothing/ears/offear))
		return
	var/other = (slot == SLOT_ID_EAR_L) ? SLOT_ID_EAR_R : SLOT_ID_EAR_L
	if(get_equipped_item(other))
		return
	var/obj/item/clothing/ears/offear/O = new(W)
	// The placeholder isn't worn on its own merits: the ear slot's own rules
	// (a two-ear item needs the other ear free) would refuse it, so it is
	// committed straight into the slot.
	ledger_commit(O, src, other)
	O.hud_layerise()

/mob/living/carbon/human/proc/drop_all_clothing(remove_underwear = FALSE as num) as null
	for(var/obj/item/equipped_thing in get_worn_clothing())
		if(istype(equipped_thing,/obj/item/clothing/accessory/collar/shock/bluespace))
			continue
		drop_from_inventory(equipped_thing)
	if(remove_underwear)
		for(var/datum/category_group/underwear/UWC in read_once(GLOB.global_underwear.categories))
			set_hide_underwear_at(UWC.name, TRUE)
		underwear_edited()

/// A human's hand works only while its hand part is attached, not a stump, and usable (not dead or mutated).
/mob/living/carbon/human/hand_works(left as num)
	if(!..())
		return FALSE
	var/obj/item/organ/external/E = organs_by_name[left ? BP_L_HAND : BP_R_HAND]
	return E && !E.is_stump() && E.is_usable()
