// The input of an open cell grid window (code/library/containers/cell_grid.dm, doc/rewrite/proposals/cell_inventory.md): what a click or a drag on a
// cell or on a thing in it does, and the placement preview that follows the mouse. Through the kernel input path only (click_on(), drag_onto(),
// drag_over(), hover()); a click goes on to the thing or the holder as a click event of its own, so reach, ops and logging apply as for any click.

CAPABILITIES_PART(/atom/movable/screen/grid_cell, grid_cell_input)
	click_on(PROC_REF(cell_clicked))
	hover(PROC_REF(cell_hovered))

CAPABILITIES_PART(/atom/movable/screen/grid_piece, grid_piece_input)
	click_on(PROC_REF(piece_clicked))
	// A double click on a piece is its thing's (an item with a double click of its own), and the piece's click is held for it only when the thing tells one apart.
	double_click_on(PROC_REF(piece_double_clicked), via = PROC_REF(piece_thing_for))
	drag_over(PROC_REF(piece_dragging))
	drag_onto(PROC_REF(piece_dropped))

/// A plain right click on a container (a storage item, a machine with a grid) toggles its grid: the person's own, in the world, worn or in hand. A ghost or
/// other non-living actor's right click goes on to its right-click binding (nothing by default). A right click on a cell of an open grid (turning what is
/// held) is not on the container, so it never reaches this.
/atom/movable/input_right_click(mob/user, params as text)
	if(!isliving(user) || !cell_grid_of(src))
		return FALSE
	return toggle_cell_grid(user)

/// Use the normal door op first so locks, welding, animation and reach still apply.
/obj/structure/closet/input_right_click(mob/user, params as text)
	if(isliving(user) && !opened && keeps_grid_items())
		if(!cell_grid_reachable(src, user))
			return TRUE
		if((istype(src, /obj/structure/closet/secure_closet) || istype(src, /obj/structure/closet/crate/secure)) && lock_locked(src))
			perform_op(user, src, "lock.toggle_worn", null, ORIGIN_MENU)
			if(lock_locked(src))
				return TRUE
		perform_op(user, src, "door", null, ORIGIN_MENU)
		if(!opened)
			return TRUE
	return ..()

/// Opens `user`'s window onto this holder's grid, or closes it when it is open (cell_grid.open: the same gates and reach as the Inspect tab's "Look inside").
/// TRUE when the right click was taken.
/atom/movable/proc/toggle_cell_grid(mob/user) as num
	if(cell_grid_close_if_open(src, user))
		log_input("Input: [key_name(user)] right-clicked [src] ([type]) while looking into it: closed.")
		return TRUE
	var/datum/op_result/result = perform_op(user, src, "cell_grid.open", null, ORIGIN_MENU)
	var/opened = result && result.outcome != ACT_REFUSED
	log_input("Input: [key_name(user)] right-clicked [src] ([type]): [opened ? "opened" : "not opened ([reason_text(result?.reason) || "no outcome"])"].")
	return TRUE

/// R while a grid piece is dragged turns it (the throw mode key's own use otherwise: /client/Southwest()); so does a right click while the left
/// button drags (cell_grid_drag_mouse(), from the living mob's mouse hook). With a thing in hand, a right click on the grid or R while the mouse is
/// over it turns that thing before a left click puts it down (cell_clicked(), cell_grid_turn_held()).
// The placement preview (/datum/cell_grid_view/proc/update_preview()) follows what the viewer holds: a change of hands or of what is in them is
// seen again while the viewer has a grid open.
CAPABILITIES_PART(/mob/living, living_grid_preview)
	on_change(nameof(hand), ANY, then(PROC_REF(grid_preview_hands_changed)))
	on_change(cond_published(SLOT_OCCUPANCY_KEY), ANY, then(PROC_REF(grid_preview_hands_changed)))

/// The active hand, or what a hand holds, changed: the open grid's preview shows what is held now (or goes, when the hand emptied), and a turn the
/// viewer chose for a thing no longer in the active hand is forgotten.
/mob/living/proc/grid_preview_hands_changed(datum/act/A) as null
	for(var/datum/cell_grid_view/V as anything in mob_misc?.open_grids)
		if(V.held_turned_for && V.held_turned_for != grid_held_thing())
			V.forget_held_turn()
		V.update_preview()

/// A mob puts into a grid what is in its active hand (cell_clicked()).
/mob/grid_held_thing()
	return get_active_hand()

/// The mouse entering or leaving a cell of an open grid: the preview of what the viewer holds follows it.
/atom/movable/screen/grid_cell/proc/cell_hovered(datum/act/input/A) as num
	var/datum/cell_grid_view/V = cell_grid_view_of(master_ref, A.actor)
	if(GLOB.cell_grid_trace)
		log_world("CELL_GRID: [key_name(A.actor)]'s mouse [A.entered ? "entered" : "left"] cell [cell_x],[cell_y] of [master_ref] ([master_ref?.type])[V ? "" : ": no window of theirs"]")
	if(!V)
		return TRUE
	if(A.entered)
		V.set_hovered_cell(src)
	else if(V.hovered == src)
		V.set_hovered_cell(null)
	return TRUE

/proc/cell_grid_drag_mouse(mob/user, kind as text, params as text) as null
	switch(kind)
		if(INPUT_MOUSE_DOWN)
			var/list/mods /*: list(text = text) */ = params2list(params)
			if(mods["right"] && cell_grid_dragged_piece(user))
				cell_grid_turn_dragged(user)
		if(INPUT_MOUSE_UP)
			var/list/mods /*: list(text = text) */ = params2list(params)
			if(!mods["right"])
				cell_grid_drag_ended(user)

/atom/movable/screen/grid_cell/proc/cell_clicked(datum/act/input/A) as num
	var/mob/user = A.actor
	var/atom/holder = master_ref
	if(!user || !holder || QDELETED(holder))
		return TRUE
	var/obj/item/held = user.get_active_hand()
	var/datum/cell_grid_view/V = cell_grid_view_of(holder, user)
	var/list/mods /*: list(text = text) */ = params2list(A.params)
	if(held && held != holder)
		// A right click turns what is held before it goes down (the preview shows the turned footprint); only a left click puts it in.
		if(mods["right"])
			log_input("Input: [key_name(user)] right-clicked cell [cell_x],[cell_y] of [holder] ([holder.type]) holding [held] ([held.type]): turning it, not putting it in")
			V?.turn_held()
			return TRUE
		var/rot = V?.held_rotation()
		log_input("Input: [key_name(user)] clicked cell [cell_x],[cell_y] of [holder] ([holder.type]) holding [held] ([held.type]), to lie [rot ? "across" : "upright"] (params [A.params])")
		if(cell_grid_place(holder, held, cell_x, cell_y, user, rot))
			V?.forget_held_turn()
		return TRUE
	var/datum/capability/lib/cell_grid/C = cell_grid_of(holder)
	var/list/occ = C?.occupancy(holder)
	var/gw = C?.width(holder)
	var/atom/movable/there = occ && gw ? occ[cell_x + (cell_y - 1) * gw] : null
	if(there && !istype(holder, /obj/item/storage) && !length(params2list(A.params) & list("shift", "alt", "ctrl")))
		cell_grid_take(holder, there, user) // a thing a holder keeps in a var comes out through the grid's op (its step is asked)
	else if(there)
		input_submit(new /datum/input_event/click(user, there, null, null, A.params))
		cell_grid_refresh(holder)
	return TRUE

/atom/movable/screen/grid_piece/proc/piece_clicked(datum/act/input/A) as num
	var/mob/user = A.actor
	var/atom/holder = master_ref
	if(!thing || !user)
		return TRUE
	var/atom/target = click_target(user)
	var/list/mods /*: list(text = text) */ = params2list(A.params)
	// A right click over the grid with a thing in hand turns that thing before it goes down, as on a free cell: it never puts it in.
	if(target == holder && mods["right"])
		log_input("Input: [key_name(user)] right-clicked [thing] ([thing.type]) in the grid of [holder] holding something: turning what is held, not putting it in")
		cell_grid_view_of(holder, user)?.turn_held()
		return TRUE
	// A right click on a container shown in the grid (a box in a bag) toggles its own grid, as on the box anywhere else (a thing in hand turns first, above).
	if(mods["right"] && !mods["shift"] && !mods["ctrl"] && !mods["alt"] && !mods["middle"] && cell_grid_of(thing) && isliving(user))
		return thing.toggle_cell_grid(user)
	// An empty hand on a thing a holder keeps in a var (a device's cell, a machine's beaker) takes it out through the grid's own op, so the
	// holder's step (an open panel, a screwdriver) is asked; a storage item's thing is clicked as ever (it is picked up).
	if(target == thing && !istype(holder, /obj/item/storage) && !mods["shift"] && !mods["alt"] && !mods["ctrl"])
		log_input("Input: [key_name(user)] clicked [thing] ([thing.type]) in the grid of [holder]: taking it out")
		cell_grid_take(holder, thing, user)
		return TRUE
	log_input("Input: [key_name(user)] clicked [thing] ([thing.type]) in the grid of [holder]: the click goes to [target]")
	input_submit(new /datum/input_event/click(user, target, null, null, A.params))
	cell_grid_refresh(holder)
	return TRUE

/// The thing this piece shows (what a double click on the piece stands for).
/atom/movable/screen/grid_piece/proc/piece_thing_for(mob/user) as /atom/movable
	return thing

/// A double click on a piece is the double click of its thing: the thing's own double_click_on() entry answers.
/atom/movable/screen/grid_piece/proc/piece_double_clicked(datum/act/input/A) as num|text
	var/atom/movable/shown_thing = thing
	var/atom/holder = master_ref
	if(!shown_thing || !A.actor)
		return INPUT_FALLTHROUGH
	// Opening the thing's own grid closes this one (and this piece with it): only the locals are read after.
	var/took = input_dispatch(shown_thing, A.actor, INPUT_DOUBLE_CLICK, A.params, null, FALSE, A.native)
	log_input("Input: [key_name(A.actor)] double-clicked [shown_thing] ([shown_thing.type]) in the grid of [holder]: [took ? "taken by its entry" : "not taken"]")
	return took ? TRUE : INPUT_FALLTHROUGH

/// What a click on this piece lands on: with another thing in hand, the holder (the thing in hand goes in, at the first free cell); else this thing.
/atom/movable/screen/grid_piece/proc/click_target(mob/user) as /datum
	var/obj/item/held = user?.get_active_hand()
	return (held && held != thing && held != master_ref) ? master_ref : thing

/// Each step of a drag of this piece: it is the one its dragger is dragging now (so R or a right click turns it), and the preview shows where it would
/// go on the cell of this grid it is over (none over anything else).
/atom/movable/screen/grid_piece/proc/piece_dragging(datum/act/input/A) as null
	if(!A.actor)
		return
	var/datum/cell_grid_view/V = cell_grid_view_of(master_ref, A.actor)
	if(dragged_by != A.actor)
		rel_set(src, nameof(dragged_by), A.actor)
		V?.update_preview()
	var/atom/movable/screen/grid_cell/cell = A.over
	V?.set_hovered_cell((istype(cell) && cell.master_ref == master_ref) ? cell : null)

/// Dropped onto a cell (of this grid or another open one): moved there, turned if it was turned while dragged. Dropped anywhere else: the drop is the
/// thing's own.
/atom/movable/screen/grid_piece/proc/piece_dropped(datum/act/input/A) as num
	var/mob/user = A.actor
	var/turned = drag_turned ? !CELL_ROT(laid_cell) : null
	rel_clear(src, nameof(dragged_by))
	set_drag_turned(FALSE)
	cell_grid_view_of(master_ref, user)?.set_hovered_cell(null) // the drag ended: its preview goes
	if(!thing || !user)
		return TRUE
	var/atom/over_target = A.over
	if(istype(over_target, /atom/movable/screen/grid_cell))
		var/atom/movable/screen/grid_cell/cell = over_target
		cell_grid_place(cell.master_ref, thing, cell.cell_x, cell.cell_y, user, turned)
		return TRUE
	var/atom/movable/screen/grid_piece/other = A.over
	if(istype(other))
		if(other.master_ref != master_ref)
			var/atom/into = other.master_ref
			var/datum/capability/lib/cell_grid/C = cell_grid_of(into)
			var/spot = C?.first_free(into, thing, C.occupancy(into))
			if(spot)
				cell_grid_place(into, thing, CELL_X(spot), CELL_Y(spot), user, turned)
		return TRUE
	var/list/native /*: list(text = /atom|text) */ = A.native || list()
	input_submit(new /datum/input_event/drag(user, thing, A.over, list(native["src_location"], native["over_location"], native["src_control"], native["over_control"], A.params)))
	return TRUE

/// The piece `user` is dragging in the grid it has open, or null.
/proc/cell_grid_dragged_piece(mob/user) as /atom/movable/screen/grid_piece
	for(var/datum/cell_grid_view/V as anything in user?.mob_misc?.open_grids)
		for(var/atom/movable/screen/grid_piece/P as anything in V.pieces)
			if(P.dragged_by == user)
				return P
	return null

/// Turns the thing `user` is dragging (R, or a right click, while the drag is in progress): it is drawn turned and dropped turned. TRUE when there was one.
/proc/cell_grid_turn_dragged(mob/user) as num
	var/atom/movable/screen/grid_piece/P = cell_grid_dragged_piece(user)
	if(!P?.thing)
		return FALSE
	P.set_drag_turned(!P.drag_turned)
	var/rotated = CELL_ROT(P.laid_cell) ? !P.drag_turned : P.drag_turned
	var/list/fp /*: list(num) */ = cell_footprint(P.thing)
	P.show_thing(P.thing, rotated, rotated ? fp[2] : fp[1], rotated ? fp[1] : fp[2])
	cell_grid_view_of(P.master_ref, user)?.update_preview()
	log_input("Input: [key_name(user)] turned [P.thing] ([P.thing.type]) while dragging it: it will lie [rotated ? "across" : "upright"]")
	return TRUE

/// R with a thing in hand while the mouse is over a cell of the grid `user` has open: the thing is turned before it goes down (as a right click on the
/// cell turns it). TRUE when it turned; FALSE leaves R to its own use.
/proc/cell_grid_turn_held(mob/user) as num
	for(var/datum/cell_grid_view/V as anything in user?.mob_misc?.open_grids)
		if(V.hovered)
			return V.turn_held()
	return FALSE

/// The drag of `user`'s piece ended without a drop on a grid (the button was let go): the piece is drawn as it lies again.
/proc/cell_grid_drag_ended(mob/user) as null
	var/atom/movable/screen/grid_piece/P = cell_grid_dragged_piece(user)
	if(!P)
		return
	rel_clear(P, nameof(P.dragged_by))
	cell_grid_view_of(P.master_ref, user)?.set_hovered_cell(null) // the drag ended: its preview goes
	if(P.drag_turned && P.thing)
		P.set_drag_turned(FALSE)
		var/list/ext = cell_extent(P.thing, P.laid_cell)
		P.show_thing(P.thing, CELL_ROT(P.laid_cell), ext[1], ext[2])
