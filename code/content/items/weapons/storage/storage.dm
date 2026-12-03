// Storage items (doc/rewrite/containment.md section 8; doc/rewrite/final_api.html section 11 "Containers and slots").
//
// A storage item is a holder with one internal slot (/datum/relation_definition/slot/storage) and the storage() capability (code/library/containers/storage.dm)
// that says what the slot takes and what a person can do with the item: its ops, its rules and the settings below. Everything goes in and out
// through the containment ledger (C1):
//
//   S.insert_refusal(W, user)            why W can't go in, or null
//   S.insert_item(W, user, silent)       put W in (from a hand, the floor, another holder)
//   S.remove_from_storage(W, dest, user) take W out to dest (null: the floor)
//   S.gather_all(turf, user)             quick-gather everything on a tile
//   S.drop_contents(user)                quick-empty onto the floor
//
// Capacity is the slot's: the ledger keeps the storage-cost units used (max_storage_space is the limit) and storage_slots caps the count, so no
// check re-adds the contents. What a storage takes is declared with its capability: configure(storage(accepts = list(types), refuses = list(types),
// max_size = ITEMSIZE_X)) in the type's CAPABILITIES list; restrict_hold() narrows one instance (an exact-fit kit).
//
// The HUD (/datum/storage_hud) is made when someone opens the storage and deleted when the last viewer closes it, so a storage nobody is looking
// into has no screen objects.
//
// For use_to_pickup and allow_quick_gather, see /obj/item/attackby() (items.dm).

/obj/item/storage
	name = "storage"
	icon = 'icons/obj/storage.dmi'
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_storage.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_storage.dmi',
		)
	w_class = ITEMSIZE_NORMAL
	MATERIAL_BULK(MAT_FIBERS, 50)

	/// Mobs looking into this storage.
	var/list/is_seeing
	/// The open HUD, shared by everyone in is_seeing. Null when nobody looks.
	var/tmp/datum/storage_hud/hud

	/// Capacity in storage-cost units (get_storage_cost()).
	var/max_storage_space = ITEMSIZE_COST_SMALL * 4
	/// Most things this holds, or null for no count limit. Also picks the
	/// boxed HUD layout over the volume bar.
	var/storage_slots = null
	var/use_to_pickup	//Set this to make it possible to use this item in an inverse way, so you can have the item in your hand and click items on the floor to pick them up.
	var/display_contents_with_number	//Set this to make the storage item group contents of the same type and display them as a number.
	var/allow_quick_empty	//Set this variable to allow the object to have the 'empty' verb, which dumps all the contents on the floor.
	var/allow_quick_gather	//Set this variable to allow the object to have the 'toggle mode' verb, which quickly collects all items from a tile.
	var/collection_mode = 1;  //0 = pick one at a time, 1 = pick all on tile
	var/use_sound = SFX_RUSTLE	//sound played when used. null for no sound.
	var/list/starts_with //Things to spawn on the box on spawn
	var/empty //Mapper override to spawn an empty version of a container that usually has stuff
	/// If you can use this storage while in a pocket
	var/pocketable = FALSE
	/// Used for attack_self chain
	var/special_handling = FALSE

CAPABILITIES(/obj/item/storage)
	configure(obj_rules(show_messages = 1))
	storage(
		space = nameof(/obj/item/storage::max_storage_space),
		slots = nameof(/obj/item/storage::storage_slots),
		max_size = ITEMSIZE_SMALL,
		empties = nameof(/obj/item/storage::allow_quick_empty),
		gather_toggle = nameof(/obj/item/storage::allow_quick_gather),
		special = nameof(/obj/item/storage::special_handling),
		pocketable = nameof(/obj/item/storage::pocketable),
		quiet = list(/obj/item/hand_labeler))
	op("feed_replacer", item(/obj/item/lightreplacer), when(PROC_REF(has_bulbs_for)), label("Refill the light replacer"),
		then(PROC_REF(feed_replacer)))
	owns_one(nameof(hud), /datum/storage_hud)
	ref_many(nameof(is_seeing), /mob)
	drag_onto(PROC_REF(mousedrop_input))
	// A single click of an empty hand on a carried storage is "hold" (it stays where it is); a double click opens it.
	op("hold", hand(), when(PROC_REF(clicked_carried)), then(PROC_REF(single_click_carried)))
	click_order(BIND_HAND, "hold", "storage.open")
	double_click_on(PROC_REF(open_on_double_click))
	setup(PROC_REF(storage_start))

/// An empty hand's click on this storage while the person carries it (a click only: the menu lists "Open", not this).
/obj/item/storage/proc/clicked_carried(datum/act/op/A)
	return (A.origin & ORIGIN_CLICK) && isnull(A.held) && loc == A.actor

/// A single click of an empty hand on a carried storage does not open it (a double click does, open_on_double_click()), and the click is
/// answered here so it is not the item's pick-up either (that took a worn bag off the back, and a double click's first click would). A
/// storage in a pocket still comes to the hand, as it did, unless it is used from the pocket (`pocketable`).
/obj/item/storage/proc/single_click_carried(datum/act/op/A)
	var/mob/living/carbon/human/H = A.actor
	if(istype(H) && !pocketable && !H.get_active_hand() && (H.get_equipped_item(SLOT_ID_POCKET_L) == src || H.get_equipped_item(SLOT_ID_POCKET_R) == src))
		H.put_in_hands(src)
		log_input("Input: [key_name(H)] clicked [src] ([type]) in a pocket: it comes to the hand (a double click opens it).")
		return OP_OK
	log_input("Input: [key_name(A.actor)] clicked the carried [src] ([type]) once: not opened (a double click opens it).")
	return OP_OK

/// A double click opens a storage the person carries, whatever is in the active hand (a single click does not: the storage capability's "hold" op
/// answers it, and the inbox holds the first click of a double click and drops it when this takes the double click, so a held item is not put in
/// first). It runs the capability's "open" op with an empty hand: opening is not a use of the held item, and the op's own conditions decide the
/// rest (the storage on the person, a locked case's show_to()). What the op does not take goes on to the mob's double click, and the held first
/// click runs as the single click it was (a bag on the floor still takes the held item).
/obj/item/storage/proc/open_on_double_click(datum/act/input/A)
	var/mob/user = A.actor
	if(!user)
		return INPUT_FALLTHROUGH
	var/obj/item/held = user.get_active_hand()
	var/datum/op_result/result = perform_op(user, src, "storage.open", null, ORIGIN_CLICK)
	var/opened = result && result.outcome != ACT_REFUSED
	log_input("Input: [key_name(user)] double-clicked [src] ([type]) holding [held ? "[held] ([held.type])" : "nothing"]: [opened ? "opened" : "not opened ([result?.reason || "no outcome"])"].")
	return opened ? TRUE : INPUT_FALLTHROUGH

/// A held light replacer that has room takes the good bulbs out of a storage.
/obj/item/storage/proc/has_bulbs_for(datum/act/op/A)
	return holds_good_bulb() && A.actor.lets_go_of_held()

/// Whether it holds a bulb or tube that still works.
/obj/item/storage/proc/holds_good_bulb()
	for(var/obj/item/light/L in slot_contents(CONTAINER_SLOT_STORAGE))
		if(L.status == 0)
			return TRUE
	return FALSE

READS_AS(/obj/item/storage/proc/holds_good_bulb, STORAGE_CONTENTS_KEY)

/// How many things it holds, declared or real: what a look that shows the fill reads. It is published as STORAGE_CONTENTS_KEY when a move changes it.
/obj/item/storage/proc/held_count()
	return storage_total(src)

READS_AS(/obj/item/storage/proc/held_count, STORAGE_CONTENTS_KEY)

/// What it holds, a copy in the order the window shows it (the things themselves, so a look can read them). Published as held_count() is.
/obj/item/storage/proc/held_things()
	return slot_contents(CONTAINER_SLOT_STORAGE)

READS_AS(/obj/item/storage/proc/held_things, STORAGE_CONTENTS_KEY)

/obj/item/storage/proc/feed_replacer(datum/act/op/A)
	var/obj/item/lightreplacer/LP = A.held
	if(LP.uses >= LP.max_uses)
		return OP_REFUSED
	var/amt_inserted = 0
	for(var/obj/item/light/L in stored_items())
		if(L.status == 0 && LP.uses < LP.max_uses)
			LP.add_uses(1)
			amt_inserted++
			consume(L, A.actor)
	if(!amt_inserted)
		return OP_REFUSED
	to_chat(A.actor, "You inserted [amt_inserted] light\s into \the [LP.name]. You have [LP.uses] light\s remaining.")
	return OP_OK

/// An item that does something of its own when it is put into a storage (a tray with things on it spills) answers TRUE to stop the put-in.
/obj/item/proc/storage_balks(obj/item/storage/S, mob/user)
	return FALSE

// ---- Lifecycle ----

/// Once the storage is made: its starting contents are made (or dropped), and its capacity grows to fit what it holds.
/obj/item/storage/proc/storage_start()
	if(LAZYLEN(starts_with) && !empty)
		// starts_with values are list(count, variant). See code/datums/variants/spawn_with_variant.dm.
		BOOT_PHASE_BEGIN(bp_declare)
		create_spawn_contents(starts_with)
		set_starts_with(null)
		BOOT_PHASE_END(bp_declare, "storage_start: create_spawn_contents", src)
	else
		starts_with = null

	BOOT_PHASE_BEGIN(bp_calibrate)
	calibrate_size()
	BOOT_PHASE_END(bp_calibrate, "storage_start: calibrate_size", src)


// closes on everyone looking into it and leaves its wearer.
/obj/item/storage/on_destroy(force)
	close_all()
	for(var/mob/M as anything in is_seeing?.Copy())
		hide_from(M)
	if(ismob(loc))
		var/mob/M = loc
		M.remove_from_mob(src)
	..()

/obj/item/storage/equipped(mob/user, slot)
	return ..()

/obj/item/storage/examine(mob/user, infix, suffix)
	return ..()

// ALLOW(sys_entry_override): virtual contents must be made real before the base emp_act recurses into contents; a reaction runs only after that recursion
/obj/item/storage/emp_act(severity, recursive)
	return ..()

/// Spawned and mapped contents may not fit the type's capacity: grow it to
/// fit. Runs once at Initialize, over what was made inside.
/obj/item/storage/proc/calibrate_size()
	var/total_storage_space = 0
	for(var/obj/item/I in contents)
		total_storage_space += I.get_storage_cost()
	if(total_storage_space)
		set_max_storage_space(max(total_storage_space, max_storage_space))

// ---- Insertion ----

/// Why `W` can't go in right now, or null if it can. One ledger check: the
/// slot's acceptance and hold constraint, the count and space limits, and
/// whether `W` can leave where it is. `user` is the mover (may be null).
/// Text: dq_ledger_refusal() is the boundary that turns the slot's reason (a /datum/msg, admission.md D1) into what a player reads.
/obj/item/storage/proc/insert_refusal(obj/item/W, mob/user)
	return dq_ledger_refusal(W, src, CONTAINER_SLOT_STORAGE, user)

/// Tell `user` why `W` didn't go in.
/obj/item/storage/proc/refuse_insert(obj/item/W, mob/user, reason)
	if(!user || !reason || istype(W, /obj/item/hand_labeler))
		return
	to_chat(user, span_notice("\The [W] won't go in \the [src]: [reason]."))

/// Checks, then puts `W` in: out of `user`'s hands or inventory, off the floor
/// or out of another holder. Returns TRUE if it went in. Refusals are not
/// reported here (see try_insert()). `prevent_warning` skips the visible
/// message, for putting many things in at once.
/obj/item/storage/proc/insert_item(obj/item/W, mob/user, prevent_warning = FALSE)
	if(insert_refusal(W, user))
		return FALSE
	if(user)
		if(!stall_insertion(W, user)) // Slow storage runs its delay and retries
			return FALSE
		if(insert_refusal(W, user)) // Things change while stalling
			return FALSE

	var/mob/wearer = ismob(W.loc) ? W.loc : null
	if(wearer)
		// Still mob inventory (C3): let the mob clear its slot, then move.
		// Nothing sleeps between the check above and this move.
		wearer.remove_from_mob(W, src)
		if(W.loc != src)
			return FALSE
		W.dropped(wearer)
	else if(!move_into(src, CONTAINER_SLOT_STORAGE, W, user))
		return FALSE

	W.on_enter_storage(src)
	if(user)
		add_fingerprint(user)
		if(use_sound)
			playsound(src, use_sound, 50, 0, -5)
		if(!prevent_warning)
			for(var/mob/M in viewers(user, null))
				if(M == user)
					to_chat(user, span_notice("You put \the [W] into [src]."))
				else if(get_dist(M, user) <= 1) //If someone is standing close enough, they can tell what it is...
					M.show_message(span_notice("\The [user] puts [W] into [src]."))
				else if(W.w_class >= 3) //Otherwise they can only see large or normal items from a distance...
					M.show_message(span_notice("\The [user] puts [W] into [src]."))
	return TRUE

/// insert_item() that tells `user` why when it's refused.
/obj/item/storage/proc/try_insert(obj/item/W, mob/user, prevent_warning = FALSE)
	var/refusal = insert_refusal(W, user)
	if(refusal)
		refuse_insert(W, user, refusal)
		return FALSE
	return insert_item(W, user, prevent_warning)

/// Called before insertion completes, allowing you to delay or cancel it. Only
/// for moves with a user.
/obj/item/storage/proc/stall_insertion(obj/item/W, mob/user)
	return TRUE

// ---- Removal ----

/// Takes `W` out to `new_location` (null: the floor under this). Returns TRUE
/// if it came out. `user` is whoever takes it (may be null).
/obj/item/storage/proc/remove_from_storage(obj/item/W, atom/new_location, mob/user)
	if(!istype(W) || W.loc != src)
		return FALSE

	if(user && !stall_removal(W, user, new_location)) // Slow storage runs its delay and retries
		return FALSE
	if(W.loc != src)
		return FALSE

	var/atom/destination = new_location || get_turf(src)
	if(!destination)
		return FALSE
	if(new_location && ismob(loc))
		W.dropped(user || loc)
	return storage_exit(W, destination, user)

/// remove_from_storage()'s commit, after any stall: moves `W` to `destination` and runs the storage
/// side (layer, maptext, on_exit_storage(), icon). Never sleeps. `checked`: the caller already
/// checked the move (a one-call transfer, code/datums/ownership/transfer.dm), so it commits straight
/// into `slot` with `flags`; otherwise slot_remove() checks it.
/obj/item/storage/proc/storage_exit(obj/item/W, atom/destination, mob/user, slot = null, flags = 0, checked = FALSE)
	var/previous_plane = W.plane
	var/previous_layer = W.layer
	if(ismob(destination))
		W.hud_layerise()
	else
		W.reset_plane_and_layer()
	var/moved
	if(checked)
		moved = dq_ledger_force_move(W, destination, flags, slot)
	else
		moved = slot_remove(W, destination, user)
	if(!moved)
		W.set_plane(previous_plane)
		W.set_layer(previous_layer)
		return FALSE
	if(W.maptext)
		W.maptext = ""
	W.on_exit_storage(src)
	return TRUE

/// Called before removal completes, allowing you to delay or cancel it. Only
/// for moves with a user.
/obj/item/storage/proc/stall_removal(obj/item/W, mob/user)
	return TRUE

/// Every item in here, in the order the HUD shows them.
/obj/item/storage/proc/stored_items()
	. = list()
	for(var/obj/item/I in slot_contents(CONTAINER_SLOT_STORAGE))
		. += I

/// Keep the HUD in step with every move in or out, however it happened.
/obj/item/storage/on_slot_changed(slot_id, atom/movable/thing, inserted)
	PUBLISH_CHANGE(src, STORAGE_CONTENTS_KEY)
	if(hud)
		refresh_hud()
	// A worn storage shows what is in it on the wearer's sprite.

// ---- Gather and empty ----

/obj/item/storage/proc/gather_all(turf/T, mob/user)
	var/list/rejections = list()
	var/success = 0
	var/failure = 0

	for(var/obj/item/I in turf_contents_of_type(T, /obj/item))
		if(I.type in rejections) // To limit bag spamming: any given type only complains once
			continue
		var/refusal = insert_refusal(I, user)
		if(refusal)
			refuse_insert(I, user, refusal)
			rejections += I.type
			failure = 1
			continue
		if(insert_item(I, user, TRUE))
			success = 1
	if(success && !failure)
		to_chat(user, span_notice("You put everything in [src]."))
	else if(success)
		to_chat(user, span_notice("You put some things in [src]."))
	else
		to_chat(user, span_notice("You fail to pick anything up with \the [src]."))

/// Switches between gathering a whole tile at once and one item at a time.
/obj/item/storage/proc/toggle_gathering(mob/user)
	collection_mode = !collection_mode
	switch (collection_mode)
		if(1)
			to_chat(user, "[src] now picks up all items on a tile at once.")
		if(0)
			to_chat(user, "[src] now picks up one item at a time.")

/// Quick-empty onto the floor, if `user` can.
/obj/item/storage/proc/try_quick_empty(mob/user)
	return user.empty_storage(src)

/// An actor with the physical dumping transaction still needs a clear, nearby floor.
/obj/item/storage/proc/finish_quick_empty(mob/user)
	if(user.incapacitated() || !Adjacent(user) || isbelly(user.loc))
		return FALSE
	drop_contents(user)
	return TRUE

/// Everything out onto the floor under this.
/obj/item/storage/proc/drop_contents(mob/user)
	if(user)
		hide_from(user)
	var/turf/T = get_turf(src)
	for(var/obj/item/I as anything in stored_items())
		remove_from_storage(I, T, user)

//Useful for spilling the contents of containers all over the floor
/obj/item/storage/proc/spill(dist = 2, turf/T = null)
	if (!istype(T))//If its not on the floor this might cause issues
		T = get_turf(src)
	for(var/obj/item/I as anything in stored_items())
		remove_from_storage(I, T)
		I.tumble(2)

/obj/item/storage/proc/return_inv()
	var/list/L = list()
	L += slot_contents(CONTAINER_SLOT_STORAGE)
	for(var/obj/item/storage/S in slot_contents(CONTAINER_SLOT_STORAGE))
		L += S.return_inv()
	for(var/obj/item/gift/G in slot_contents(CONTAINER_SLOT_STORAGE))
		L += G.gift
		if (istype(G.gift, /obj/item/storage))
			L += G.gift:return_inv()
	return L

// ---- Interaction ----

/// The native MouseDrop's actor and arguments, handed over by the engine (drag_onto(), code/engine/lifeforms/input.dm).
/obj/item/storage/proc/mousedrop_input(datum/act/input/A)
	if(!handle_inventory_drop(A.actor, A.over))
		return INPUT_FALLTHROUGH

/obj/item/storage/handle_inventory_drop(mob/user, obj/over_object)
	if(!canremove)
		return TRUE

	if (isliving(user) || isobserver(user))

		if(istype(user.loc,/obj/mecha)) // stops inventory actions in a mech. why?
			return TRUE

		if(over_object == user && Adjacent(user)) // this must come before the screen objects only block
			open(user)
			return TRUE

		if(!(istype(over_object, /atom/movable/screen)))
			return FALSE

		//makes sure that the storage is equipped, so that we can't drag it into our hand from miles away.
		if(!(loc == user) || (loc && loc.loc == user))
			return TRUE

		if(user.restrained() || user.stat || user.is_paralyzed() || user.incapacitated(INCAPACITATION_KNOCKOUT))
			return TRUE

		switch(over_object.name)
			if("r_hand")
				user.unEquip(src)
				user.put_in_r_hand(src)
			if("l_hand")
				user.unEquip(src)
				user.put_in_l_hand(src)
		add_fingerprint(user)
	return TRUE

/// Opens the storage for `user`, or closes it when they are looking into it. FALSE when it did neither (not a living thing).
/obj/item/storage/proc/toggle_window(mob/user)
	if(user in is_seeing)
		close(user)
		return TRUE
	if(!isliving(user))
		return FALSE
	open(user)
	return TRUE

/// Picking the storage up: whoever was looking inside stops.
/obj/item/storage/pickup(mob/user)
	for(var/mob/M in range(1))
		if (M.s_active == src)
			close(M)
	return ..()

/**
 * Collect `target` with this bag when it is in pickup mode: its whole tile in
 * collection mode, else just it. TRUE when the bag is a pickup bag (it acted).
 */
/obj/item/storage/proc/try_collect(obj/item/target, mob/user)
	if(!use_to_pickup)
		return FALSE
	if(collection_mode) //Mode is set to collect all items
		if(isturf(target.loc))
			gather_all(target.loc, user)
	else
		try_insert(target, user)
	return TRUE

/obj/item/storage/AllowDrop()
	return TRUE

// ---- Legacy wrappers for mob inventory (C3 moves these callers onto slots) ----
// Only for: /mob/living/equip_to_storage (mob/living/inventory.dm, 3 calls),
// human/inventory.dm (the worn belt) and protean_rig.dm (the rig backpack).
// The mover is whoever holds the item, if anyone. Don't add callers.

/obj/item/storage/proc/handle_item_insertion(obj/item/W, prevent_warning = FALSE)
	return insert_item(W, ismob(W?.loc) ? W.loc : null, prevent_warning)

// ---- Opening and the HUD ----

/obj/item/storage/proc/open(mob/user)
	if (use_sound)
		var/obj/belly/B = user.loc
		if(isliving(user) && (!isbelly(B) || !(B.mode_flags & DM_FLAG_MUFFLEITEMS)))
			playsound(src, src.use_sound, 50, 0, -5)
	if(user.s_active && user.s_active != src)
		user.s_active.close(user)
	show_to(user)

/obj/item/storage/proc/close(mob/user)
	hide_from(user)
	rel_clear(user, nameof(/mob::s_active))

/obj/item/storage/proc/close_all()
	for(var/mob/M in can_see_contents())
		close(M)
		. = 1

/obj/item/storage/proc/can_see_contents()
	var/list/cansee = list()
	for(var/mob/M in is_seeing?.Copy())
		if(M.s_active == src && M.client)
			cansee |= M
		else
			hide_from(M)
	return cansee

/// Shows the HUD to `user`, making it if nobody else is looking. A viewer
/// without a client is tracked the same way (can_see_contents() drops it).
/obj/item/storage/proc/show_to(mob/user)
	if(user.s_active != src)
		for(var/obj/item/I as anything in stored_items())
			if(I.on_found(user))
				return
	if(user.s_active && user.s_active != src)
		user.s_active.hide_from(user)

	if(!hud)
		rel_set(src, nameof(hud), new /datum/storage_hud(src))
	rel_add(src, nameof(is_seeing), user)
	rel_set(user, nameof(/mob::s_active), src)
	var/client/C = user.client
	if(C)
		C.screen += hud.screen_atoms()
		C.screen += hud.shown

/// Takes the HUD off `user`'s screen. The last viewer out deletes it.
/obj/item/storage/proc/hide_from(mob/user)
	rel_remove(src, nameof(is_seeing), user)
	var/client/C = user.client
	if(C && hud)
		C.screen -= hud.screen_atoms()
		for(var/obj/item/I as anything in hud.shown)
			if(I.loc != user)
				C.screen -= I
	if(user.s_active == src)
		rel_clear(user, nameof(/mob::s_active))
	if(!LAZYLEN(is_seeing))
		rel_clear(src, nameof(hud))

/// Lays the HUD out again after a change, for everyone looking.
/obj/item/storage/proc/refresh_hud()
	if(!hud)
		return
	var/list/before = hud.screen_atoms() + hud.shown
	hud.layout()
	var/list/after = hud.screen_atoms() + hud.shown
	var/list/gone = before - after
	var/list/added = after - before
	for(var/mob/M as anything in is_seeing)
		var/client/C = M.client
		if(!C)
			continue
		for(var/atom/movable/A as anything in gone)
			if(A.loc != M)
				C.screen -= A
		C.screen += added

/// Legacy name for refresh_hud(), still called by the vore egg (C7).
/obj/item/storage/proc/orient2hud()
	refresh_hud()

/// The screen objects for one open storage. Made on the first open, deleted
/// when the last viewer closes it, and shared by everyone looking in.
/datum/storage_hud
	var/obj/item/storage/storage
	/// Boxed layout: the "block" background. Bar layout: start, continue, end.
	var/list/atom/movable/screen/storage/backdrop
	var/atom/movable/screen/close/closer
	/// One click catcher per shown item.
	var/list/atom/movable/storage_slot/catchers
	/// Relation list view: items placed on screen, in layout order (one per type with
	/// display_contents_with_number). on_destroy() unpins each.
	var/list/obj/item/shown
	/// The catchers the running layout() has not matched to an item yet (null between layouts).
	var/list/layout_stale

CAPABILITIES(/datum/storage_hud)
	owns_one(nameof(closer), /atom/movable/screen/close)
	owns_many(nameof(backdrop))
	owns_many(nameof(catchers))
	ref_many(nameof(shown), /obj/item)
	ref_one(nameof(storage), /obj/item/storage)

GLOBAL_VAR_INIT(storage_hud_count, 0)

/datum/storage_hud/New(obj/item/storage/S)
	..()
	rel_set(src, nameof(storage), S)
	rel_set(src, nameof(backdrop), list())
	rel_set(src, nameof(catchers), list())
	var/obj/item/storage/master = S
	if(S.storage_slots)
		rel_add(src, nameof(backdrop), new_backdrop(master, "block"))
	else
		rel_add(src, nameof(backdrop), new_backdrop(master, "storage_start"))
		rel_add(src, nameof(backdrop), new_backdrop(master, "storage_continue"))
		rel_add(src, nameof(backdrop), new_backdrop(master, "storage_end"))
	rel_set(src, nameof(closer), new /atom/movable/screen/close())
	rel_set(closer, nameof(closer.master_ref), master)
	closer.icon_state = "storage_close"
	closer.hud_layerise()
	GLOB.storage_hud_count++
	layout()


// shown items lose their count text; the global hud count drops.
/datum/storage_hud/on_destroy(force)
	GLOB.storage_hud_count--
	for(var/obj/item/I as anything in shown)
		I.maptext = ""
	..()

/datum/storage_hud/proc/new_backdrop(obj/item/storage/master, state)
	var/atom/movable/screen/storage/B = new()
	B.name = "storage"
	rel_set(B, nameof(B.master_ref), master)
	B.set_icon_state(state)
	return B

/// Every screen object to put on a viewer's screen (items are in `shown`).
/datum/storage_hud/proc/screen_atoms()
	. = backdrop + closer
	if(storage.storage_slots)
		. += catchers

/// Places the items and sizes the backdrop.
/datum/storage_hud/proc/layout()
	// The catchers (and the box segments they carry) are kept across a re-layout: one that still stands for a shown item is moved in place, a
	// new item gets a new one drawn at once, and only the ones left over are deleted. Making them all again leaves the new ones undrawn until the
	// draw queue reaches them, which shows as the box around every stored item flashing on each insert and removal.
	layout_stale = catchers ? catchers.Copy() : list()
	var/list/items = storage.hud_order(storage.stored_items())
	var/list/counts
	if(storage.display_contents_with_number)
		counts = list()
		var/list/samples = list()
		for(var/obj/item/I as anything in items)
			var/key = storage.hud_group_key(I)
			if(isnull(counts[key]))
				samples += I
				counts[key] = 0
			counts[key] += storage.hud_group_amount(I)
		for(var/obj/item/I as anything in items - samples)
			I.screen_loc = null
		items = samples
	rel_clear(src, nameof(shown))
	for(var/obj/item/I as anything in items)
		rel_add(src, nameof(shown), I)
	if(storage.storage_slots)
		boxes_layout(counts)
	else
		bar_layout()
	for(var/atom/movable/storage_slot/gone as anything in layout_stale)
		rel_remove(src, nameof(catchers), gone)
	layout_stale = null

/// The catcher that stands for `I`: the one it had before this layout, else a new one.
/datum/storage_hud/proc/add_catcher(obj/item/I)
	var/atom/movable/storage_slot/SS
	for(var/atom/movable/storage_slot/old as anything in layout_stale)
		if(old.held_item == I)
			SS = old
			layout_stale -= old
			break
	if(!SS)
		SS = new(null, I)
		rel_add(src, nameof(catchers), SS)
	SS.screen_loc = I.screen_loc
	SS.mouse_opacity = MOUSE_OPACITY_OPAQUE
	return SS

/// Fixed-size storage (belts, boxes): a grid up to seven wide.
/datum/storage_hud/proc/boxes_layout(list/counts)
	var/rows = 0
	var/cols = min(7, storage.storage_slots) - 1
	if(length(shown) > 7)
		rows = round((length(shown) - 1) / 7) // 7 is the maximum allowed width.
	var/atom/movable/screen/storage/boxes = backdrop[1]
	boxes.screen_loc = "4:16,2:16 to [4+cols]:16,[2+rows]:16"
	var/cx = 4
	var/cy = 2 + rows
	for(var/obj/item/I as anything in shown)
		I.screen_loc = "[cx]:16,[cy]:16"
		if(counts)
			var/n = counts[storage.hud_group_key(I)]
			I.maptext = span_white("[n > 1 ? "[n]" : ""]")
		else
			I.maptext = ""
		I.hud_layerise()
		add_catcher(I)
		cx++
		if(cx > 4 + cols)
			cx = 4
			cy--
	closer.screen_loc = "[4+cols+1]:16,2:16"

/// Volume storage (bags): a bar sized to max_storage_space, each item a
/// segment sized to its storage cost.
/datum/storage_hud/proc/bar_layout()
	SHOULD_NOT_SLEEP(TRUE)
	// Static prototypes, mutated per item: this proc must never sleep.
	var/static/mutable_appearance/stored_start
	var/static/mutable_appearance/stored_continue
	var/static/mutable_appearance/stored_end
	if(!stored_start)
		stored_start = mutable_appearance(icon = 'icons/mob/screen1.dmi', icon_state = "stored_start", layer = 0.1, plane = PLANE_PLAYER_HUD_ITEMS)
		stored_continue = mutable_appearance(icon = 'icons/mob/screen1.dmi', icon_state = "stored_continue", layer = 0.1, plane = PLANE_PLAYER_HUD_ITEMS)
		stored_end = mutable_appearance(icon = 'icons/mob/screen1.dmi', icon_state = "stored_end", layer = 0.1, plane = PLANE_PLAYER_HUD_ITEMS)

	// Smaller capacities get a shorter bar; halved so boxes of tiny things aren't cluttered.
	var/baseline_max_storage_space = INVENTORY_STANDARD_SPACE / 2
	var/storage_cap_width = 2 //length of sprite for start and end of the box representing total storage space
	var/stored_cap_width = 4 //length of sprite for start and end of the box representing the stored item
	var/max_space = max(1, storage.max_storage_space)
	var/storage_width = min(round(224 * max_space / baseline_max_storage_space, 1), 274)

	var/atom/movable/screen/storage/bar_start = backdrop[1]
	var/atom/movable/screen/storage/bar_continue = backdrop[2]
	var/atom/movable/screen/storage/bar_end = backdrop[3]
	vis_clear(bar_start)

	var/matrix/M = matrix()
	M.Scale((storage_width - storage_cap_width * 2 + 3) / 32, 1)
	bar_continue.transform = M

	bar_start.screen_loc = "4:16,2:16"
	bar_continue.screen_loc = "4:[storage_cap_width+(storage_width-storage_cap_width*2)/2+2],2:16"
	bar_end.screen_loc = "4:[19+storage_width-storage_cap_width],2:16"

	var/startpoint = 0
	var/endpoint = 1
	for(var/obj/item/I as anything in shown)
		startpoint = endpoint + 1
		endpoint += storage_width * I.get_storage_cost() / max_space

		var/matrix/M_start = matrix()
		var/matrix/M_continue = matrix()
		var/matrix/M_end = matrix()
		M_start.Translate(startpoint, 0)
		M_continue.Scale((endpoint - startpoint - stored_cap_width * 2) / 32, 1)
		M_continue.Translate(startpoint + stored_cap_width + (endpoint - startpoint - stored_cap_width * 2) / 2 - 16, 0)
		M_end.Translate(endpoint - stored_cap_width, 0)
		// The catcher hangs off bar_start through vis_contents, so its screen_loc is ignored and it would sit on the first segment
		// (the topmost catcher took every click there): stretch it over its own segment, and undo that on the bar images it draws.
		var/matrix/M_catch = matrix()
		M_catch.Scale(max(1, endpoint - startpoint) / 32, 1)
		M_catch.Translate((startpoint + endpoint) / 2 - 16, 0)
		var/matrix/M_undo = matrix(M_catch)
		M_undo.Invert()
		stored_start.transform = M_start * M_undo
		stored_continue.transform = M_continue * M_undo
		stored_end.transform = M_end * M_undo

		I.screen_loc = "4:[round((startpoint+endpoint)/2)],2:16"
		I.maptext = ""
		I.hud_layerise()
		var/atom/movable/storage_slot/SS = add_catcher(I)
		// The three bar images are shared and mutated per item, so each slot keeps a snapshot of how they look for it now.
		SS.set_bars(list(new /mutable_appearance(stored_start), new /mutable_appearance(stored_continue), new /mutable_appearance(stored_end)))
		SS.set_segment(M_catch)
		draw_now(SS) // its box segments are on it before the client sees the layout
		log_world("storage_hud: [storage] bar slot for [I] spans [startpoint]..[endpoint] px from the bar start")
		vis_add(bar_start, SS)

	closer.screen_loc = "4:[storage_width+19],2:16"

/// HUD order for `items` (a fresh list, safe to sort). Default: insertion order.
/obj/item/storage/proc/hud_order(list/items)
	return items

/// With display_contents_with_number: what groups items into one icon.
/obj/item/storage/proc/hud_group_key(obj/item/I)
	return I.type

/// With display_contents_with_number: how much one item adds to its group's number.
/obj/item/storage/proc/hud_group_amount(obj/item/I)
	return 1

/// Click catcher behind each stored item, so clicks on its backdrop reach the item.
/atom/movable/storage_slot
	name = "stored - "
	icon = 'icons/effects/effects.dmi'
	icon_state = "nothing"
	plane = PLANE_PLAYER_HUD_ITEMS
	layer = 0.1
	alpha = 200
	/// Relation view: the stored item this catcher stands for.
	var/obj/item/held_item

CAPABILITIES(/atom/movable/storage_slot)
	param(nameof(held_item), pos = 1, apply = PROC_REF(name_for))
	click_on(PROC_REF(slot_click))
	ref_one(nameof(held_item), /obj/item)

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm). The slot is named for the item it holds.
/atom/movable/storage_slot/proc/name_for(obj/item/item)
	ASSERT(item)
	name += item.name

/// The backdrop bar images (start, middle, end) behind the stored item, as they looked when the slot was laid out.
/atom/movable/storage_slot/var/list/bars

/// Where the catcher sits along the bar: stretched and moved over the item's segment, so a click on the segment reaches this item and not the catcher of another.
/atom/movable/storage_slot/var/matrix/segment

/atom/movable/storage_slot/draw(datum/look/look)
	..()
	if(segment)
		look.set_transform(segment)
	for(var/bar in bars)
		look.overlay(bar)

/// The native Click's actor, handed over by the engine (click_on()): clicking a slot is clicking the stored item, through the clicker's input inbox.
/atom/movable/storage_slot/proc/slot_click(datum/act/input/A)
	var/obj/item/I = held_item
	if(!I)
		log_input("Input: [key_name(A.actor)] clicked a storage slot ([src]) that holds nothing: refused.")
		return TRUE
	// The click's own params go on with it: a shift click on a stored item is an examine, an alt click its alternate, not a plain use.
	if(GLOB.fab_trace)
		log_input("Input: [key_name(A.actor)] clicked the storage slot of [I] ([I.type]) in [I.loc] with params '[A.params]'.")
	input_submit(new /datum/input_event/click(A.actor, slot_click_target(A.actor, I), null, null, A.params))
	return TRUE

/// What a click on this slot lands on: with another item in hand, the bag (the hand's item goes into it); with an empty hand, the stored item.
/atom/movable/storage_slot/proc/slot_click_target(mob/actor, obj/item/stored)
	var/obj/item/in_hand = actor?.get_active_hand()
	if(in_hand && in_hand != stored && istype(stored.loc, /obj/item/storage))
		return stored.loc
	return stored

// ---- Sizes ----

//Returns the storage depth of an atom. This is the number of storage items the atom is contained in before reaching toplevel (the area).
//Returns -1 if the atom was not found on container.
/atom/proc/storage_depth(atom/container)
	var/depth = 0
	var/atom/cur_atom = src

	while (cur_atom && !(is_in_holder(cur_atom, container)))
		if (isarea(cur_atom))
			return INFINITY
		if (istype(cur_atom.loc, /obj/item/storage))
			depth++
		cur_atom = cur_atom.loc

	if (!cur_atom)
		return INFINITY	//inside something with a null loc.

	return depth

//Like storage depth, but returns the depth to the nearest turf
//Returns -1 if no top level turf (a loc was null somewhere, or a non-turf atom's loc was an area somehow).
/atom/proc/storage_depth_turf()
	var/depth = 0
	var/atom/cur_atom = src

	while (cur_atom && !isturf(cur_atom))
		if (isarea(cur_atom))
			return INFINITY
		if (istype(cur_atom.loc, /obj/item/storage))
			depth++
		cur_atom = cur_atom.loc

	if (!cur_atom)
		return INFINITY	//inside something with a null loc.

	return depth

// See inventory_sizes.dm for the defines.
/obj/item/proc/get_storage_cost()
	if (item_rules_of(src).storage_cost)
		return item_rules_of(src).storage_cost
	else
		switch(w_class)
			if(ITEMSIZE_TINY)
				return ITEMSIZE_COST_TINY
			if(ITEMSIZE_SMALL)
				return ITEMSIZE_COST_SMALL
			if(ITEMSIZE_NORMAL)
				return ITEMSIZE_COST_NORMAL
			if(ITEMSIZE_LARGE)
				return ITEMSIZE_COST_LARGE
			if(ITEMSIZE_HUGE)
				return ITEMSIZE_COST_HUGE
			else
				return ITEMSIZE_COST_NO_CONTAINER

/obj/item/storage/proc/make_exact_fit()
	// Runs at Initialize for fitted kits: read contents, don't make a ledger.
	var/list/items = list()
	for(var/obj/item/I in contents)
		items += I
	set_storage_slots(length(items))

	var/list/types = list()
	var/max_size = 0
	set_max_storage_space(0)
	for(var/obj/item/I as anything in items)
		types |= I.type
		max_size = max(I.w_class, max_size)
		set_max_storage_space(max_storage_space + (I.get_storage_cost()))
	restrict_hold(types, max_size)

/// Narrows what this one storage takes: `types` replaces the types it accepts, `max_size` the largest w_class (null keeps what the type says).
/obj/item/storage/restrict_hold(list/types, max_size)
	storage_restrict(src, types, max_size)

/*
 * Trinket Box - READDING SOON
 */
/obj/item/storage/trinketbox
	name = "trinket box"
	desc = "A box that can hold small trinkets, such as a ring."
	icon = 'icons/obj/items.dmi'
	icon_state = "trinketbox"
	var/open = 0
	storage_slots = 1
	var/open_state
	var/closed_state
	special_handling = TRUE


CAPABILITIES(/obj/item/storage/trinketbox)
	configure(storage(accepts = list(
		/obj/item/clothing/accessory/ring,
		/obj/item/coin,
		/obj/item/clothing/accessory/medal), max_size = ITEMSIZE_SMALL))
	
	op("lid", in_hand(), label("Open"), then(PROC_REF(flip_lid)))

/obj/item/storage/trinketbox/draw(datum/look/look)
	. = ..()
	if(open)
		look.state(open_state || "[initial(icon_state)]_open")
		var/list/held = held_things()
		if(length(held) >= 1)
			var/contained_image = null
			if(istype(held[1], /obj/item/clothing/accessory/ring))
				contained_image = "ring_trinket"
			else if(istype(held[1], /obj/item/coin))
				contained_image = "coin_trinket"
			else if(istype(held[1], /obj/item/clothing/accessory/medal))
				contained_image = "medal_trinket"
			look.overlay(contained_image)
	else
		look.state(closed_state || initial(icon_state))


/// Used in hand: the lid flips.
/obj/item/storage/trinketbox/proc/flip_lid(datum/act/op/A)
	set_open(!open)
	return OP_OK

/obj/item/storage/trinketbox/examine(mob/user)
	. = ..()
	if(!open)
		return
	FOR_REAL_CONTENTS(var/atom/movable/display_item as anything, src)
		. += span_notice("\The [src] contains \the [display_item]!")
		return
