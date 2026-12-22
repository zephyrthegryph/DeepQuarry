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
// Room is the cell grid's (cell_grid(), code/library/containers/cell_grid.dm, doc/rewrite/proposals/cell_inventory.md): grid_w x grid_h cells,
// each item a rectangle of cells at a placement it carries; an item that has no free rectangle is refused. What a storage takes is declared with
// its capability: configure(storage(accepts = list(types), refuses = list(types), max_size = ITEMSIZE_X)) in the type's CAPABILITIES list;
// restrict_hold() narrows one instance (an exact-fit kit).
//
// The window (/datum/cell_grid_view) is made for each viewer who opens the storage and deleted when they close it, so a storage nobody is looking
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

	/// Columns of its cell grid (an item takes cell_footprint() cells: tiny and small 1x1, normal 1x2, large 2x2, huge 2x3).
	var/grid_w = 2 as num
	/// Rows of its cell grid.
	var/grid_h = 2 as num
	var/use_to_pickup as num|null	//Set this to make it possible to use this item in an inverse way, so you can have the item in your hand and click items on the floor to pick them up.
	var/allow_quick_empty as num|null	//Set this variable to allow the object to have the 'empty' verb, which dumps all the contents on the floor.
	var/allow_quick_gather as num|null	//Set this variable to allow the object to have the 'toggle mode' verb, which quickly collects all items from a tile.
	var/collection_mode = 1 as num  //0 = pick one at a time, 1 = pick all on tile
	var/use_sound = SFX_RUSTLE as text|null	//sound played when used. null for no sound.
	var/list/starts_with /* Things to spawn on the box on spawn */ //: list(path /datum/gear)
	/// Only the map closet job sets this on private shells. The job finishes them inside out.
	var/defer_stock = FALSE as num
	var/empty as num|null //Mapper override to spawn an empty version of a container that usually has stuff
	/// If you can use this storage while in a pocket
	var/pocketable = FALSE as num
	/// Used for attack_self chain
	var/special_handling = FALSE as num

CAPABILITIES(/obj/item/storage)
	param(nameof(defer_stock))
	configure(obj_rules(show_messages = 1))
	storage(
		max_size = ITEMSIZE_SMALL,
		empties = nameof(/obj/item/storage::allow_quick_empty),
		gather_toggle = nameof(/obj/item/storage::allow_quick_gather),
		special = nameof(/obj/item/storage::special_handling),
		pocketable = nameof(/obj/item/storage::pocketable),
		quiet = list(/obj/item/hand_labeler))
	op("feed_replacer", item(/obj/item/lightreplacer), when_proc(PROC_REF(has_bulbs_for)), label("Refill the light replacer"),
		then(PROC_REF(feed_replacer)))
	cell_grid(w = nameof(/obj/item/storage::grid_w), h = nameof(/obj/item/storage::grid_h), slot = CONTAINER_SLOT_STORAGE, opens = FALSE)
	drag_onto(PROC_REF(mousedrop_input))
	// A single click of an empty hand on a carried storage is "hold" (it stays where it is); a right click opens it (toggle_cell_grid()).
	// gesture(GESTURE_CLICK): the plain click is declared here, so the own-item alt action (input_resolve_click()) does not replace it.
	op("hold", hand(), gesture(GESTURE_CLICK), when_proc(PROC_REF(clicked_carried)), then(PROC_REF(single_click_carried)))
	click_order(BIND_HAND, "hold", "storage.open")
	setup(PROC_REF(storage_start))

/// An empty hand's click on this storage while the person carries it (a click only: the menu lists "Open", not this).
/obj/item/storage/proc/clicked_carried(datum/act/op/A) as num
	return (A.origin & ORIGIN_CLICK) && isnull(A.held) && loc == A.actor

/// A single click of an empty hand on a carried storage does not open it (a right click does, toggle_cell_grid()), and the click is
/// answered here so it is not the item's pick-up either (that took a worn bag off the back, and a right click is the way to open it). A
/// storage in a pocket still comes to the hand, as it did, unless it is used from the pocket (`pocketable`).
/obj/item/storage/proc/single_click_carried(datum/act/op/A) as num
	var/mob/living/carbon/human/H = A.actor
	if(istype(H) && !pocketable && !H.get_active_hand() && (H.get_equipped_item(SLOT_ID_POCKET_L) == src || H.get_equipped_item(SLOT_ID_POCKET_R) == src))
		H.put_in_hands(src)
		log_input("Input: [key_name(H)] clicked [src] ([type]) in a pocket: it comes to the hand (a right click opens it).")
		return OP_OK
	log_input("Input: [key_name(A.actor)] clicked the carried [src] ([type]) once: not opened (a right click opens it).")
	return OP_OK

/// A right click closes a storage the person is looking into, and opens one the person carries or can reach, whatever is in the active hand, and
/// does nothing else (a single click puts a held item in at once). A carried storage runs the capability's
/// "open" op with an empty hand (a pocketed one comes to the hand, a locked case's show_to() decides), else its window opens directly
/// (toggle_window()); one on the floor or in another holder runs its "toggle_open" op, which opens it for a person in reach. A refusal is logged and
/// still takes the click.
/obj/item/storage/toggle_cell_grid(mob/user)
	if(!user)
		return FALSE
	// A toggle, like every grid's "open": the right click on a storage whose grid is open for this person closes it, carried or not.
	if(cell_grid_close_if_open(src, user))
		log_input("Input: [key_name(user)] right-clicked [src] ([type]) while looking into it: closed.")
		return TRUE
	var/obj/item/held = user.get_active_hand()
	var/carried = loc == user
	var/opened = FALSE
	var/why
	if(carried)
		var/datum/op_result/result = perform_op(user, src, "storage.open", null, ORIGIN_CLICK)
		opened = result && result.outcome != ACT_REFUSED
		why = reason_text(result?.reason)
		if(!opened)
			// The "open" op (and "toggle_open") answer "not available" for a storage in the other hand while the active hand holds something
			// (cell_grid_right_click_with_held_item); a storage the person carries needs no reach, so its window opens as the alt-click's
			// toggle_window() opens it (show_to() still decides).
			log_input("Input: [key_name(user)] right-clicked the carried [src] ([type]): its \"open\" op was refused ([why || "no outcome"]), opening its window directly.")
			opened = toggle_window(user)
	else
		// On the floor or in another holder: the "toggle_open" op opens it for a person in reach.
		var/datum/op_result/result = perform_op(user, src, "storage.toggle_open", null, ORIGIN_MENU)
		opened = result && result.outcome != ACT_REFUSED
		why = reason_text(result?.reason)
	log_input("Input: [key_name(user)] right-clicked [carried ? "the carried " : ""][src] ([type]) at [loc] holding [held ? "[held] ([held.type])" : "nothing"]: [opened ? "opened" : "not opened ([why || "no outcome"])"].")
	return TRUE

/// A held light replacer that has room takes the good bulbs out of a storage.
/obj/item/storage/proc/has_bulbs_for(datum/act/op/A) as num
	return holds_good_bulb() && A.actor.lets_go_of_held()

/// Whether it holds a bulb or tube that still works.
/obj/item/storage/proc/holds_good_bulb() as num
	for(var/obj/item/light/L in slot_contents(CONTAINER_SLOT_STORAGE))
		if(L.status == 0)
			return TRUE
	return FALSE

READS_AS(/obj/item/storage/proc/holds_good_bulb, STORAGE_CONTENTS_KEY)

/// How many things it holds, declared or real: what a look that shows the fill reads. It is published as STORAGE_CONTENTS_KEY when a move changes it.
/obj/item/storage/proc/held_count() as num
	return storage_total(src)

READS_AS(/obj/item/storage/proc/held_count, STORAGE_CONTENTS_KEY)

/// What it holds, a copy in the order the window shows it (the things themselves, so a look can read them). Published as held_count() is.
/obj/item/storage/proc/held_things() as /list /*returns: list(/atom/movable)*/
	return slot_contents(CONTAINER_SLOT_STORAGE)

READS_AS(/obj/item/storage/proc/held_things, STORAGE_CONTENTS_KEY)

/obj/item/storage/proc/feed_replacer(datum/act/op/A) as num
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
/obj/item/proc/storage_balks(obj/item/storage/S, mob/user) as num
	return FALSE

// ---- Lifecycle ----

/// Once the storage is made: its starting contents are made (or dropped), and its grid grows to fit what it holds.
/obj/item/storage/proc/storage_start() as null
	if(LAZYLEN(starts_with) && !empty)
		if(defer_stock)
			// Subclasses with a later setup may inspect or decorate their
			// starting contents. Preserve that synchronous contract.
			var/list/hooks /*: list(list(text|path|/datum|num)) */ = lifeform_plan_of(src).setup_rows_plain
			if(length(hooks) && hooks[length(hooks)][1] == PROC_REF(storage_start))
				return
		// starts_with values are list(count, variant). See code/datums/variants/spawn_with_variant.dm.
		BOOT_PHASE_BEGIN(bp_declare)
		create_spawn_contents(starts_with)
		// Reconcile the initial batch while the spawn list identifies it.
		// All entries and insertion notices still go through the ledger.
		// calibrate_size() below sizes and settles the complete grid.
		adopt_starting_stock()
		BOOT_PHASE_END(bp_declare, "storage_start: create_spawn_contents", src)
	else
		starts_with = null

	BOOT_PHASE_BEGIN(bp_calibrate)
	calibrate_size()
	BOOT_PHASE_END(bp_calibrate, "storage_start: calibrate_size", src)

/obj/item/storage/proc/adopt_starting_stock() as null
	if(cell_grid_of(src))
		ledger_probe(src)
	set_starts_with(null)


// closes on everyone looking into it and leaves its wearer.
/obj/item/storage/on_destroy(force as num)
	close_all()
	if(ismob(loc))
		var/mob/M = loc
		M.remove_from_mob(src)
	..()

/obj/item/storage/equipped(mob/user, slot as text)
	return ..()

/obj/item/storage/examine(mob/user, infix as text, suffix as text)
	return ..()

// ALLOW(sys_entry_override): virtual contents must be made real before the base emp_act recurses into contents; a reaction runs only after that recursion
/obj/item/storage/emp_act(severity as num, recursive as num)
	return ..()

/// Spawned and mapped contents may not fit the type's grid: it grows rows until they do, and every item gets its place. Runs once at
/// Initialize, over what was made inside.
/obj/item/storage/proc/calibrate_size(max_placements = 0 as num) as /list /*returns: list(/atom/movable)*/
	var/datum/capability/lib/cell_grid/G = cell_grid_of(src)
	if(!G)
		return
	ledger_probe(src) // what was made inside is adopted into the slot before the grid counts it
	var/short = G.rows_short(src)
	if(short)
		log_world("CELL_GRID: [src] ([type]) starts with more than its [grid_w]x[grid_h] grid holds: [short] row\s added")
		set_grid_h(min(CELL_GRID_MAX_H, grid_h + short))
	return G.settle(src, max_placements = max_placements)

// ---- Insertion ----

/// Why `W` can't go in right now, or null if it can. One ledger check: the
/// slot's acceptance and hold constraint, the count and space limits, and
/// whether `W` can leave where it is. `user` is the mover (may be null).
/// Text: ledger_refusal() is the boundary that turns the slot's reason (a /datum/msg, admission.md D1) into what a player reads.
/obj/item/storage/proc/insert_refusal(obj/item/W, mob/user) as text
	return ledger_refusal(W, src, CONTAINER_SLOT_STORAGE, user)

/// Tell `user` why `W` didn't go in.
/obj/item/storage/proc/refuse_insert(obj/item/W, mob/user, reason as text) as null
	if(!user || !reason || istype(W, /obj/item/hand_labeler))
		return
	to_chat(user, span_notice("\The [W] won't go in \the [src]: [reason]."))

/// Checks, then puts `W` in: out of `user`'s hands or inventory, off the floor
/// or out of another holder. Returns TRUE if it went in. Refusals are not
/// reported here (see try_insert()). `prevent_warning` skips the visible
/// message, for putting many things in at once.
/obj/item/storage/proc/insert_item(obj/item/W, mob/user, prevent_warning /*: /mob/living/carbon/human|num */ = FALSE) as num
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
			for(var/mob/M in exterior_viewers(user, null))
				if(M == user)
					to_chat(user, span_notice("You put \the [W] into [src]."))
				else if(exterior_dist(M, user) <= 1) //If someone is standing close enough, they can tell what it is...
					M.show_message(span_notice("\The [user] puts [W] into [src]."))
				else if(W.w_class >= 3) //Otherwise they can only see large or normal items from a distance...
					M.show_message(span_notice("\The [user] puts [W] into [src]."))
	return TRUE

/// A cell grid's insertion (cell_grid_place()): the storage's own, which says why when it is refused.
/obj/item/storage/grid_put_in(atom/movable/thing, mob/user)
	return isitem(thing) && try_insert(thing, user)

/// insert_item() that tells `user` why when it's refused.
/obj/item/storage/proc/try_insert(obj/item/W, mob/user, prevent_warning = FALSE as num) as num
	var/refusal = insert_refusal(W, user)
	if(refusal)
		refuse_insert(W, user, refusal)
		return FALSE
	return insert_item(W, user, prevent_warning)

/// Called before insertion completes, allowing you to delay or cancel it. Only
/// for moves with a user.
/obj/item/storage/proc/stall_insertion(obj/item/W, mob/user) as num
	return TRUE

// ---- Removal ----

/// Takes `W` out to `new_location` (null: the floor under this). Returns TRUE
/// if it came out. `user` is whoever takes it (may be null).
/obj/item/storage/proc/remove_from_storage(obj/item/W, atom/new_location, mob/user) as num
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
/obj/item/storage/proc/storage_exit(obj/item/W, atom/destination, mob/user, slot = null as text, flags = 0 as num, checked = FALSE as num) as num
	var/previous_plane = W.plane
	var/previous_layer = W.layer
	if(ismob(destination))
		W.hud_layerise()
	else
		W.reset_plane_and_layer()
	var/moved
	if(checked)
		moved = ledger_force_move(W, destination, flags, slot)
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
/obj/item/storage/proc/stall_removal(obj/item/W, mob/user) as num
	return TRUE

/// Every item in here, in the order the HUD shows them.
/obj/item/storage/proc/stored_items() as /list /*returns: list(/obj/item)*/
	. = list()
	for(var/obj/item/I in slot_contents(CONTAINER_SLOT_STORAGE))
		. += I

/// Every move in or out, however it happened: a newcomer gets its cell (the one it asked for, else the first free), a leaver gives its cell up,
/// and the open windows follow.
/obj/item/storage/on_slot_changed(slot_id as text, atom/movable/thing, inserted as num)
	PUBLISH_CHANGE(src, STORAGE_CONTENTS_KEY)
	// A kit can contain several nested holders. Avoid repacking each
	// growing prefix before storage_start() has sized this holder. Actual
	// moves and later adoptions still update an open grid immediately.
	if(inserted && GLOB.ledger_adopting && LAZYLEN(starts_with))
		return
	if(!inserted && STATE_REF(thing, movable_misc, grid_holder) == src)
		cell_place_set(thing, null, null)
	var/datum/capability/lib/cell_grid/G = cell_grid_of(src)
	if(G && inserted)
		G.settle(src)
	cell_grid_refresh(src)

// ---- Gather and empty ----

/obj/item/storage/proc/gather_all(turf/T, mob/user) as null
	var/list/rejections /*: list(path) */ = list()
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
/obj/item/storage/proc/toggle_gathering(mob/user) as null
	collection_mode = !collection_mode
	switch (collection_mode)
		if(1)
			to_chat(user, "[src] now picks up all items on a tile at once.")
		if(0)
			to_chat(user, "[src] now picks up one item at a time.")

/// Quick-empty onto the floor, if `user` can.
/obj/item/storage/proc/try_quick_empty(mob/user) as num
	return user.empty_storage(src)

/// An actor with the physical dumping transaction still needs a clear, nearby floor.
/obj/item/storage/proc/finish_quick_empty(mob/user) as num
	if(user.incapacitated() || !Adjacent(user) || isbelly(user.loc))
		return FALSE
	drop_contents(user)
	return TRUE

/// Everything out onto the floor under this.
/obj/item/storage/proc/drop_contents(mob/user) as null
	if(user)
		hide_from(user)
	var/turf/T = get_turf(src)
	for(var/obj/item/I as anything in stored_items())
		remove_from_storage(I, T, user)

//Useful for spilling the contents of containers all over the floor
/obj/item/storage/proc/spill(dist = 2 as num, turf/T = null) as null
	if (!istype(T))//If its not on the floor this might cause issues
		T = get_turf(src)
	for(var/obj/item/I as anything in stored_items())
		remove_from_storage(I, T)
		I.tumble(2)

/obj/item/storage/proc/return_inv() as /list /*returns: list(/atom/movable)*/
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
/obj/item/storage/proc/mousedrop_input(datum/act/input/A) as text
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
/obj/item/storage/proc/toggle_window(mob/user) as num
	if(cell_grid_view_of(src, user))
		close(user)
		return TRUE
	if(!isliving(user) || !cell_grid_reachable(src, user))
		return FALSE
	open(user)
	return TRUE

/// Picking the storage up: whoever was looking inside stops.
/obj/item/storage/pickup(mob/user)
	for(var/mob/M in exterior_range(1))
		if (cell_grid_view_of(src, M))
			close(M)
	return ..()

/**
 * Collect `target` with this bag when it is in pickup mode: its whole tile in
 * collection mode, else just it. TRUE when the bag is a pickup bag (it acted).
 */
/obj/item/storage/proc/try_collect(obj/item/target, mob/user) as num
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

/obj/item/storage/proc/handle_item_insertion(obj/item/W, prevent_warning /*: /mob/living/carbon/human|num */ = FALSE) as num
	return insert_item(W, ismob(W?.loc) ? W.loc : null, prevent_warning)

// ---- Opening and the HUD ----

/obj/item/storage/proc/open(mob/user) as null
	if (use_sound)
		var/obj/belly/B = user.loc
		if(isliving(user) && (!isbelly(B) || !(B.mode_flags & DM_FLAG_MUFFLEITEMS)))
			playsound(src, src.use_sound, 50, 0, -5)
	show_to(user)

/obj/item/storage/proc/close(mob/user) as null
	cell_grid_close(src, user)

/obj/item/storage/proc/close_all() as num
	for(var/mob/M as anything in cell_grid_viewers(src))
		close(M)
		. = 1

/// Who is looking into it now: a viewer that has gone (no client, or looking at something else) is closed out.
/obj/item/storage/proc/can_see_contents() as /list /*returns: list(/mob)*/
	var/list/cansee /*: list(/mob) */ = list()
	for(var/mob/M as anything in cell_grid_viewers(src))
		if(cell_grid_view_of(src, M) && M.client)
			cansee |= M
		else
			cell_grid_close(src, M)
	return cansee

/// Shows the grid to `user` (a hidden thing inside may spring first: on_found()). A viewer without a client is tracked the same way
/// (can_see_contents() drops it).
/obj/item/storage/proc/show_to(mob/user) as null
	if(!cell_grid_reachable(src, user))
		return
	if(!cell_grid_view_of(src, user))
		for(var/obj/item/I as anything in stored_items())
			if(I.on_found(user))
				return
	cell_grid_show(src, user)

/// Takes the grid off `user`'s screen.
/obj/item/storage/proc/hide_from(mob/user) as null
	cell_grid_close(src, user)

// ---- Sizes ----

//Returns the storage depth of an atom. This is the number of storage items the atom is contained in before reaching toplevel (the area).
//Returns -1 if the atom was not found on container.
/atom/proc/storage_depth(atom/container) as num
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
/atom/proc/storage_depth_turf() as num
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
/obj/item/proc/get_storage_cost() as num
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

/// A fitted kit: its grid is cut to what it starts with (one row of their footprints side by side, wrapped at the widest grid), and it takes only those
/// types, no bigger than the biggest. Runs at Initialize, over what was made inside.
/obj/item/storage/proc/make_exact_fit() as null
	var/list/items /*: list(/obj/item) */ = list()
	for(var/obj/item/I in contents)
		items += I
	var/list/types /*: list(path) */ = list()
	var/max_size = 0
	var/width = 0
	var/tallest = 1
	for(var/obj/item/I as anything in items)
		types |= I.type
		max_size = max(I.w_class, max_size)
		var/list/fp /*: list(num) */ = cell_footprint(I)
		width += fp[1]
		tallest = max(tallest, fp[2])
	var/rows = max(1, CEILING(width / CELL_GRID_MAX_W, 1))
	set_grid_w(clamp(width, 1, CELL_GRID_MAX_W))
	set_grid_h(min(CELL_GRID_MAX_H, rows * tallest))
	log_world("CELL_GRID: [src] ([type]) fits its [length(items)] starting item\s exactly: [grid_w]x[grid_h]")
	restrict_hold(types, max_size)
	cell_grid_of(src)?.settle(src)

/// Sizes the grid for `count` things of up to w_class `biggest` side by side (an accessory's pockets, a fitted case).
/obj/item/storage/proc/size_grid_for(count as num, biggest = ITEMSIZE_SMALL as num) as null
	var/list/size /*: list(num) */ = cell_grid_size_for(count, biggest)
	set_grid_w(num_or_null(size[1]))
	set_grid_h(num_or_null(size[2]))
	cell_grid_refresh(src)

/// Narrows what this one storage takes: `types` replaces the types it accepts, `max_size` the largest w_class (null keeps what the type says).
/obj/item/storage/restrict_hold(list/types /*: list(path) */, max_size as num)
	storage_restrict(src, types, max_size)

/*
 * Trinket Box - READDING SOON
 */
/obj/item/storage/trinketbox
	name = "trinket box"
	desc = "A box that can hold small trinkets, such as a ring."
	icon = 'icons/obj/items.dmi'
	icon_state = "trinketbox"
	var/open = 0 as num
	grid_w = 1
	grid_h = 1
	var/open_state //: text|null
	var/closed_state //: text|null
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
/obj/item/storage/trinketbox/proc/flip_lid(datum/act/op/A) as num
	set_open(!open)
	return OP_OK

/obj/item/storage/trinketbox/examine(mob/user)
	. = ..()
	if(!open)
		return
	FOR_REAL_CONTENTS(var/atom/movable/display_item as anything, src)
		. += span_notice("\The [src] contains \the [display_item]!")
		return
