/mob/living
	var/hand = null as num|null
	var/obj/item/tank/internal = null//Human/Monkey

/mob/living/equip_to_storage(obj/item/newitem, user_initiated = FALSE as num)
	// Try put it in their backpack
	var/obj/item/back = get_equipped_item(SLOT_ID_BACK)
	if(istype(back, /obj/item/storage))
		var/obj/item/storage/backpack = back
		if(!backpack.insert_refusal(newitem, user_initiated ? src : null))
			if(user_initiated)
				backpack.handle_item_insertion(newitem)
			else
				store_in(newitem, backpack)
			return back

	// Try to place it in any item that can store stuff, on the mob.
	for(var/obj/item/storage/S in contents_of(src))
		if(!S.insert_refusal(newitem, user_initiated ? src : null))
			if(user_initiated)
				S.handle_item_insertion(newitem)
			else
				store_in(newitem, S)
			return S

	if(istype(back, /obj/item/rig))	//This would be much cooler if we had componentized storage datums
		var/obj/item/rig/R = back
		if(R.rig_storage)
			var/obj/item/storage/backpack = R.rig_storage
			if(!backpack.insert_refusal(newitem, user_initiated ? src : null))
				if(user_initiated)
					backpack.handle_item_insertion(newitem)
				else
					store_in(newitem, back)
				return backpack
	return 0

/// Puts `I` into storage `S` without the user-facing insertion (no sounds or
/// messages): out of our slots if it is in one, as a ledger move.
/mob/living/proc/store_in(obj/item/I, atom/S) as null
	if(inventory_slot_id(I))
		remove_from_mob(I, S)
	else if(!move_into(S, null, I, src))
		I.forceMove(S)

//Returns the thing in our active hand
/mob/living/get_active_hand()
	return get_equipped_item(hand ? SLOT_ID_HAND_L : SLOT_ID_HAND_R)

//Returns the thing in our inactive hand
/mob/living/get_inactive_hand()
	return get_equipped_item(hand ? SLOT_ID_HAND_R : SLOT_ID_HAND_L)

//Drops the item in our active hand. TODO: rename this to drop_active_hand or something
/mob/living/drop_item(atom/Target)
	var/obj/item/item_dropped = get_active_hand()

	if (hand)
		. = drop_l_hand(Target)
	else
		. = drop_r_hand(Target)

	if (istype(item_dropped) && !QDELETED(item_dropped) && TRUE)
		after(src, 0.1 SECONDS, PROC_REF(make_item_drop_sound), with = list(item_dropped))

/mob/proc/make_item_drop_sound(obj/item/I) as null
	if(QDELETED(I))
		return

	if(sounds_of(I).drop)
		playsound(I, sounds_of(I).drop, 25, 0)

//Drops the item in our left hand
/mob/living/drop_l_hand(atom/Target)
	return drop_from_inventory(get_left_hand(), Target)

//Drops the item in our right hand
/mob/living/drop_r_hand(atom/Target)
	return drop_from_inventory(get_right_hand(), Target)

/mob/living/proc/hands_are_full() as /obj/item
	return (get_right_hand() && get_left_hand())

/// Hand membership follows ledger reslots as well as physical enter/exit moves.
READS_AS(/mob/living/proc/item_is_in_hands, OP_KEEP_HAND)

/mob/living/proc/item_is_in_hands(obj/item/I) as num
	var/id = inventory_slot_id(I)
	return id == SLOT_ID_HAND_L || id == SLOT_ID_HAND_R

/mob/living/proc/update_held_icons() as null
	for(var/obj/item/I as anything in get_all_held_items())
		I.update_held_icon()

/mob/living/proc/get_type_in_hands(T /*: path */) as /obj/item
	var/obj/item/I = get_left_hand()
	if(istype(I, T))
		return I
	I = get_right_hand()
	if(istype(I, T))
		return I
	return null

/mob/living/proc/get_left_hand() as /obj/item
	return get_equipped_item(SLOT_ID_HAND_L)

/mob/living/proc/get_right_hand() as /obj/item
	return get_equipped_item(SLOT_ID_HAND_R)

/mob/living/inventory_slot_changed(slot_id as text, atom/movable/thing, inserted as num)
	..()
	// Reslotting can change hand membership without changing the item's loc.
	op_keep_poke(src, OP_KEEP_HAND)
	// A hand emptied: the other hand's item may stop being two-handed.
	if(!inserted && (slot_id == SLOT_ID_HAND_L || slot_id == SLOT_ID_HAND_R))
		var/obj/item/other = get_equipped_item(slot_id == SLOT_ID_HAND_L ? SLOT_ID_HAND_R : SLOT_ID_HAND_L)
		if(other)
			other.update_twohanding()
			other.update_held_icon()

/mob/living/ret_grab(list/L, mobchain_limit = 5 as num)
	// We're the first!
	if(!L)
		L = list()

	// Lefty grab!
	if (istype(get_equipped_item(SLOT_ID_HAND_L), /obj/item/grab))
		var/obj/item/grab/G = get_equipped_item(SLOT_ID_HAND_L)
		var/mob/grabbed = G?.grab_target()
		L |= grabbed
		if(mobchain_limit-- > 0)
			grabbed?.ret_grab(L, mobchain_limit) // Recurse! They can update the list. It's the same instance as ours.

	// Righty grab!
	if (istype(get_equipped_item(SLOT_ID_HAND_R), /obj/item/grab))
		var/obj/item/grab/G = get_equipped_item(SLOT_ID_HAND_R)
		var/mob/grabbed = G?.grab_target()
		L |= grabbed
		if(mobchain_limit-- > 0)
			grabbed?.ret_grab(L, mobchain_limit) // Same as lefty!

	// On all but the one not called by us, this will just be ignored. Oh well!
	return L

/// The Activate Held Object menu entry shows on yourself while an item is in your active hand.
/mob/living/proc/activate_held_ready(datum/act/op/A) /*returns: path*/
	if(!get_active_hand())
		return MSG(req_silent)
	return null

/mob/living/proc/activate_held_chosen(datum/act/op/A) as num
	return activate_held() ? OP_OK : OP_FAILED

/// The hand keys (Q left, E right): selects that hand, or, when it is already the active one, uses the item it holds. TRUE when the key did something.
/mob/living/proc/hand_key(left as num) as num
	if(!isnull(hand) && (hand ? TRUE : FALSE) == (left ? TRUE : FALSE))
		log_input("Input: [key_name(src)] pressed the [left ? "left" : "right"] hand key with that hand selected: using the held item.")
		return activate_held()
	activate_hand(left ? "l" : "r")
	return !isnull(hand) && (hand ? TRUE : FALSE) == (left ? TRUE : FALSE)

/// Uses the item in the active hand (the hand key of the selected hand, the menu entry, the menu entry); FALSE when the mob cannot.
/mob/living/proc/activate_held() as num
	if(ismecha(loc))
		return FALSE

	if(stat || has_status(STAT_PARALYZED) || has_status(STAT_STUNNED))
		return FALSE

	if(restrained())
		return FALSE

	if(!checkClickCooldown())
		return FALSE

	setClickCooldown(1)

	var/obj/item/inhand = get_active_hand()
	if(inhand)
		inhand.attack_self(src)
	return TRUE

/mob/living/abiotic(full_body = 0 as num)
	if(full_body && ((get_equipped_item(SLOT_ID_HAND_L) && !( item_rules_of(get_equipped_item(SLOT_ID_HAND_L)).abstract )) || (get_equipped_item(SLOT_ID_HAND_R) && !( item_rules_of(get_equipped_item(SLOT_ID_HAND_R)).abstract )) || (get_equipped_item(SLOT_ID_BACK) || get_equipped_item(SLOT_ID_MASK))))
		return 1

	if((get_equipped_item(SLOT_ID_HAND_L) && !( item_rules_of(get_equipped_item(SLOT_ID_HAND_L)).abstract )) || (get_equipped_item(SLOT_ID_HAND_R) && !( item_rules_of(get_equipped_item(SLOT_ID_HAND_R)).abstract )))
		return 1
	return 0

/// The one drag_onto() handler of a living mob (a subtype that has a case of its own overrides this and calls ..()). The cases, in priority order:
/// 1. a small mob dragged onto an adjacent human is scooped (scoop_with_actor(), code/modules/mob/holder.dm);
/// 2. a micro-carry species (teshari) is scooped by or onto the dragger (micro_scoop_with_actor(), the teshari file);
/// 3. a mob dragged onto its dragger shows them its inventory panel (inventory_drop_with_actor()); the drop then goes on to the target's own handling.
/// Before the declared form these were three `/mob/living/MouseDrop` overrides chained through ..(); the first two stop the drop, the third does not.
/mob/living/proc/drop_input(datum/act/input/A) as num|text
	if(scoop_with_actor(A.actor, A.over))
		log_game("drag_onto: [src] scooped by drag onto [A.over] (actor [A.actor])")
		return TRUE
	if(micro_scoop_with_actor(A.actor, A.over))
		log_game("drag_onto: [src] micro-scooped by drag onto [A.over] (actor [A.actor])")
		return TRUE
	if(inventory_drop_with_actor(A.actor, A.over))
		return TRUE
	return INPUT_FALLTHROUGH

/mob/living/proc/inventory_drop_with_actor(mob/user, atom/over_object) as num
	var/mob/living/L = over_object
	if(over_object && over_object.is_incorporeal())
		return TRUE
	if(istype(L) && L != src && L == user && Adjacent(L))
		show_inventory_panel(L)
	return FALSE

/// The mob's inventory panel (LK_INVENTORY_PANEL, gone with the mob), or null until first shown.
/mob/living/proc/inventory_panel() as /datum/inventory_panel
	return link_get(src, LK_INVENTORY_PANEL)

/mob/living/proc/show_inventory_panel(mob/user, datum/tgui_state/state) as num
	if(!kind_of(src).inventory_panel)
		return FALSE

	var/datum/inventory_panel/panel = inventory_panel()
	if(!panel)
		var/panel_type = kind_of(src).inventory_panel
		panel = new panel_type(src)
		link_make(src, LK_INVENTORY_PANEL, panel)
	panel.tgui_interact(user, custom_state = state)

	return TRUE

/datum/inventory_panel
	var/mob/living/host
	tgui_id = "InventoryPanel"

/datum/inventory_panel/New(mob/living/new_host)
	if(!istype(new_host))
		spent(src)
		return
	rel_set(src, nameof(host), new_host)
	. = ..()

/datum/inventory_panel/tgui_host(mob/user)
	return host.tgui_host()

/datum/inventory_panel/tgui_status(mob/user, datum/tgui_state/state)
	if(!host)
		return STATUS_CLOSE
	if(isAI(user))
		return STATUS_CLOSE
	return ..()

CAPABILITIES(/datum/inventory_panel)
	ref_one(nameof(host), /mob/living)
	interface(null, state = nameof(GLOB.tgui_physical_state), window_var = nameof(tgui_id))
	ui_shape(slots = list_of(), internals = any, internalsValid = bool())

/datum/inventory_panel/ui_prepare(mob/user, datum/tgui/ui)
	if(!host)
		spent(src, user)
		return FALSE
	return TRUE

/datum/inventory_panel/ui_title(mob/user)
	return host.name

/// /datum/inventory_panel's window data.
/datum/inventory_panel/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = /atom/movable/screen|list(list(text = /obj/item|null|text)|list(text = text))|num) */ = list()

	var/list/slots /*: list(list(text = /obj/item|null|text)|list(text = text)) */ = list()
	slots.Add(list(list(
		"name" = "Head (Mask)",
		"item" = host.get_equipped_item(SLOT_ID_MASK),
		"act" = "mask",
	)))
	slots.Add(list(list(
		"name" = "Left Hand",
		"item" = host.get_equipped_item(SLOT_ID_HAND_L),
		"act" = "l_hand",
	)))
	slots.Add(list(list(
		"name" = "Right Hand",
		"item" = host.get_equipped_item(SLOT_ID_HAND_R),
		"act" = "r_hand",
	)))
	slots.Add(list(list(
		"name" = "Back",
		"item" = host.get_equipped_item(SLOT_ID_BACK),
		"act" = "back",
	)))
	slots.Add(list(list(
		"name" = "Pockets",
		"item" = "Empty Pockets",
		"act" = "pockets",
	)))
	data["slots"] = slots

	data["internals"] = hud_of(host)?.internals
	data["internalsValid"] = istype(host.get_equipped_item(SLOT_ID_MASK), /obj/item/clothing/mask) && istype(host.get_equipped_item(SLOT_ID_BACK), /obj/item/tank)

	return data



/datum/inventory_panel/human
	tgui_id = "InventoryPanelHuman"

/datum/inventory_panel/human/New(mob/living/carbon/human/new_host)
	if(!istype(new_host))
		spent(src)
		return
	return ..() // Let our parent assign the host.

CAPABILITIES(/datum/inventory_panel/human)
	ui_shape(specialSlots = list_of(), sensors = bool(), handcuffed = bool(), handcuffedParams = any, legcuffed = bool(), legcuffedParams = any, accessory = bool())
	op("targetSlot", ui_act("targetSlot", arg("slot", schema_text(4096))), then(PROC_REF(ui_act_targetslot)))
/datum/inventory_panel/human/proc/ui_act_targetslot(datum/act/op/A, slot as text) as num
	var/mob/user = A.actor
	var/mob/living/carbon/human/H = host
	H.handle_strip(slot, user)
	return TRUE

/datum/inventory_panel/human/ui_assets(mob/user)
	return list(
		get_asset_datum(/datum/asset/simple/inventory)
	)

/// The picture of `thing` for the inventory window of `viewer`: the address of its icon state as an asset, cut, hashed and registered once for
/// the life of the world and sent to a client once (icon_file_asset_url()), not a base64 copy built and sent with every push. Null for nothing.
/proc/inventory_panel_icon(obj/item/thing, mob/viewer) as text
	if(!thing?.icon || !viewer?.client)
		return null
	return icon_file_asset_url(thing.icon, thing.icon_state, viewer.client)

/// /datum/inventory_panel/human's window data.
/datum/inventory_panel/human/ui_data(datum/act/eval/A)
	var/list/data = list() // We don't inherit TGUI data because humans are soooo different.

	var/mob/living/carbon/human/H = host // Not my fault if this runtimes, a human inventory panel should never be created without a human attached.

	var/obj/item/clothing/under/suit = null
	if(istype(H.get_equipped_item(SLOT_ID_UNIFORM), /obj/item/clothing/under))
		suit = H.get_equipped_item(SLOT_ID_UNIFORM)

	var/list/slots = list()
	for(var/entry in H.species.hud.gear)
		var/list/slot_ref = H.species.hud.gear[entry]
		if((slot_ref["slot"] in list(SLOT_ID_POCKET_L, SLOT_ID_POCKET_R)))
			continue
		var/obj/item/thing_in_slot = H.get_equipped_item(slot_ref["slot"])
		UNTYPED_LIST_ADD(slots, list(
			"name" = slot_ref["name"],
			"item" = thing_in_slot,
			"icon" = inventory_panel_icon(thing_in_slot, A.actor),
			"act" = "targetSlot",
			"params" = list("slot" = slot_ref["slot"]),
		))
	data["slots"] = slots

	var/list/specialSlots = list()
	if(H.species.hud.has_hands)
		UNTYPED_LIST_ADD(specialSlots, list(
			"name" = "Left Hand",
			"item" = H.get_equipped_item(SLOT_ID_HAND_L),
			"icon" = inventory_panel_icon(H.get_equipped_item(SLOT_ID_HAND_L), A.actor),
			"act" = "targetSlot",
			"params" = list("slot" = SLOT_ID_HAND_L),
		))
		UNTYPED_LIST_ADD(specialSlots, list(
			"name" = "Right Hand",
			"item" = H.get_equipped_item(SLOT_ID_HAND_R),
			"icon" = inventory_panel_icon(H.get_equipped_item(SLOT_ID_HAND_R), A.actor),
			"act" = "targetSlot",
			"params" = list("slot" = SLOT_ID_HAND_R),
		))
	data["specialSlots"] = specialSlots

	data["internals"] = hud_of(H)?.internals
	data["internalsValid"] = (istype(H.get_equipped_item(SLOT_ID_MASK), /obj/item/clothing/mask) || istype(H.get_equipped_item(SLOT_ID_HEAD), /obj/item/clothing/head/helmet/space)) && (istype(H.get_equipped_item(SLOT_ID_BACK), /obj/item/tank) || istype(H.get_equipped_item(SLOT_ID_BELT), /obj/item/tank) || istype(H.get_equipped_item(SLOT_ID_SUIT_STORAGE), /obj/item/tank))

	data["sensors"] = FALSE
	if(istype(suit) && suit.has_sensor == 1)
		data["sensors"] = TRUE

	data["handcuffed"] = FALSE
	data["handcuffedParams"] = null
	if(H.get_equipped_item(SLOT_ID_HANDCUFFED))
		data["handcuffed"] = TRUE
		data["handcuffedParams"] = list("slot" = SLOT_ID_HANDCUFFED)

	data["legcuffed"] = FALSE
	data["legcuffedParams"] = null
	if(H.get_equipped_item(SLOT_ID_LEGCUFFED))
		data["legcuffed"] = TRUE
		data["legcuffedParams"] = list("slot" = SLOT_ID_LEGCUFFED)

	data["accessory"] = FALSE
	if(suit && LAZYLEN(suit.accessories))
		data["accessory"] = TRUE

	return data
