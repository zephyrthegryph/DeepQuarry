// The input of an open cell grid window (code/library/containers/cell_grid.dm, doc/rewrite/proposals/cell_inventory.md): what a click or a drag on a
// cell or on a thing in it does, and the placement preview that follows the mouse. Through the kernel input path only (click_on(), drag_onto(),
// drag_over(), hover()); a click goes on to the thing or the holder as a click event of its own, so reach, ops and logging apply as for any click.

CAPABILITIES_PART(/atom/movable/screen/grid_cell, grid_cell_input)
	click_on(PROC_REF(cell_clicked))
	hover(PROC_REF(cell_hovered))

CAPABILITIES_PART(/atom/movable/screen/grid_piece, grid_piece_input)
	click_on(PROC_REF(piece_clicked))
	drag_over(PROC_REF(piece_dragging))
	drag_onto(PROC_REF(piece_dropped))

/// R while a grid piece is dragged turns it (the throw mode key's own use otherwise: /client/Southwest()); so does a right click while the left
/// button drags (cell_grid_drag_mouse(), from the living mob's mouse hook).
// The placement preview (/datum/cell_grid_view/proc/update_preview()) follows what the viewer holds: a change of hands or of what is in them is
// seen again while the viewer has a grid open.
CAPABILITIES_PART(/mob/living, living_grid_preview)
	on_change(nameof(hand), ANY, then(PROC_REF(grid_preview_hands_changed)))
	on_change(cond_published(SLOT_OCCUPANCY_KEY), ANY, then(PROC_REF(grid_preview_hands_changed)))

/// The active hand, or what a hand holds, changed: the open grid's preview shows what is held now (or goes, when the hand emptied).
/mob/living/proc/grid_preview_hands_changed(datum/act/A)
	if(!s_active)
		return
	cell_grid_view_of(s_active, src)?.update_preview()

/// A mob puts into a grid what is in its active hand (cell_clicked()).
/mob/grid_held_thing()
	return get_active_hand()

/// The mouse entering or leaving a cell of an open grid: the preview of what the viewer holds follows it.
/atom/movable/screen/grid_cell/proc/cell_hovered(datum/act/input/A)
	var/datum/cell_grid_view/V = cell_grid_view_of(master_ref, A.actor)
	if(!V)
		return TRUE
	if(A.entered)
		V.set_hovered_cell(src)
	else if(V.hovered == src)
		V.set_hovered_cell(null)
	return TRUE

/proc/cell_grid_drag_mouse(mob/user, kind, params)
	switch(kind)
		if(INPUT_MOUSE_DOWN)
			var/list/mods = params2list(params)
			if(mods["right"] && cell_grid_dragged_piece(user))
				cell_grid_turn_dragged(user)
		if(INPUT_MOUSE_UP)
			var/list/mods = params2list(params)
			if(!mods["right"])
				cell_grid_drag_ended(user)

/atom/movable/screen/grid_cell/proc/cell_clicked(datum/act/input/A)
	var/mob/user = A.actor
	var/atom/holder = master_ref
	if(!user || !holder || QDELETED(holder))
		return TRUE
	var/obj/item/held = user.get_active_hand()
	if(held && held != holder)
		log_input("Input: [key_name(user)] clicked cell [cell_x],[cell_y] of [holder] ([holder.type]) holding [held] ([held.type])")
		cell_grid_place(holder, held, cell_x, cell_y, user)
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

/atom/movable/screen/grid_piece/proc/piece_clicked(datum/act/input/A)
	var/mob/user = A.actor
	var/atom/holder = master_ref
	if(!thing || !user)
		return TRUE
	var/atom/target = click_target(user)
	// An empty hand on a thing a holder keeps in a var (a device's cell, a machine's beaker) takes it out through the grid's own op, so the
	// holder's step (an open panel, a screwdriver) is asked; a storage item's thing is clicked as ever (it is picked up).
	var/list/mods = params2list(A.params)
	if(target == thing && !istype(holder, /obj/item/storage) && !mods["shift"] && !mods["alt"] && !mods["ctrl"])
		log_input("Input: [key_name(user)] clicked [thing] ([thing.type]) in the grid of [holder]: taking it out")
		cell_grid_take(holder, thing, user)
		return TRUE
	log_input("Input: [key_name(user)] clicked [thing] ([thing.type]) in the grid of [holder]: the click goes to [target]")
	input_submit(new /datum/input_event/click(user, target, null, null, A.params))
	cell_grid_refresh(holder)
	return TRUE

/// What a click on this piece lands on: with another thing in hand, the holder (the thing in hand goes in, at the first free cell); else this thing.
/atom/movable/screen/grid_piece/proc/click_target(mob/user)
	var/obj/item/held = user?.get_active_hand()
	return (held && held != thing && held != master_ref) ? master_ref : thing

/// Each step of a drag of this piece: it is the one its dragger is dragging now (so R or a right click turns it), and the preview shows where it would
/// go on the cell of this grid it is over (none over anything else).
/atom/movable/screen/grid_piece/proc/piece_dragging(datum/act/input/A)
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
/atom/movable/screen/grid_piece/proc/piece_dropped(datum/act/input/A)
	var/mob/user = A.actor
	var/turned = drag_turned ? !CELL_ROT(laid_cell) : null
	rel_clear(src, nameof(dragged_by))
	set_drag_turned(FALSE)
	cell_grid_view_of(master_ref, user)?.set_hovered_cell(null) // the drag ended: its preview goes
	if(!thing || !user)
		return TRUE
	var/atom/movable/screen/grid_cell/cell = A.over
	if(istype(cell))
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
	var/list/native = A.native || list()
	input_submit(new /datum/input_event/drag(user, thing, A.over, list(native["src_location"], native["over_location"], native["src_control"], native["over_control"], A.params)))
	return TRUE

/// The piece `user` is dragging in the grid it has open, or null.
/proc/cell_grid_dragged_piece(mob/user)
	var/datum/cell_grid_view/V = user?.s_active ? cell_grid_view_of(user.s_active, user) : null
	for(var/atom/movable/screen/grid_piece/P as anything in V?.pieces)
		if(P.dragged_by == user)
			return P
	return null

/// Turns the thing `user` is dragging (R, or a right click, while the drag is in progress): it is drawn turned and dropped turned. TRUE when there was one.
/proc/cell_grid_turn_dragged(mob/user)
	var/atom/movable/screen/grid_piece/P = cell_grid_dragged_piece(user)
	if(!P?.thing)
		return FALSE
	P.set_drag_turned(!P.drag_turned)
	var/rotated = CELL_ROT(P.laid_cell) ? !P.drag_turned : P.drag_turned
	var/list/fp = cell_footprint(P.thing)
	P.show_thing(P.thing, rotated, rotated ? fp[2] : fp[1], rotated ? fp[1] : fp[2])
	cell_grid_view_of(P.master_ref, user)?.update_preview()
	log_input("Input: [key_name(user)] turned [P.thing] ([P.thing.type]) while dragging it: it will lie [rotated ? "across" : "upright"]")
	return TRUE

/// The drag of `user`'s piece ended without a drop on a grid (the button was let go): the piece is drawn as it lies again.
/proc/cell_grid_drag_ended(mob/user)
	var/atom/movable/screen/grid_piece/P = cell_grid_dragged_piece(user)
	if(!P)
		return
	rel_clear(P, nameof(P.dragged_by))
	cell_grid_view_of(P.master_ref, user)?.set_hovered_cell(null) // the drag ended: its preview goes
	if(P.drag_turned && P.thing)
		P.set_drag_turned(FALSE)
		var/list/ext = cell_extent(P.thing, P.laid_cell)
		P.show_thing(P.thing, CELL_ROT(P.laid_cell), ext[1], ext[2])
