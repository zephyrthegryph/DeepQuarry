/obj/item/tape_roll
	name = "tape roll"
	desc = "A roll of sticky tape. Possibly for taping ducks... or was that ducts?"
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "taperoll"
	w_class = ITEMSIZE_TINY


/obj/item/tape_roll/proc/can_place(mob/living/carbon/human/H, mob/user) as num
	return !!user.restraint_evidence(H)

MSG_DEF_SELF(tape/no_grip, span_danger("You need to have a firm grip on %T% before you can use %I%!"))
MSG_DEF_SELF(tape/no_head, span_warning("%T% doesn't have a head."))
MSG_DEF_SELF(tape/no_eyes, span_warning("%T% doesn't have any eyes."))
MSG_DEF_SELF(tape/eyes_covered, span_warning("%T% is already wearing something on their eyes."))
MSG_DEF_SELF(tape/no_mouth, span_warning("%T% doesn't have a mouth."))
MSG_DEF_SELF(tape/mask_worn, span_warning("%T% is already wearing a mask."))
MSG_DEF(tape/eyes_begin, null, span_danger("%U% begins taping over %T%'s eyes!"))
MSG_DEF(tape/mouth_begin, null, span_danger("%U% begins taping up %T%'s mouth!"))

CAPABILITIES(/obj/item/tape_roll)
	configure(item_tooling(speed = 2))
	configure(item_sounds(drop = SFX_ITEMS_DROP_CARDBOARDBOX, pickup = SFX_ITEMS_PICKUP_CARDBOARDBOX))
	op("tape_eyes", at_target(/mob/living/carbon/human), priority(OP_PRIORITY_PART), answers(INTENT_USE, INTENT_ATTACK), stance(I_DISARM, I_GRAB, I_HURT), label("Tape over the eyes"),
		when_proc(PROC_REF(aimed_at_eyes)),
		needs(req_adjacent(), req(PROC_REF(firm_grip)), req(PROC_REF(has_head)), req(PROC_REF(has_eyes)),
			req(PROC_REF(eyes_free)), req(PROC_REF(face_free))),
		begins(MSG(tape/eyes_begin)), wait(3 SECONDS), then(PROC_REF(tape_eyes_done)))
	op("tape_mouth", at_target(/mob/living/carbon/human), priority(OP_PRIORITY_PART + 1), answers(INTENT_USE, INTENT_ATTACK), stance(I_DISARM, I_GRAB, I_HURT), label("Tape up the mouth"),
		when_proc(PROC_REF(aimed_at_mouth)),
		needs(req_adjacent(), req(PROC_REF(firm_grip)), req(PROC_REF(has_head)), req(PROC_REF(has_mouth)),
			req(PROC_REF(mask_free)), req(PROC_REF(face_free))),
		begins(MSG(tape/mouth_begin)), wait(3 SECONDS), then(PROC_REF(tape_mouth_done)))

/obj/item/tape_roll/proc/aimed_at_eyes(datum/act/op/A) as num
	return read_once(hud_of(A.actor)?.zone_sel?.selecting) == O_EYES

/obj/item/tape_roll/proc/aimed_at_mouth(datum/act/op/A) as num
	var/zone = read_once(hud_of(A.actor)?.zone_sel?.selecting)
	return zone == O_MOUTH || zone == BP_HEAD

/obj/item/tape_roll/proc/firm_grip(datum/act/op/A) /*returns: path*/
	return (read_once(can_place(A.target, A.actor))) ? null : /datum/msg/tape/no_grip


/obj/item/tape_roll/proc/has_head(datum/act/op/A) /*returns: path*/
	var/mob/living/carbon/human/H = A.target
	return (!!read_once(H.organs_by_name[BP_HEAD])) ? null : /datum/msg/tape/no_head


/obj/item/tape_roll/proc/has_eyes(datum/act/op/A) /*returns: path*/
	var/mob/living/carbon/human/H = A.target
	return (!!read_once(H.has_eyes())) ? null : /datum/msg/tape/no_eyes


/obj/item/tape_roll/proc/has_mouth(datum/act/op/A) /*returns: path*/
	var/mob/living/carbon/human/H = A.target
	return (!!read_once(H.check_has_mouth())) ? null : /datum/msg/tape/no_mouth


/obj/item/tape_roll/proc/eyes_free(datum/act/op/A) /*returns: path*/
	var/mob/living/carbon/human/H = A.target
	return (!H.get_equipped_item(SLOT_ID_EYES)) ? null : /datum/msg/tape/eyes_covered


/obj/item/tape_roll/proc/mask_free(datum/act/op/A) /*returns: path*/
	var/mob/living/carbon/human/H = A.target
	return (!H.get_equipped_item(SLOT_ID_MASK)) ? null : /datum/msg/tape/mask_worn


/// A helmet or hat that covers the face keeps the tape off.
/obj/item/tape_roll/proc/face_free(datum/act/op/A) as text
	var/mob/living/carbon/human/H = A.target
	var/obj/item/worn = H.get_equipped_item(SLOT_ID_HEAD)
	return (!worn || !(read_once(worn_of(worn).covers) & FACE)) ? null : span_warning("Remove their [worn] first.")

/obj/item/tape_roll/proc/tape_eyes_done(datum/act/op/A) as num
	var/mob/living/carbon/human/H = A.target
	var/mob/user = A.actor
	if(!can_place(H, user)) // the grip is checked again where the work ends
		return OP_FAILED
	act_message(user, H, others = span_danger("%U% has taped up %T%'s eyes!"))
	H.equip_to_slot_or_del(new /obj/item/clothing/glasses/sunglasses/blindfold/tape(H), SLOT_ID_EYES, authority = null)
	play_sfx(src, SFX_EFFECTS_TAPE)
	return OP_OK

/obj/item/tape_roll/proc/tape_mouth_done(datum/act/op/A) as num
	var/mob/living/carbon/human/H = A.target
	var/mob/user = A.actor
	if(!can_place(H, user)) // the grip is checked again where the work ends
		return OP_FAILED
	act_message(user, H, others = span_danger("%U% has taped up %T%'s mouth!"))
	H.equip_to_slot_or_del(new /obj/item/clothing/mask/muzzle/tape(H), SLOT_ID_MASK, authority = null)
	play_sfx(src, SFX_EFFECTS_TAPE)
	return OP_OK

/obj/item/tape_roll/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num, stance = I_HURT as text)
	if(ishuman(M))
		var/mob/living/carbon/human/H = M
		if(stance == I_HELP)
			return ITEM_INTERACT_FAILURE
		if(!can_place(H, user))
			to_chat(user, span_danger("You need to have a firm grip on [H] before you can use \the [src]!"), type = MESSAGE_TYPE_WARNING)
			return ITEM_INTERACT_FAILURE
		else
			if(hud_of(user)?.zone_sel?.selecting == BP_R_HAND || hud_of(user)?.zone_sel?.selecting == BP_L_HAND)
				if(!can_place(H, user))
					return ITEM_INTERACT_FAILURE

				var/obj/item/handcuffs/cable/tape/T = new(user)
				play_sfx(src, SFX_EFFECTS_TAPE)

				if(!T.attempt_to_cuff(H, user))
					consume(T, user)
			else
				return ..()
			return ITEM_INTERACT_SUCCESS

/obj/item/tape_roll/proc/stick(obj/item/W, mob/user) as null
	if(!istype(W, /obj/item/paper) || istype(W, /obj/item/paper/sticky) || !user.unEquip(W))
		return
	user.drop_from_inventory(W)
	var/obj/item/ducttape/tape = new(get_turf(src))
	tape.attach(W)
	user.put_in_hands(tape)
	play_sfx(src, SFX_EFFECTS_TAPE)

/obj/item/ducttape
	name = "tape"
	desc = "A piece of sticky tape."
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "tape"
	w_class = ITEMSIZE_TINY
	plane = MOB_PLANE
	anchored = FALSE
	flags = NOBLUDGEON

	var/obj/item/stuck = null

/obj/item/ducttape/examine(mob/user)
	SHOULD_CALL_PARENT(FALSE)
	return stuck.examine(user)

/obj/item/ducttape/proc/attach(obj/item/W) as null
	own_move(W, src, nameof(src.stuck)) // CONTAINED: the move takes it in
	set_icon_state(W.icon_state + "_taped")
	name = W.name + " (taped)"
	overlays = W.overlays

/// Old attack_self.
/obj/item/ducttape/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!stuck)
		return TRUE

	to_chat(user, "You remove \the [initial(name)] from [stuck].")

	user.drop_from_inventory(src)
	stuck.forceMove(get_turf(src))
	user.put_in_hands(stuck)
	rel_take(src, nameof(stuck))
	overlays = null
	consume(src, user)
	return TRUE

/// Old attackby.
/obj/item/ducttape/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(!(istype(src, /obj/item/handcuffs/cable/tape) || istype(src, /obj/item/clothing/mask/muzzle/tape)))
		return OP_DECLINE
	else
		user.drop_from_inventory(I)
		I.forceMove(src)
		consume(I, user)
		to_chat(user, span_notice("You place \the [I] back into \the [src]."))
	return OP_PASS

CAPABILITIES(/obj/item/ducttape)
	configure(item_sounds(drop = TRAIT_NONE))
	op("hand", hand(), label("Use"), then(PROC_REF(interaction_hand)))
	op("self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	owns_one(nameof(stuck), on_destroy = ON_DESTROY_CONTAINED)

/// Old attack_hand.
/obj/item/ducttape/proc/interaction_hand(datum/act/op/A) as num
	set_anchored(FALSE)
	return OP_DECLINE // Pick it up now that it's unanchored.

/obj/item/ducttape/afterattack(A /*: /atom */, mob/user, flag as num, params as text)

	if(!in_range(user, A) || istype(A, /obj/machinery/door) || !stuck)
		return

	var/turf/target_turf = get_turf(A)
	var/turf/source_turf = get_turf(user)

	var/dir_offset = 0
	if(target_turf != source_turf)
		dir_offset = get_dir(source_turf, target_turf)
		if(!(dir_offset in GLOB.cardinal))
			to_chat(user, "You cannot reach that from here.")		// can only place stuck papers in GLOB.cardinal directions, to
			return											// reduce papers around corners issue.

	user.drop_from_inventory(src)
	play_sfx(src, SFX_EFFECTS_TAPE)
	forceMove(source_turf)
	set_anchored(TRUE)

	if(params)
		var/list/mouse_control /*: list(text = text) */ = params2list(params)
		if(mouse_control["icon-x"])
			set_pixel_x(text2num(mouse_control["icon-x"]) - 16)
			if(dir_offset & EAST)
				set_pixel_x(pixel_x + 32)
			else if(dir_offset & WEST)
				set_pixel_x(pixel_x - 32)
		if(mouse_control["icon-y"])
			set_pixel_y(text2num(mouse_control["icon-y"]) - 16)
			if(dir_offset & NORTH)
				set_pixel_y(pixel_y + 32)
			else if(dir_offset & SOUTH)
				set_pixel_y(pixel_y - 32)

