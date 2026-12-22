// Hand procs for player-controlled SA's
/mob/living/simple_mob/swap_hand()
	var/target = isnull(hand) ? FALSE : !hand
	if(!hand_works(target))
		settle_active_hand()
		return
	set_hand(target)
	op_keep_poke(src, OP_KEEP_HAND)
	update_hand_hud()

/mob/living/simple_mob/put_in_hands(obj/item/W) // No hands.
	if(has_hands)
		put_in_active_hand(W)
		return 1
	W.forceMove(get_turf(src))
	return 1

//Puts the item into our active hand if possible. returns 1 on success.
/mob/living/simple_mob/put_in_active_hand(obj/item/W)
	if(!has_hands)
		return FALSE
	return (hand ? put_in_l_hand(W) : put_in_r_hand(W))

/// The held sprite of the item in `slot` (SLOT_ID_HAND_L or SLOT_ID_HAND_R), or null. The draw reads the hand slots and watches what they hold.
/mob/living/simple_mob/proc/hand_look(datum/look/look, slot as text) as /image
	var/obj/item/held = get_equipped_item(slot)
	if(!held)
		return null
	look.watch(held)
	look.watch_look(held)
	return held.held_look_image(slot == SLOT_ID_HAND_R)

/// A held item sits in its hand's place on the HUD.
/mob/living/simple_mob/inventory_slot_changed(slot_id as text, atom/movable/thing, inserted as num)
	..()
	var/obj/item/held = thing
	if(!inserted || !istype(held))
		return
	if(slot_id == SLOT_ID_HAND_R)
		held.screen_loc = ui_rhand
	else if(slot_id == SLOT_ID_HAND_L)
		held.screen_loc = ui_lhand

//Can insert extra huds into the hud holder here.
/mob/living/simple_mob/proc/extra_huds(datum/hud/hud,icon/ui_style,list/hud_elements /*: list(/atom/movable/screen|/atom/movable/screen/lleill|/atom/movable/screen/shadekin|/atom/movable/screen/xenochimera/danger_level|/atom/movable/screen/zone_sel) */) as null
	return

//If they can or cannot use tools/machines/etc
/mob/living/simple_mob/IsAdvancedToolUser()
	return has_hands

/mob/living/simple_mob/proc/IsHumanoidToolUser(atom/tool) as num
	if(!humanoid_hands)
		var/display_name = null
		if(tool)
			display_name = tool
		else
			display_name = "object"
		to_chat(src, span_danger("Your [hand_form] are not fit for use of \the [display_name]."), type = MESSAGE_TYPE_WARNING)
	return humanoid_hands

