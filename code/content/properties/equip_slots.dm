// Native equipment admission: ordered requirements carry wearer, mover and slot.

/// The old slot_flags enumeration, kept for callers that ask "does this slot
/// suit this item" without a mob (worn checks in equipped()).
/proc/item_fits_slot_flags(obj/item/I, slot)
	var/static/alist/tags_by_slot = alist(
		SLOT_ID_MASK = list(TAG_WEAR_MASK),
		SLOT_ID_BACK = list(TAG_WEAR_BACK),
		SLOT_ID_SUIT = list(TAG_WEAR_SUIT),
		SLOT_ID_GLOVES = list(TAG_WEAR_GLOVES),
		SLOT_ID_SHOES = list(TAG_WEAR_FEET),
		SLOT_ID_BELT = list(TAG_WEAR_BELT),
		SLOT_ID_EYES = list(TAG_WEAR_EYES),
		SLOT_ID_HEAD = list(TAG_WEAR_HEAD),
		SLOT_ID_EAR_L = list(TAG_WEAR_EARS, TAG_WEAR_TWO_EARS),
		SLOT_ID_EAR_R = list(TAG_WEAR_EARS, TAG_WEAR_TWO_EARS),
		SLOT_ID_UNIFORM = list(TAG_WEAR_UNIFORM),
		SLOT_ID_ID = list(TAG_WEAR_ID),
		SLOT_ID_TIE = list(TAG_WEAR_TIE),
	)
	for(var/tag in tags_by_slot[slot])
		if(HAS_TAG(I, tag))
			return TRUE
	return FALSE

// ---- Equipping ----

/// Why `M` can't equip this in `slot`, or null if it can.
/// `go_over_slot`: allow an occupied slot. Null uses the item's TAG_WEAR_OVER.
/// `actor`: who puts it on `M` (a stripper dressing a victim); null means `M` itself.
/// `authority`: a /datum/authority_grant whose skips leave checks out (SKIP_COVERING: what covers the slot is not in the way).
/// A refusal check: it tells nobody (admission.md wave 4: feedback is the caller's, not a parameter of the check). equip_feedback() shows a reason.
/// The stated order (admission.md D2h): the wearer has the slot, the slot's holder state and catalog, occupancy, reach, the item's
/// own fit and equip constraints, then the needs() an item type declares on /datum/act/equip (its holder is the item, its target the wearer).
/obj/item/proc/equip_refusal(mob/M, slot, go_over_slot = null, mob/actor = null, authority = null)
	if(!slot || !M)
		return "there's nowhere to put it"
	if(!actor)
		actor = M
	var/datum/relation_definition/slot/def = ledger_probe(M)?.def_by_id(slot)
	if(!def && (slot == SLOT_ID_IN_BACKPACK || slot == SLOT_ID_TIE))
		// Action slots (backpack, accessory): the slot rules are all there is.
		if(ishuman(M))
			var/mob/living/carbon/human/H = M
			if(H.species && !(slot in equip_slots_of(H)))
				return "you have nowhere to wear it"
		if(!acceptance_declared(GLOB.native_equipment_acceptance, slot))
			return "you have nowhere to wear it"
		. = native_equip_slot_reason(M, slot, src, actor)
		if(.)
			return .
		return wearer_constraint_refusal(M, slot, actor)
	// The mob's slot list says whether it has the slot; the slot's definition
	// (its body part, then its native acceptance requirements) whether it takes the item.
	if(!def)
		return ishuman(M) ? "you have nowhere to wear it" : "you can't wear things"
	. = reason_text(def.refusal(M, src, actor))
	if(.)
		if(slot == SLOT_ID_SUIT_STORAGE && istype(src, /obj/item/storage/belt) && !M.get_equipped_item(SLOT_ID_SUIT))
			var/obj/item/waist = M.get_equipped_item(SLOT_ID_BELT)
			if(waist)
				return "this is Suit Storage. Move \the [waist] out of the Belt slot first"
			return "this is Suit Storage. Use the Belt slot next to your ID"
		return .
	// Capacity: one item per equip slot, unless this one goes on over it.
	if(isnull(go_over_slot))
		go_over_slot = HAS_TAG(src, TAG_WEAR_OVER)
	var/obj/item/present = M.get_equipped_item(slot)
	if(present && present != src && !go_over_slot)
		return "you're already wearing \the [present] there"
	if(!authority_skips(authority, SKIP_COVERING) && !M.slot_is_accessible(slot, src, null))
		return "something is in the way"
	return wearer_constraint_refusal(M, slot, actor)

/// Tells `who` why this item can't be worn in a slot (the reason equip_refusal() answered).
/obj/item/proc/equip_feedback(mob/who, reason)
	if(who && reason)
		to_chat(who, span_warning("You can't wear \the [src] there: [reason]."))

/// The item's own constraints on its wearer: fit (except in pockets and suit storage), then the equip action's needs() (what an item type
/// declares with extend(/datum/act/equip, needs(...)); the old equip channel, admission.md wave 8).
/obj/item/proc/wearer_constraint_refusal(mob/M, slot, mob/actor = null)
	if(slot != SLOT_ID_POCKET_L && slot != SLOT_ID_POCKET_R && slot != SLOT_ID_SUIT_STORAGE)
		. = constraint_refusal(src, CONSTRAINT_FIT, src, M, actor)
		if(.)
			return .
	return equip_act_refusal(M, slot, actor)

/// Why the item's own equip rules (its /datum/act/equip needs()) refuse `M` wearing it, as text, or null. `slot` may be null (any slot).
/obj/item/proc/equip_act_refusal(mob/M, slot = null, mob/actor = null)
	return reason_text(op_transfer_precheck(src, /datum/act/equip, M, slot, actor || M))

/// The equip slots a human's species has.
/proc/equip_slots_of(mob/living/carbon/human/H)
	var/static/list/none = list()
	return H.species?.hud?.equip_slots || none

// Native slot declaration catalog: plans compile once, contexts carry the real wearer.
GLOBAL_DATUM_INIT(native_equipment_acceptance, /datum/native_equipment_acceptance, new)
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/native_equipment_acceptance)
/datum/native_equipment_acceptance

CAPABILITIES(/datum/native_equipment_acceptance)
	acceptance(SLOT_ID_BACK, req_tag(TAG_WEAR_BACK), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_BELT, req_tag(TAG_WEAR_BELT), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_ID, req_tag(TAG_WEAR_ID), req_has_uniform(), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_SUIT_STORAGE, req_suit_storage_takes(), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_POCKET_L, req_has_uniform(), req_tag(TAG_NO_POCKET, exclude = TRUE), with_reason(any_of(req_max_size(ITEMSIZE_SMALL, PROP_UNIT_SIZE_CLASS), req_tag(TAG_POCKETABLE)), MSG(slot/too_big_for_pocket)), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_POCKET_R, req_has_uniform(), req_tag(TAG_NO_POCKET, exclude = TRUE), with_reason(any_of(req_max_size(ITEMSIZE_SMALL, PROP_UNIT_SIZE_CLASS), req_tag(TAG_POCKETABLE)), MSG(slot/too_big_for_pocket)), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_EYES, req_tag(TAG_WEAR_EYES), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_MASK, req_tag(TAG_WEAR_MASK), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_GLOVES, req_tag(TAG_WEAR_GLOVES), req_glove_layering(), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_HEAD, req_tag(TAG_WEAR_HEAD), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_SHOES, req_tag(TAG_WEAR_FEET), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_SUIT, req_tag(TAG_WEAR_SUIT), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_UNIFORM, req_tag(TAG_WEAR_UNIFORM), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_EAR_L, any_of(req_tag(TAG_WEAR_EARS), req_tag(TAG_WEAR_TWO_EARS)), with_reason(any_of(req_max_size(ITEMSIZE_TINY, PROP_UNIT_SIZE_CLASS), req_tag(TAG_WEAR_EARS)), MSG(slot/too_big_for_ear)), any_of(req_tag(TAG_WEAR_TWO_EARS, exclude = TRUE), req_right_ear_free()), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_EAR_R, any_of(req_tag(TAG_WEAR_EARS), req_tag(TAG_WEAR_TWO_EARS)), with_reason(any_of(req_max_size(ITEMSIZE_TINY, PROP_UNIT_SIZE_CLASS), req_tag(TAG_WEAR_EARS)), MSG(slot/too_big_for_ear)), any_of(req_tag(TAG_WEAR_TWO_EARS, exclude = TRUE), req_left_ear_free()), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_TIE, req_tag(TAG_WEAR_TIE), req_accessory_attachable(), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_HANDCUFFED, with_reason(all_of(req_type(/obj/item/handcuffs), req_type(/obj/item/handcuffs/legcuffs, exclude = TRUE)), MSG(slot/only_handcuffs)), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_LEGCUFFED, req_type(/obj/item/handcuffs/legcuffs, because = MSG(slot/only_legcuffs)), mode = ACCEPTANCE_REPLACE)
	acceptance(SLOT_ID_IN_BACKPACK, req_backpack_takes(), mode = ACCEPTANCE_REPLACE)

/// The catalog's answer for `candidate` in `wearer`'s `slot`; the actor is `mover` (who puts it there), the wearer when null (admission.md D2m).
/proc/native_equip_slot_reason(mob/wearer, slot, atom/movable/candidate, mob/mover)
	return reason_text(acceptance_reason(GLOB.native_equipment_acceptance, slot, wearer, candidate, wearer, mover || wearer, slot))

/proc/native_equip_slot_reads(mob/wearer, slot, atom/movable/candidate, mob/mover)
	return acceptance_read_keys(GLOB.native_equipment_acceptance, slot, wearer, candidate, wearer, mover || wearer, slot)
