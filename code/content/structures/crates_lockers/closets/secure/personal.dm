/obj/structure/closet/secure_closet/personal
	name = "personal closet"
	desc = "It's a secure locker for personnel. The first card swiped gains control."
	req_access = list(ACCESS_ALL_PERSONAL_LOCKERS)
	var/registered_name = null as text|null
	/* // Removal
	starts_with = list(
		/obj/item/radio/headset)
	*/

/obj/structure/closet/secure_closet/personal/patient
	name = "patient's closet"
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/patient
	starts_with = list(
		/obj/item/clothing/under/medigown,
		/obj/item/clothing/under/color/white,
		/obj/item/clothing/shoes/white)

/obj/structure/closet/secure_closet/personal/cabinet
	closet_appearance_type = /datum/decl/closet_appearance/cabinet/secure
	open_sound = SFX_EFFECTS_WOODEN_CLOSET_OPEN
	close_sound = SFX_EFFECTS_WOODEN_CLOSET_CLOSE
	starts_with = list(
		/obj/item/storage/backpack/satchel/withwallet,
		/obj/item/radio/headset
		)

MSG_DEF_SELF(personal/blank_card, "That card has no name on it.")
MSG_DEF_SELF(personal/unlock_first, "You need to unlock it first.")

// The first ID swiped on a personal locker gains control of it: its name is the owner's, and only that card (or the master access) locks and unlocks it
// from then on. The Reset Lock entry frees it for the next card.
CAPABILITIES(/obj/structure/closet/secure_closet/personal)
	click_order(BIND_ITEM, "swipe", "lock.toggle")
	op("swipe", item(/obj/item), label("Swipe ID"), when(not(nameof(opened))), when_proc(PROC_REF(carries_id)),
		needs(req_is(nameof(broken), FALSE, because = MSG(secure_closet/broken)), req(PROC_REF(card_has_name)), req(PROC_REF(card_may_swipe))), then(PROC_REF(card_swiped)))
	op("reset_lock", menu(inspect_only = TRUE), label("Reset Lock"), needs(req_capable(), req(PROC_REF(can_reset))), then(PROC_REF(lock_reset)))

/// The held item is, or carries, an ID card.
/obj/structure/closet/secure_closet/personal/proc/carries_id(datum/act/op/A) as num
	return !!A.held?.GetID()

/// The card has a name on it.
/obj/structure/closet/secure_closet/personal/proc/card_has_name(datum/act/op/A) /*returns: path*/
	var/obj/item/card/id/I = A.held?.GetID()
	return (!!I?.registered_name) ? null : /datum/msg/personal/blank_card

/// The card may work the lock: the master access, an unowned locker or the owner's own card.
/obj/structure/closet/secure_closet/personal/proc/card_may_swipe(datum/act/op/A) /*returns: path*/
	var/obj/item/card/id/I = A.held?.GetID()
	return (allowed(A.actor) || !registered_name || (istype(I) && registered_name == I.registered_name)) ? null : /datum/msg/lock/denied

/// A swipe: the master access, an unowned locker or the owner's own card works the lock, and the first card swiped claims it.
/obj/structure/closet/secure_closet/personal/proc/card_swiped(datum/act/op/A) as num
	var/obj/item/card/id/I = A.held.GetID()
	force_lock(!lock_locked(src))
	if(!registered_name)
		set_registered_name(I.registered_name)
		desc = "Owned by [I.registered_name]."
	return OP_OK

/obj/structure/closet/secure_closet/personal/break_lock(mob/user, obj/item/emag_source, visual_feedback as text, audible_feedback as text)
	if(!broken)
		set_broken(TRUE)
		force_lock(FALSE)
		desc = "It appears to be broken."
		if(visual_feedback)
			visible_message(span_warning("[visual_feedback]"), span_warning("[audible_feedback]"))
		return 1

/// An unlocked, owned locker that is not broken can be reset.
/obj/structure/closet/secure_closet/personal/proc/can_reset(datum/act/A) /*returns: path*/
	if(!lock_locked(src) && registered_name && !broken)
		return null
	if(lock_locked(src) || !registered_name)
		return /datum/msg/personal/unlock_first
	return /datum/msg/secure_closet/broken

/// Shuts it, locks it and forgets the owner.
/obj/structure/closet/secure_closet/personal/proc/lock_reset(datum/act/op/A) as num
	add_fingerprint(A.actor)
	if(opened)
		if(!close())
			return OP_REFUSED
	force_lock(TRUE)
	set_registered_name(null)
	desc = "It's a secure locker for personnel. The first card swiped gains control."
	return OP_OK
