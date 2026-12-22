/obj/item/clothing/accessory/locket
	name = "silver locket"
	desc = "A small locket of high-quality metal."
	icon_state = "locket"
	w_class = ITEMSIZE_SMALL
	slot = ACCESSORY_SLOT_DECOR
	var/base_icon as text|null
	var/open as num|null
	var/tmp/obj/item/held	//Item inside locket.
	special_handling = TRUE

CAPABILITIES(/obj/item/clothing/accessory/locket)
	cell_grid(w = 1, h = 1, holds = nameof(held), access = needs(req_is(nameof(open), TRUE, because = MSG(locket/no_open))))
	owns_one(nameof(held), /obj/item)
	configure(item_worn(slots = SLOT_MASK | SLOT_TIE))
	configure(item_sounds(drop = SFX_ITEMS_DROP_RING, pickup = SFX_ITEMS_PICKUP_RING))
	op("locket_flip_self", in_hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Flip open"), then(PROC_REF(locket_flip_self)))
	op("locket_insert_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Locket insert item"), needs(req_is(nameof(open), TRUE, because = MSG(locket/no_open))), then(PROC_REF(locket_insert_item)))

MSG_DEF_SELF(locket/no_open, "you have to open it first")

/// Old attack_self: flip the locket open or closed.
/obj/item/clothing/accessory/locket/proc/locket_flip_self(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!base_icon)
		base_icon = icon_state

	// The locket opens whether or not its sheet has an open picture (the repo has none for the default locket): only the picture is optional.
	var/has_open_picture = icon_exists(icon, "[base_icon]_open")
	set_open(!open)
	to_chat(user, "You flip \the [src] [open?"open":"closed"].")
	if(open)
		if(has_open_picture)
			set_icon_state("[base_icon]_open")
		if(held())
			var/obj/item/fallen = rel_take(src, nameof(held))
			to_chat(user, "\The [fallen] falls out!")
			fallen.forceMove(get_turf(user))
	else if(has_open_picture)
		set_icon_state("[base_icon]")

/// A paper or photo must be releasable from its current holder before insertion.
/obj/item/clothing/accessory/locket/proc/can_insert_keepsake(mob/user, atom/target, obj/item/held_item) /*returns: num|text|path|/datum/msg*/
	if(!istype(held_item, /obj/item/paper) && !istype(held_item, /obj/item/photo))
		return TRUE
	if(held())
		return "the locket already has something inside"
	var/reason = held_item.loc?.release_refusal(held_item, user)
	if(reason)
		return reason
	return TRUE

/// Old attackby: slip a paper or photo inside.
/obj/item/clothing/accessory/locket/proc/locket_insert_item(datum/act/op/A) as num
	var/refusal = can_insert_keepsake(A.actor, src, A.held)
	if(refusal != TRUE)
		if(istext(refusal))
			to_chat(A.actor, span_warning(refusal))
		return OP_DECLINE
	var/mob/user = A.actor
	var/obj/item/O = A.held
	if(istype(O,/obj/item/paper) || istype(O, /obj/item/photo))
		if(held())
			to_chat(user, "\The [src] already has something inside it.")
		else
			if(can_insert_keepsake(user, src, O) != TRUE)
				return OP_PASS
			if(!O.loc.release_to(O, src, null, user))
				return OP_PASS
			rel_set(src, nameof(held), O)
			to_chat(user, "You slip [O] into [src].")
		return OP_PASS
	return OP_DECLINE

/// Item inside locket. (a relation view: null once it is deleted).
/obj/item/clothing/accessory/locket/proc/held() as /obj/item
	return held
