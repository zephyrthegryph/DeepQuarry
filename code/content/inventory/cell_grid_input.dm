// The input of an open cell grid window (code/library/containers/cell_grid.dm, doc/rewrite/proposals/cell_inventory.md): what a click or a drag on a
// cell or on a thing in it does. Through the kernel input path only (click_on(), drag_onto()); a click goes on to the thing or the holder as a click
// event of its own, so reach, ops and logging apply as for any click.

CAPABILITIES_PART(/atom/movable/screen/grid_cell, grid_cell_input)
	click_on(PROC_REF(cell_clicked))

CAPABILITIES_PART(/atom/movable/screen/grid_piece, grid_piece_input)
	click_on(PROC_REF(piece_clicked))
	drag_onto(PROC_REF(piece_dropped))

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
	if(there)
		input_submit(new /datum/input_event/click(user, there, null, null, A.params))
		cell_grid_refresh(holder)
	return TRUE

/atom/movable/screen/grid_piece/proc/piece_clicked(datum/act/input/A)
	var/mob/user = A.actor
	var/atom/holder = master_ref
	if(!thing || !user)
		return TRUE
	var/list/mods = params2list(A.params)
	if(mods["middle"])
		cell_grid_turn(holder, thing, user)
		return TRUE
	var/atom/target = click_target(user)
	log_input("Input: [key_name(user)] clicked [thing] ([thing.type]) in the grid of [holder]: the click goes to [target]")
	input_submit(new /datum/input_event/click(user, target, null, null, A.params))
	cell_grid_refresh(holder)
	return TRUE

/// What a click on this piece lands on: with another thing in hand, the holder (the thing in hand goes in, at the first free cell); else this thing.
/atom/movable/screen/grid_piece/proc/click_target(mob/user)
	var/obj/item/held = user?.get_active_hand()
	return (held && held != thing && held != master_ref) ? master_ref : thing

/// Dropped onto a cell (of this grid or another open one): moved there. Dropped anywhere else: the drop is the thing's own.
/atom/movable/screen/grid_piece/proc/piece_dropped(datum/act/input/A)
	var/mob/user = A.actor
	if(!thing || !user)
		return TRUE
	var/atom/movable/screen/grid_cell/cell = A.over
	if(istype(cell))
		cell_grid_place(cell.master_ref, thing, cell.cell_x, cell.cell_y, user)
		return TRUE
	var/atom/movable/screen/grid_piece/other = A.over
	if(istype(other))
		if(other.master_ref != master_ref)
			var/atom/into = other.master_ref
			var/datum/capability/lib/cell_grid/C = cell_grid_of(into)
			var/spot = C?.first_free(into, thing, C.occupancy(into))
			if(spot)
				cell_grid_place(into, thing, CELL_X(spot), CELL_Y(spot), user)
		return TRUE
	var/list/native = A.native || list()
	input_submit(new /datum/input_event/drag(user, thing, A.over, list(native["src_location"], native["over_location"], native["src_control"], native["over_control"], A.params)))
	return TRUE
