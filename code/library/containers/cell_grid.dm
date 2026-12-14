// cell_grid(...) (doc/rewrite/proposals/cell_inventory.md): the cells a holder keeps things in, and the window that shows them.
//
//   CAPABILITIES(/obj/item/storage)
//       cell_grid(w = nameof(/obj/item/storage::grid_w), h = nameof(/obj/item/storage::grid_h), slot = CONTAINER_SLOT_STORAGE, opens = FALSE)
//   CAPABILITIES(/obj/machinery/chem_hot_plate)
//       cell_grid(w = 1, h = 2, holds = nameof(held_container))
//
// A right click on a holder toggles its window (/atom/movable/input_right_click(), code/content/inventory/cell_grid_input.dm); no other click opens it.
//
// What the holder keeps is either a ledger slot (`slot`: a storage item, whose slot's requirements refuse a thing that has no room) or declared
// relation vars (`holds`: a var name or a list of them, a machine's beaker and pill bottle, whose own ops still decide what goes in; the grid is only
// where it sits). `w` and `h` are numbers or the
// name of a var of the holder that says them.
//
// Every thing in the holder takes a rectangle of cells (cell_footprint(): from w_class, or item_rules(footprint =)), at a placement kept on the thing
// itself (the movable_misc lazy state: grid_cell, grid_holder). Nothing else records where things are: what is free is worked out from the
// placements of what the holder holds (cell_grid_occupancy()). A thing with no valid placement in the holder it is in (just put in, or loaded from
// an old save that had no cells) is placed at the first free cell (cell_grid_settle()).
//
// The window (/datum/cell_grid_view, one per viewer) draws the cells and the things at their places: at the bottom of the screen for a holder the
// viewer carries, else over the holder in the world. Its input (code/content/inventory/cell_grid_input.dm): a click on a cell with a thing in hand puts it
// there, lying the way it lies (a right click or R over the grid turns it first); a click on a thing with an empty hand is a click on the thing (it
// is taken); dragging a thing onto a cell moves it there (R or a right click while dragging turns it), in the same holder or into another one.
//
// Beside the close button the window has a button for each of the holder's own ops that had no input but a pick by key
// (GLOB.cell_grid_button_ops: emptying a storage, switching how it gathers, its quickdraw mode), for as long as the viewer can run it; pressing one
// runs the op as a pick from the Inspect tab's actions does (ORIGIN_MENU).
//
// Every placement decision is logged under "CELL_GRID:" (the automatic ones while GLOB.cell_grid_trace is on).

GLOBAL_VAR_INIT(cell_grid_trace, FALSE)

/// The holder ops a grid window shows as buttons, stacked above its close button in this order: op key -> list(the button's text, its hover name).
GLOBAL_LIST_INIT(cell_grid_button_ops, list(
	"storage.empty" = list("Empty", "Empty contents"),
	"storage.gather_mode" = list("Gather", "Switch gathering method"),
	"quickdraw.switch" = list("Quick", "Switch quickdraw mode"),
))

CAPABILITY_TYPE(cell_grid, CAP_CELL_GRID, /datum/capability/lib/cell_grid, key = NONE, w = null, h = null, size = null, slot = null, holds = null, opens = TRUE, access = null)

/datum/capability/lib/cell_grid

/datum/capability/lib/cell_grid/cap_data_type()
	return /datum/cap_data/cell_grid

/datum/capability/lib/cell_grid/entries()
	. = list(
		op("open", menu(by_key = TRUE), when_proc(CAP_PROC(opens_here)), label("Look inside"), then(CAP_PROC(open_for))),
		// Taking a thing out through the grid, and putting one in, of a holder that keeps it in a var: the holder's own step (an open panel, a
		// screwdriver turned) is the `access` requirement, the same one its own ops ask today.
		op("take_out", ai(), takes("thing"), access || list(), then(CAP_PROC(grid_take_op))),
		op("put_in", ai(), takes("thing"), access || list(), then(CAP_PROC(grid_put_op))))
	// Open windows follow the contents however they change: a ledger slot publishes its occupancy, a held var its own change.
	if(slot)
		. += on_change(cond_published(SLOT_OCCUPANCY_KEY), ANY, then(CAP_PROC(contents_changed)))
	for(var/name in (islist(holds) ? holds : (holds ? list(holds) : list())))
		. += on_change(name, ANY, then(CAP_PROC(contents_changed)))

/// What the holder holds changed by some path (a machine's own op, a timer, another player): its open windows are drawn again.
/datum/capability/lib/cell_grid/proc/contents_changed(datum/act/A)
	cell_grid_refresh(A.holder)

/// The open windows of one holder, one per viewer.
/datum/cap_data/cell_grid
	var/list/views

CAPABILITIES(/datum/cap_data/cell_grid)
	owns_many(nameof(views), /datum/cell_grid_view)

MSG_DEF_SELF(cell_grid/no_room, "there's no room for it")
MSG_DEF_SELF(cell_grid/not_there, "it doesn't fit there")

// ---- the grid ----

/// The holder's cell grid capability, or null.
/proc/cell_grid_of(atom/holder) as /datum/capability/lib/cell_grid
	return holder ? cap_of(holder, CAP_CELL_GRID) : null

/// A size: the number written in the declaration, or what the holder's var of that name says now.
/datum/capability/lib/cell_grid/proc/setting(atom/holder, value, fallback)
	if(istext(value))
		value = holder.get_var_by_name(value)
	return isnum(value) ? value : fallback

/datum/capability/lib/cell_grid/proc/width(atom/holder)
	var/list/sized = size ? call_named(holder, size) : null
	return clamp(sized ? sized[1] : setting(holder, w, 1), 1, CELL_GRID_MAX_W)

/datum/capability/lib/cell_grid/proc/height(atom/holder)
	var/list/sized = size ? call_named(holder, size) : null
	return clamp(sized ? sized[2] : setting(holder, h, 1), 1, CELL_GRID_MAX_H)

/// The op "take_out" (its `access` passed): the thing named comes out to the actor's hands, the holder's own way.
/datum/capability/lib/cell_grid/proc/grid_take_op(datum/act/op/A) as num
	var/obj/holder = A.holder
	var/atom/movable/thing = handle_get(A.arg("thing"))
	if(!istype(thing) || !(thing in things_in(holder)))
		return OP_REFUSED
	// A thing the holder keeps in a declared var is let go of first (the var is cleared through the relation, so the holder's own reactions to it
	// run); it is owned again if it cannot be handed over.
	var/held_in = held_var_of(holder, thing)
	var/was_list = held_in && islist(holder.get_var_by_name(held_in))
	if(held_in)
		rel_take(holder, held_in, was_list ? thing : null)
	if(!holder.grid_take_out(thing, A.actor))
		if(held_in && thing.loc == holder)
			if(was_list)
				rel_add(holder, held_in, thing)
			else
				rel_set(holder, held_in, thing)
		log_world("CELL_GRID: [key_name(A.actor)] could not take [thing] ([thing.type]) out of [holder] ([holder.type])")
		return OP_REFUSED
	log_world("CELL_GRID: [key_name(A.actor)] took [thing] ([thing.type]) out of [holder] ([holder.type]) through its grid")
	cell_grid_refresh(holder)
	return OP_OK

/// The name of the declared var (`holds`) of `holder` that keeps `thing`, or null (a slot's thing, or not held).
/datum/capability/lib/cell_grid/proc/held_var_of(atom/holder, atom/movable/thing)
	for(var/name in (islist(holds) ? holds : (holds ? list(holds) : list())))
		var/value = holder.get_var_by_name(name)
		if(value == thing || (islist(value) && (thing in value)))
			return name
	return null

/// The op "put_in" (its `access` passed): the thing named goes in, the holder's own way (grid_put_in()).
/datum/capability/lib/cell_grid/proc/grid_put_op(datum/act/op/A)
	var/obj/holder = A.holder
	var/atom/movable/thing = handle_get(A.arg("thing"))
	if(!istype(thing))
		return OP_REFUSED
	return holder.grid_put_in(thing, A.actor) ? OP_OK : OP_REFUSED

/// What the holder keeps in its grid, a fresh list.
/datum/capability/lib/cell_grid/proc/things_in(atom/holder)
	. = list()
	if(slot)
		// The slot's things as the ledger has them now, without syncing it: syncing from inside its own adoption (on_slot_changed() while it adopts a
		// box made full) would adopt the next thing and recurse once per thing. A thing not adopted yet arrives with its own on_slot_changed(); a
		// holder sizing its grid at init syncs first (calibrate_size(), closet_collect_loose()).
		var/datum/ledger/L = holder.containment_ledger()
		var/list/in_slot = L?.slots[slot]
		if(in_slot)
			. += in_slot
	var/list/names = islist(holds) ? holds : (holds ? list(holds) : null)
	for(var/name in names)
		var/value = holder.get_var_by_name(name)
		if(islist(value))
			for(var/atom/movable/AM in value)
				. += AM
		else if(istype(value, /atom/movable))
			. += value

/// The menu entry "Look inside": the holder declares that the grid opens by itself (a storage item opens its own way).
/datum/capability/lib/cell_grid/proc/opens_here(datum/act/op/A)
	return !!opens

/// Opening is a toggle: a right click (or "Look inside") on a holder whose grid the actor already has open closes it.
/datum/capability/lib/cell_grid/proc/open_for(datum/act/op/A)
	if(cell_grid_close_if_open(A.holder, A.actor))
		return OP_OK
	cell_grid_show(A.holder, A.actor)
	return OP_OK

/// Closes `holder`'s grid for `user` when it is open for them (the second half of a toggle: the right click that opened it, again). TRUE when it closed.
/proc/cell_grid_close_if_open(atom/holder, mob/user)
	if(!holder || !user || !cell_grid_view_of(holder, user))
		return FALSE
	log_world("CELL_GRID: [key_name(user)] closed the grid of [holder] ([holder.type]) by opening it again")
	cell_grid_close(holder, user)
	return TRUE

// ---- footprints and placements ----

/// The footprint of each w_class from tiny to huge, list(width, height); anything bigger takes CELL_FOOTPRINT_OVERSIZED (no container takes it).
GLOBAL_LIST_INIT(cell_footprints, list(list(1, 1), list(1, 1), list(1, 2), list(2, 2), list(2, 3)))
GLOBAL_LIST_INIT(cell_footprint_oversized, list(3, 4))

/// The cells an item of w_class `size` takes, unrotated: list(width, height). A shared list: never change it.
/proc/cell_footprint_of_size(size)
	if(isnum(size) && size >= ITEMSIZE_TINY && size <= ITEMSIZE_HUGE)
		return GLOB.cell_footprints[size]
	return GLOB.cell_footprint_oversized

/// The cells `thing` takes, unrotated: list(width, height). A shared list: never change it.
/proc/cell_footprint(atom/movable/thing)
	return thing.grid_footprint()

/// The cells this thing takes in a cell grid, unrotated (an item: its declared footprint, else its w_class's, /obj/item/grid_footprint()). A living
/// thing takes a huge thing's cells, anything else a large thing's.
/atom/movable/proc/grid_footprint()
	return cell_footprint_of_size(isliving(src) ? ITEMSIZE_HUGE : ITEMSIZE_LARGE)

/// The grid that holds `count` things of up to w_class `biggest` side by side, wrapped at the widest grid: list(width, height).
/proc/cell_grid_size_for(count, biggest = ITEMSIZE_SMALL)
	var/list/fp = cell_footprint_of_size(biggest)
	count = max(1, count)
	var/per_row = max(1, round(CELL_GRID_MAX_W / fp[1]))
	return list(min(count, per_row) * fp[1], min(CELL_GRID_MAX_H, CEILING(count / per_row, 1) * fp[2]))

/// How many cells of `holder`'s grid something takes.
/proc/cell_grid_taken_cells(atom/holder)
	var/datum/capability/lib/cell_grid/C = cell_grid_of(holder)
	. = 0
	for(var/thing in C?.occupancy(holder))
		if(thing)
			.++

/// How many cells of `holder`'s grid nothing takes.
/proc/cell_grid_free_cells(atom/holder)
	var/datum/capability/lib/cell_grid/C = cell_grid_of(holder)
	. = 0
	for(var/thing in C?.occupancy(holder))
		if(!thing)
			.++

/// The placement of `thing` in `holder`'s grid (CELL_MAKE()), or null when it has none there.
/proc/cell_placement(atom/movable/thing, atom/holder)
	if(STATE_REF(thing, movable_misc, grid_holder) != holder)
		return null
	return STATE_PEEK(thing, movable_misc, grid_cell) || null

/// Sets (or with a null cell clears) where `thing` sits in `holder`'s grid.
/proc/cell_place_set(atom/movable/thing, atom/holder, cell)
	if(!cell)
		STATE_SET(thing, movable_misc, grid_cell, null)
		STATE_REF_SET(thing, movable_misc, grid_holder, null)
		return
	STATE_REF_SET(thing, movable_misc, grid_holder, holder)
	STATE_SET(thing, movable_misc, grid_cell, cell)

/// Tells what reads the holder's grid (an admission's cache, a window) that a placement in it changed.
/proc/cell_grid_changed(atom/holder)
	PUBLISH_CHANGE(holder, CELL_GRID_KEY)
	PUBLISH_CHANGE(holder, SLOT_OCCUPANCY_KEY)

/// The footprint of `thing` at placement `cell`: list(width, height), turned when the placement is.
/proc/cell_extent(atom/movable/thing, cell)
	var/list/fp = cell_footprint(thing)
	return CELL_ROT(cell) ? list(fp[2], fp[1]) : list(fp[1], fp[2])

/// Who takes each cell: a list of w*h entries (index x + (y - 1) * w), each the thing there or null. Only things held now with a valid placement
/// count, in the order they are held; `except` is left out (a thing being moved within the grid). Reads only.
/datum/capability/lib/cell_grid/proc/occupancy(atom/holder, atom/movable/except = null)
	var/gw = width(holder)
	var/gh = height(holder)
	var/list/occ = new /list(gw * gh)
	for(var/atom/movable/AM as anything in things_in(holder))
		if(AM == except)
			continue
		var/cell = cell_placement(AM, holder)
		if(!cell)
			continue
		var/list/ext = cell_extent(AM, cell)
		if(!cells_free(occ, gw, gh, CELL_X(cell), CELL_Y(cell), ext[1], ext[2]))
			continue // overlapping or off the grid (it shrank): cell_grid_settle() places it again
		cells_take(occ, gw, CELL_X(cell), CELL_Y(cell), ext[1], ext[2], AM)
	return occ

/// Whether a fw x fh rectangle at column x, row y lies on the grid and on free cells only.
/datum/capability/lib/cell_grid/proc/cells_free(list/occ, gw, gh, x, y, fw, fh) as num
	if(x < 1 || y < 1 || x + fw - 1 > gw || y + fh - 1 > gh)
		return FALSE
	for(var/row in y to y + fh - 1)
		for(var/col in x to x + fw - 1)
			if(occ[col + (row - 1) * gw])
				return FALSE
	return TRUE

/datum/capability/lib/cell_grid/proc/cells_take(list/occ, gw, x, y, fw, fh, atom/movable/thing)
	for(var/row in y to y + fh - 1)
		for(var/col in x to x + fw - 1)
			occ[col + (row - 1) * gw] = thing

/// Whether `thing` fits at `cell` against `occ`.
/datum/capability/lib/cell_grid/proc/fits_at(atom/holder, atom/movable/thing, cell, list/occ)
	var/list/ext = cell_extent(thing, cell)
	return cells_free(occ, width(holder), height(holder), CELL_X(cell), CELL_Y(cell), ext[1], ext[2])

/// The placement `thing` lying `rot` takes when put at column `x`, row `y` (a cell of the grid): that cell as its top left, shifted back inside the
/// grid where its footprint would hang off the right or bottom edge. It is never turned: a thing lies the way it lies, or the way the player turned
/// it. Null when x, y is not a cell of the grid, or the footprint lying that way is bigger than the grid. Reads only.
/datum/capability/lib/cell_grid/proc/anchor_at(atom/holder, atom/movable/thing, x, y, rot)
	var/gw = width(holder)
	var/gh = height(holder)
	if(x < 1 || y < 1 || x > gw || y > gh)
		return null
	var/list/ext = cell_extent(thing, CELL_MAKE(1, 1, rot))
	if(ext[1] > gw || ext[2] > gh)
		return null
	return CELL_MAKE(min(x, gw - ext[1] + 1), min(y, gh - ext[2] + 1), rot)

/// Column `x`, row `y`: the placement there lying `rot` (anchor_at()) when its cells are free against `occ`, else null.
/datum/capability/lib/cell_grid/proc/fit_at(atom/holder, atom/movable/thing, x, y, rot, list/occ)
	var/cell = anchor_at(holder, thing, x, y, rot)
	return (cell && fits_at(holder, thing, cell, occ)) ? cell : null

/// The first free placement for `thing`, row by row from the top left, as it lies and then turned; null when there is none. Only where nobody chose a
/// cell (quick insert, a thing settled into a holder, a drop onto another holder's piece) may a thing be turned to find room.
/datum/capability/lib/cell_grid/proc/first_free(atom/holder, atom/movable/thing, list/occ, trial_height = 0 as num)
	var/gw = width(holder)
	var/gh = trial_height || height(holder)
	var/list/fp = cell_footprint(thing)
	for(var/rot in 0 to (fp[1] == fp[2] ? 0 : 1))
		var/fw = rot ? fp[2] : fp[1]
		var/fh = rot ? fp[1] : fp[2]
		// Earlier placements fill the top left first. Skip their occupied
		// anchors before crossing the proc boundary for a full footprint.
		if(fw > gw || fh > gh)
			continue
		for(var/row in 1 to gh - fh + 1)
			var/base = (row - 1) * gw
			for(var/col in 1 to gw - fw + 1)
				if(occ[base + col])
					continue
				if((fw == 1 && fh == 1) || cells_free(occ, gw, gh, col, row, fw, fh))
					return CELL_MAKE(col, row, rot)
	return null

/// Where `thing` lands when put at column `x`, row `y` lying `rot` (cell_grid_place(), a drop, the placement preview): the placement there lying
/// that way (shifted back inside the grid at an edge, anchor_at(); never turned), when the cells are free and, for a thing going in from elsewhere,
/// the holder's slot takes it (its whole admission: kind, size, room, letting go); else null, refused. A holder that keeps things in declared vars
/// (`holds`) decides the rest with its own ops when it is put in. Reads only.
/datum/capability/lib/cell_grid/proc/placement_at(atom/holder, atom/movable/thing, x, y, rot, mob/user)
	var/cell = fit_at(holder, thing, x, y, rot, occupancy(holder, thing))
	if(!cell || (thing in things_in(holder)))
		return cell
	if(slot && ledger_refusal(thing, holder, slot, user))
		return null
	return cell

/// Where `thing` would go if it went in now: the cell asked for (a placement it carries for this holder while not in it yet), else the first free.
/// Null when it has no room (or the cell asked for is taken). Reads only: a requirement asks it.
/datum/capability/lib/cell_grid/proc/room_for(atom/holder, atom/movable/thing)
	var/list/occ = occupancy(holder, thing)
	var/asked = cell_placement(thing, holder)
	if(asked && !(thing in things_in(holder)))
		return fits_at(holder, thing, asked, occ) ? asked : null
	return first_free(holder, thing, occ)

/// Why `thing` would not go in for want of room, or null. Reads only.
/datum/capability/lib/cell_grid/proc/room_refusal(atom/holder, atom/movable/thing)
	if(room_for(holder, thing))
		return null
	var/asked = cell_placement(thing, holder)
	return (asked && !(thing in things_in(holder))) ? /datum/msg/cell_grid/not_there : /datum/msg/cell_grid/no_room

/// Gives every thing the holder holds a valid placement: one that has a valid placement keeps it, one that has none (just put in, loaded from a save
/// without cells, or pushed off a grid that shrank) gets the first free cell. Returns the things that did not fit anywhere (left unplaced).
/// During sizing a trial packs the same cells without publishing any change or reporting a temporary failure.
/datum/capability/lib/cell_grid/proc/settle(atom/holder, trial_height = 0 as num, list/extra = null)
	var/gw = width(holder)
	var/gh = trial_height || height(holder)
	var/list/occ = new /list(gw * gh)
	var/list/pending = list()
	var/changed = FALSE
	for(var/atom/movable/AM as anything in things_in(holder))
		var/cell = cell_placement(AM, holder)
		if(!cell && !STATE_REF(AM, movable_misc, grid_holder))
			// A placement saved with the thing outlives the weak reference to its holder: a reloaded bag keeps its layout.
			cell = STATE_PEEK(AM, movable_misc, grid_cell)
		var/list/saved = cell ? cell_extent(AM, cell) : null
		if(saved && cells_free(occ, gw, gh, CELL_X(cell), CELL_Y(cell), saved[1], saved[2]))
			if(!trial_height && cell_placement(AM, holder) != cell)
				cell_place_set(AM, holder, cell)
				changed = TRUE
			cells_take(occ, gw, CELL_X(cell), CELL_Y(cell), saved[1], saved[2], AM)
			continue
		pending += AM
	if(trial_height && length(extra))
		pending += extra
	. = list()
	for(var/atom/movable/AM as anything in pending)
		var/cell = first_free(holder, AM, occ, trial_height)
		if(!cell)
			if(trial_height)
				return list(AM)
			cell_place_set(AM, null, null)
			. += AM
			// Expected while a holder is being made fuller than its grid (calibrate_size() grows it next); worth a line once it is in the world.
			if(GLOB.cell_grid_trace || (holder.flags & ATOM_INITIALIZED))
				var/list/fp = cell_footprint(AM)
				log_world("CELL_GRID: [holder] ([holder.type]) has no free cell for [AM] ([AM.type], [fp[1]]x[fp[2]]) on its [gw]x[gh] grid: left unplaced")
			continue
		if(!trial_height)
			cell_place_set(AM, holder, cell)
			changed = TRUE
		var/list/ext = cell_extent(AM, cell)
		cells_take(occ, gw, CELL_X(cell), CELL_Y(cell), ext[1], ext[2], AM)
		if(!trial_height && GLOB.cell_grid_trace)
			log_world("CELL_GRID: [holder] ([holder.type]) placed [AM] ([AM.type]) at [CELL_X(cell)],[CELL_Y(cell)][CELL_ROT(cell) ? " turned" : ""] (first free)")
	if(changed)
		cell_grid_changed(holder)

/// How many more rows the grid would need for every thing it holds (and `extra`, things about to go in) to have a place (a mapped or spawned bag
/// that starts fuller than its grid, a closet taking in the loose things on its turf).
/datum/capability/lib/cell_grid/proc/rows_short(atom/holder, list/extra = null) as num
	// A free area is not necessarily a free rectangle. Try the actual placement
	// order, including retained positions, and commit only the final height.
	var/current = height(holder)
	for(var/candidate in current to CELL_GRID_MAX_H)
		if(!length(settle(holder, candidate, extra)))
			return candidate - current
	return CELL_GRID_MAX_H - current

// ---- moves ----

/// Puts `thing` at column `x`, row `y` of `holder`'s grid for `user`: a move within the grid when the holder already has it, else an insertion
/// asking for that cell (from the hand, or from another holder). It lies as it lay, never turned by itself: where its footprint would hang off the
/// grid's edge it is shifted back inside (anchor_at()), and where it still does not fit it is refused. TRUE when it ends up there.
/// `turned`: lay it that way (TRUE across, FALSE upright) rather than as it lay (a drag turned with R or a right click, a held thing turned the same way).
/proc/cell_grid_place(atom/holder, atom/movable/thing, x, y, mob/user, turned = null)
	var/datum/capability/lib/cell_grid/C = cell_grid_of(holder)
	if(!C || !thing || thing == holder)
		return FALSE
	var/rot = 0
	var/before = STATE_PEEK(thing, movable_misc, grid_cell)
	if(before)
		rot = CELL_ROT(before)
	if(!isnull(turned))
		rot = !!turned // a drag turned with R or a right click lies the way it was turned
	if(thing in C.things_in(holder))
		var/cell = C.placement_at(holder, thing, x, y, rot, user)
		if(!cell)
			log_world("CELL_GRID: [key_name(user)] could not move [thing] ([thing.type]) to [x],[y] in [holder] ([holder.type]): taken or off the grid")
			if(user)
				to_chat(user, span_notice("\The [thing] doesn't fit there."))
			return FALSE
		cell_place_set(thing, holder, cell)
		cell_grid_changed(holder)
		log_world("CELL_GRID: [key_name(user)] moved [thing] ([thing.type]) to [x],[y][CELL_ROT(cell) ? " turned" : ""] in [holder] ([holder.type])")
		cell_grid_refresh(holder)
		return TRUE
	// Into the holder: ask for the cell, then put it in the holder's own way; the asked cell is kept by cell_grid_settle() when it is free.
	var/cell = C.anchor_at(holder, thing, x, y, rot) || CELL_MAKE(x, y, rot)
	var/atom/old_holder = STATE_REF(thing, movable_misc, grid_holder)
	cell_place_set(thing, holder, cell)
	cell_grid_changed(holder)
	var/went_in = cell_grid_insert(holder, C, thing, user)
	if(!went_in || !(thing in C.things_in(holder)))
		if(STATE_REF(thing, movable_misc, grid_holder) == holder)
			cell_place_set(thing, old_holder, old_holder ? before : null)
		log_world("CELL_GRID: [key_name(user)] could not put [thing] ([thing.type]) at [x],[y] in [holder] ([holder.type])")
		cell_grid_refresh(holder)
		return FALSE
	log_world("CELL_GRID: [key_name(user)] put [thing] ([thing.type]) at [CELL_X(cell_placement(thing, holder))],[CELL_Y(cell_placement(thing, holder))] in [holder] ([holder.type])")
	return TRUE

/// Puts `thing` into `holder` through its grid's "put_in" op (the holder's `access` requirement, then its own way in: grid_put_in()), then draws its
/// windows again. TRUE when it went in.
/proc/cell_grid_insert(obj/holder, datum/capability/lib/cell_grid/C, atom/movable/thing, mob/user)
	var/datum/op_result/result = perform_op(user, holder, "cell_grid.put_in", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("thing" = handle_of(thing)))
	if(result?.outcome == ACT_REFUSED && user && result.reason)
		to_chat(user, span_notice("\The [thing] won't go in \the [holder]: [reason_text(result.reason)]."))
	cell_grid_refresh(holder)
	return result && result.outcome != ACT_REFUSED && (thing in C.things_in(holder))

/// Takes `thing` out of `holder` through its grid's "take_out" op for `user` (the holder's `access` requirement first). TRUE when it came out.
/proc/cell_grid_take(obj/holder, atom/movable/thing, mob/user)
	var/datum/op_result/result = perform_op(user, holder, "cell_grid.take_out", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("thing" = handle_of(thing)))
	if(result?.outcome == ACT_REFUSED && user && result.reason)
		to_chat(user, span_notice("You can't take \the [thing] out of \the [holder]: [reason_text(result.reason)]."))
	. = result && result.outcome != ACT_REFUSED && !(thing in cell_grid_of(holder)?.things_in(holder))
	if(!.)
		log_world("CELL_GRID: [key_name(user)] taking [thing] ([thing?.type]) out of [holder] ([holder?.type]) through its grid: [result ? "outcome [result.outcome], [reason_text(result.reason)]" : "no op ran"]; it is [thing?.loc == holder ? "still inside" : "out"]")

/// Takes `thing` out of this holder for `user`: by default it goes to the user (grid_receive(): a hand, else the floor). A storage item's things are
/// taken by a click on them, as ever.
/obj/proc/grid_take_out(atom/movable/thing, mob/user)
	return user?.grid_receive(thing, src)

/// What this mob would put into a cell grid by clicking a cell now (a mob with hands: what is in its active hand, /mob/grid_held_thing() in
/// code/content/inventory/cell_grid_input.dm), or null. The placement preview shows it.
/mob/proc/grid_held_thing()
	return null

/// Receives `thing` taken out of `from` through a cell grid: a mob with hands takes it in one (/mob/living/grid_receive()).
/mob/proc/grid_receive(atom/movable/thing, atom/from)
	return FALSE

/// Puts `thing` into this holder of a cell grid for `user`. By default the holder's own ops decide, as a click of the thing (held by `user`) on the
/// holder: a machine's rules for its beaker stay its own. A storage item puts it in through its own insertion (/obj/item/storage/grid_put_in()).
/obj/proc/grid_put_in(atom/movable/thing, mob/user)
	if(!user || thing.loc != user)
		if(user)
			to_chat(user, span_notice("Take \the [thing] in hand to put it in \the [src]."))
		return FALSE
	input_submit(new /datum/input_event/click(user, src))
	return TRUE

/// Turns `thing` in place (a middle click on it): the other way round at the same top left cell, when that fits. TRUE when it turned.
/proc/cell_grid_turn(atom/holder, atom/movable/thing, mob/user)
	var/datum/capability/lib/cell_grid/C = cell_grid_of(holder)
	var/cell = cell_placement(thing, holder)
	if(!C || !cell)
		return FALSE
	var/turned = CELL_MAKE(CELL_X(cell), CELL_Y(cell), !CELL_ROT(cell))
	if(!C.fits_at(holder, thing, turned, C.occupancy(holder, thing)))
		log_world("CELL_GRID: [key_name(user)] could not turn [thing] ([thing.type]) in [holder] ([holder.type]): no room")
		if(user)
			to_chat(user, span_notice("There is no room to turn \the [thing]."))
		return FALSE
	cell_place_set(thing, holder, turned)
	cell_grid_changed(holder)
	log_world("CELL_GRID: [key_name(user)] turned [thing] ([thing.type]) in [holder] ([holder.type]) to [CELL_ROT(turned) ? "lying across" : "upright"]")
	cell_grid_refresh(holder)
	return TRUE

// ---- the window ----

/// The window `user` has open on `holder`, or null.
/proc/cell_grid_view_of(atom/holder, mob/user) as /datum/cell_grid_view
	var/datum/activation/act_state = cap_activation(holder, CAP_CELL_GRID, null)
	var/datum/cap_data/cell_grid/D = act_state?.data
	for(var/datum/cell_grid_view/V as anything in D?.views)
		if(V.viewer == user)
			return V
	return null

/// Everyone looking into `holder`.
/proc/cell_grid_viewers(atom/holder)
	. = list()
	var/datum/activation/act_state = cap_activation(holder, CAP_CELL_GRID, null)
	var/datum/cap_data/cell_grid/D = act_state?.data
	for(var/datum/cell_grid_view/V as anything in D?.views)
		if(V.viewer)
			. += V.viewer

/// Opens `holder`'s grid for `user` (closing whatever else it had open). A viewer without a client is tracked the same way.
/proc/cell_grid_show(atom/holder, mob/user)
	var/datum/capability/lib/cell_grid/C = cell_grid_of(holder)
	if(!C || !user)
		return FALSE
	if(user.s_active && user.s_active != holder)
		cell_grid_close(user.s_active, user)
	var/datum/cell_grid_view/V = cell_grid_view_of(holder, user)
	if(!V)
		var/datum/activation/act_state = cap_activation_make(holder, CAP_CELL_GRID, null)
		var/datum/cap_data/cell_grid/D = activation_data(act_state)
		V = new /datum/cell_grid_view(holder, user)
		rel_add(D, nameof(D.views), V)
	rel_set(user, nameof(/mob::s_active), holder)
	C.settle(holder)
	V.layout()
	log_world("CELL_GRID: [key_name(user)] opened the [C.width(holder)]x[C.height(holder)] grid of [holder] ([holder.type]) [V.carried() ? "on the HUD" : "over it in the world"]")
	return TRUE

/// Closes `holder`'s grid for `user`.
/proc/cell_grid_close(atom/holder, mob/user)
	if(!holder || !user)
		return
	var/datum/cell_grid_view/V = cell_grid_view_of(holder, user)
	if(V)
		V.unshow()
		var/datum/activation/act_state = cap_activation(holder, CAP_CELL_GRID, null)
		var/datum/cap_data/cell_grid/D = act_state?.data
		if(D)
			rel_remove(D, nameof(D.views), V)
	if(user.s_active == holder)
		rel_clear(user, nameof(/mob::s_active))

/// Closes `holder`'s grid for everyone.
/proc/cell_grid_close_all(atom/holder)
	for(var/mob/M as anything in cell_grid_viewers(holder))
		cell_grid_close(holder, M)

/// Lays every open window of `holder` out again (after something moved in, out or within it).
/proc/cell_grid_refresh(atom/holder)
	var/datum/activation/act_state = cap_activation(holder, CAP_CELL_GRID, null)
	var/datum/cap_data/cell_grid/D = act_state?.data
	if(!length(D?.views))
		return
	cell_grid_of(holder)?.settle(holder)
	for(var/datum/cell_grid_view/V as anything in D.views)
		V.layout()

/// One viewer's window on one holder: a cell for every cell of the grid, a piece for every thing in it, and a close button.
/datum/cell_grid_view
	var/obj/holder
	var/mob/viewer
	var/list/cells
	var/list/pieces
	var/atom/movable/screen/close/closer
	/// The buttons of the holder's ops (GLOB.cell_grid_button_ops) the viewer can run now, above the close button.
	var/list/buttons
	/// The ghost of what the viewer would put down, over the cells it would take (made with the window, one per viewer's window).
	var/atom/movable/screen/grid_preview/preview
	/// The cell the mouse is over (hovered, or dragged over), or null.
	var/atom/movable/screen/grid_cell/hovered
	/// What the preview shows now: the thing, its placement and whether it would go there (redrawn only when one of them changes).
	var/atom/movable/preview_thing
	var/preview_cell = 0 as num
	var/preview_fits = FALSE as num
	/// The thing in the viewer's hand that the viewer turned (a right click or R over the grid) before putting it down: it goes in the other way
	/// round from how it lies (preview_subject()). Null when nothing held is turned.
	var/atom/movable/held_turned_for
	/// Whether layout() has put the window on the viewer's client's screen: until then every screen object of it is new there, the close button and
	/// the preview (made with the window) as much as the cells.
	var/on_screen = FALSE as num

CAPABILITIES(/datum/cell_grid_view)
	ref_one(nameof(holder), /obj)
	ref_one(nameof(viewer), /mob)
	owns_many(nameof(cells), /atom/movable/screen/grid_cell)
	owns_many(nameof(pieces), /atom/movable/screen/grid_piece)
	owns_one(nameof(closer), /atom/movable/screen/close)
	owns_many(nameof(buttons), /atom/movable/screen/grid_button)
	owns_one(nameof(preview), /atom/movable/screen/grid_preview)
	ref_one(nameof(hovered), /atom/movable/screen/grid_cell)
	ref_one(nameof(preview_thing), /atom/movable)
	ref_one(nameof(held_turned_for), /atom/movable)

/datum/cell_grid_view/New(obj/H, mob/M)
	..()
	rel_set(src, nameof(holder), H)
	rel_set(src, nameof(viewer), M)
	rel_set(src, nameof(closer), new /atom/movable/screen/close())
	rel_set(closer, nameof(closer.master_ref), H)
	closer.icon_state = "storage_close"
	closer.hud_layerise()
	// The preview is on the screen with the window from the start, drawn nowhere (no screen_loc) until something is held over a cell.
	rel_set(src, nameof(preview), new /atom/movable/screen/grid_preview())

/// Whether the viewer carries the holder (it is in the viewer, at any depth): the window is then drawn on the HUD, not over the holder.
/datum/cell_grid_view/proc/carried()
	for(var/atom/A = holder?.loc; A; A = A.loc)
		if(A == viewer)
			return TRUE
		if(isturf(A))
			return FALSE
	return FALSE

/// Every screen object of the window.
/datum/cell_grid_view/proc/screen_atoms()
	. = list()
	if(cells)
		. += cells
	if(pieces)
		. += pieces
	if(closer)
		. += closer
	if(buttons)
		. += buttons
	if(preview)
		. += preview

/// The screen_loc of the tile `dx`, `dy` tiles from where the window's bottom left cell is drawn (with a pixel offset).
/datum/cell_grid_view/proc/loc_at(dx, dy, px = 16 as num, py = 16 as num)
	if(carried())
		return "[4 + dx]:[px],[2 + dy]:[py]"
	// Over the holder in the world: the screen's centre is the viewer's eye, so the holder is (its tile - the eye's tile) from the centre. The grid
	// stands on the tile above the holder, centred over it.
	var/turf/at = get_turf(holder)
	var/turf/eye = get_turf(viewer?.client?.eye || viewer)
	var/datum/capability/lib/cell_grid/C = cell_grid_of(holder)
	var/gw = C ? C.width(holder) : 1
	var/ox = (at && eye ? at.x - eye.x : 0) - round((gw - 1) / 2) + dx
	var/oy = (at && eye ? at.y - eye.y : 0) + 1 + dy
	return "CENTER[ox >= 0 ? "+[ox]" : "[ox]"]:[px - 16],CENTER[oy >= 0 ? "+[oy]" : "[oy]"]:[py - 16]"

/// Places the cells and the pieces, and puts on the viewer's screen what is new and takes off what is gone.
/datum/cell_grid_view/proc/layout()
	var/datum/capability/lib/cell_grid/C = cell_grid_of(holder)
	if(!C || QDELETED(holder))
		return
	var/list/before = screen_atoms()
	var/gw = C.width(holder)
	var/gh = C.height(holder)
	// The cells: kept while the grid keeps its size.
	if(length(cells) != gw * gh)
		for(var/atom/movable/screen/grid_cell/old as anything in cells?.Copy())
			rel_remove(src, nameof(cells), old)
		for(var/row in 1 to gh)
			for(var/col in 1 to gw)
				var/atom/movable/screen/grid_cell/cell = new()
				cell.cell_x = col
				cell.cell_y = row
				rel_set(cell, nameof(cell.master_ref), holder)
				rel_add(src, nameof(cells), cell)
	for(var/atom/movable/screen/grid_cell/cell as anything in cells)
		cell.screen_loc = loc_at(cell.cell_x - 1, gh - cell.cell_y)
	// The pieces: one per placed thing, kept for a thing that is still held.
	var/list/stale = pieces ? pieces.Copy() : list()
	for(var/atom/movable/AM as anything in C.things_in(holder))
		var/placed_cell = cell_placement(AM, holder)
		if(!placed_cell)
			continue
		var/atom/movable/screen/grid_piece/P
		for(var/atom/movable/screen/grid_piece/old as anything in stale)
			if(old.thing == AM)
				P = old
				stale -= old
				break
		if(!P)
			P = new()
			rel_set(P, nameof(P.thing), AM)
			rel_set(P, nameof(P.master_ref), holder)
			rel_add(src, nameof(pieces), P)
		var/list/ext = cell_extent(AM, placed_cell)
		// The piece sits on the bottom left cell of its rectangle; the thing is drawn at the rectangle's middle.
		P.screen_loc = loc_at(CELL_X(placed_cell) - 1, gh - (CELL_Y(placed_cell) + ext[2] - 1))
		P.laid_cell = placed_cell
		P.set_drag_turned(FALSE)
		rel_clear(P, nameof(P.dragged_by))
		P.show_thing(AM, CELL_ROT(placed_cell), ext[1], ext[2])
		P.name = AM.name
	for(var/atom/movable/screen/grid_piece/gone as anything in stale)
		rel_remove(src, nameof(pieces), gone)
	closer.screen_loc = loc_at(gw, 0)
	lay_buttons(gw)
	var/list/after = screen_atoms()
	var/client/V = viewer?.client
	if(V)
		V.screen -= (before - after)
		V.screen += screen_additions(before, after)
		if(!on_screen)
			on_screen = TRUE
			log_world("CELL_GRID: the [gw]x[gh] window of [holder] ([holder.type]) put on [key_name(viewer)]'s screen: [length(after)] screen objects, the preview and the close button among them")
		// a world-anchored window moves with the viewer's eye, so every screen_loc above was rewritten: nothing else to send
	// What was moved, put in or taken out may change where the held thing would go (or empty the hand that held it).
	preview_cell = 0
	update_preview()

/// The keys of the holder's button ops (GLOB.cell_grid_button_ops) the viewer can run now, with what they hold: an op the pick by key would offer
/// them and not refuse (op_menu(), the rows the Inspect tab lists as available).
/datum/cell_grid_view/proc/button_ops()
	. = list()
	if(!viewer || QDELETED(holder))
		return
	var/list/available = list()
	for(var/list/row as anything in op_menu(viewer, holder, viewer.held_for_ops()))
		if(row["enabled"])
			available[row["key"]] = TRUE
	for(var/key in GLOB.cell_grid_button_ops)
		if(available[key])
			. += key

/// Puts a button for each op of button_ops() above the close button (column `gw`), bottom up, and takes away the buttons of ops it no longer has.
/datum/cell_grid_view/proc/lay_buttons(gw)
	var/list/wanted = button_ops()
	var/list/kept = list()
	for(var/atom/movable/screen/grid_button/old as anything in buttons?.Copy())
		if(old.op_key in wanted)
			kept[old.op_key] = old
		else
			rel_remove(src, nameof(buttons), old)
	var/row = 0
	for(var/key in wanted)
		var/atom/movable/screen/grid_button/B = kept[key]
		if(!B)
			var/list/text = GLOB.cell_grid_button_ops[key]
			B = new()
			B.op_key = key
			B.name = text[2]
			B.maptext = MAPTEXT("<center>[text[1]]</center>")
			rel_set(B, nameof(B.master_ref), holder)
			rel_add(src, nameof(buttons), B)
			log_world("CELL_GRID: [key_name(viewer)]'s window on [holder] ([holder.type]) shows the [key] button")
		row++
		B.screen_loc = loc_at(gw, row)

/// What layout() adds to the viewer's screen, given the window's screen objects before and after it laid them out: the new ones, and the first time
/// the window goes on the screen all of them. The close button and the preview are made with the window, before its first layout: a difference
/// against `before` alone never put them on the screen (no preview and no close button were ever seen in a client).
/datum/cell_grid_view/proc/screen_additions(list/before, list/after)
	return on_screen ? (after - before) : after.Copy()

/// The mouse is over `cell` of this window now (null: over none of its cells). The preview follows it; the same cell again changes nothing.
/datum/cell_grid_view/proc/set_hovered_cell(atom/movable/screen/grid_cell/cell)
	if(cell == hovered)
		return
	if(cell)
		rel_set(src, nameof(hovered), cell)
	else
		rel_clear(src, nameof(hovered))
	update_preview()

/// What the viewer would put down on a cell now and how it would lie, list(thing, rot), or null: the piece it drags in this window (turned as the drag
/// is), else what is in its active hand (lying as it last lay in a grid, the other way round when the viewer turned it: held_turned_for), as
/// cell_grid_place() lays them.
/datum/cell_grid_view/proc/preview_subject()
	for(var/atom/movable/screen/grid_piece/P as anything in pieces)
		if(P.dragged_by && P.dragged_by == viewer && P.thing)
			return list(P.thing, P.drag_turned ? !CELL_ROT(P.laid_cell) : CELL_ROT(P.laid_cell))
	var/atom/movable/held = viewer?.grid_held_thing()
	if(!held || held == holder)
		return null
	var/before = STATE_PEEK(held, movable_misc, grid_cell)
	var/rot = before ? CELL_ROT(before) : 0
	return list(held, held_turned_for == held ? !rot : rot)

/// The way the held thing goes down on a cell of this window now (TRUE lying across, FALSE upright): how preview_subject() lays it, so the click puts
/// it where the preview showed it. Null when the viewer holds nothing to put in.
/datum/cell_grid_view/proc/held_rotation()
	var/atom/movable/held = viewer?.grid_held_thing()
	if(!held || held == holder)
		return null
	var/before = STATE_PEEK(held, movable_misc, grid_cell)
	var/rot = before ? CELL_ROT(before) : 0
	return held_turned_for == held ? !rot : rot

/// Turns the thing the viewer holds before it is put down (a right click on a cell, or R, while the mouse is over this window): the preview shows the
/// turned footprint and a click puts it down that way. TRUE when there was a thing to turn.
/datum/cell_grid_view/proc/turn_held() as num
	var/atom/movable/held = viewer?.grid_held_thing()
	if(!held || held == holder)
		return FALSE
	if(held_turned_for == held)
		rel_clear(src, nameof(held_turned_for))
	else
		rel_set(src, nameof(held_turned_for), held)
	var/list/fp = cell_footprint(held)
	log_input("Input: [key_name(viewer)] turned the held [held] ([held.type], [fp[1]]x[fp[2]]) over the grid of [holder] ([holder.type]): it will go in [held_rotation() ? "lying across" : "upright"]")
	update_preview()
	return TRUE

/// The held thing went down (or out of the hand): a turn chosen for it is spent, the next thing held lies as it lies.
/datum/cell_grid_view/proc/forget_held_turn()
	if(held_turned_for)
		rel_clear(src, nameof(held_turned_for))

/// Shows where what the viewer holds or drags would go on the hovered cell: its footprint there lying the way it lies (shifted inside the grid at an
/// edge, never turned by itself), green when it would go, red when the placement would be refused (placement_at(), the answer the drop and the click
/// get). Clears it when there is no cell or nothing to put.
/datum/cell_grid_view/proc/update_preview()
	var/datum/capability/lib/cell_grid/C = cell_grid_of(holder)
	var/list/subject = (hovered && C && !QDELETED(holder)) ? preview_subject() : null
	if(!subject)
		clear_preview()
		return
	var/atom/movable/thing = subject[1]
	var/target = C.placement_at(holder, thing, hovered.cell_x, hovered.cell_y, subject[2], viewer)
	var/cell = target || C.anchor_at(holder, thing, hovered.cell_x, hovered.cell_y, subject[2]) || CELL_MAKE(hovered.cell_x, hovered.cell_y, subject[2])
	var/fits = !!target
	if(preview?.screen_loc && preview_thing == thing && preview_cell == cell && preview_fits == fits)
		return
	rel_set(src, nameof(preview_thing), thing)
	preview_cell = cell
	preview_fits = fits
	var/list/ext = cell_extent(thing, cell)
	preview.screen_loc = loc_at(CELL_X(cell) - 1, C.height(holder) - (CELL_Y(cell) + ext[2] - 1))
	preview.show(thing, CELL_ROT(cell), ext[1], ext[2], fits)
	if(GLOB.cell_grid_trace)
		log_world("CELL_GRID: preview for [key_name(viewer)]: [thing] ([thing.type]) at [CELL_X(cell)],[CELL_Y(cell)][CELL_ROT(cell) ? " turned" : ""] of [holder] ([holder.type]): [fits ? "fits" : "refused"]")

/// Takes the preview away (the mouse left the grid, the hand emptied, the drag ended).
/datum/cell_grid_view/proc/clear_preview()
	if(!preview?.screen_loc)
		return
	preview.screen_loc = null
	preview.clear()
	rel_clear(src, nameof(preview_thing))
	preview_cell = 0
	preview_fits = FALSE
	if(GLOB.cell_grid_trace)
		log_world("CELL_GRID: preview for [key_name(viewer)] on [holder] ([holder?.type]) cleared")

/// Takes the window off the viewer's screen.
/datum/cell_grid_view/proc/unshow()
	var/client/V = viewer?.client
	if(V)
		V.screen -= screen_atoms()
	on_screen = FALSE

/// A button of an open grid window: one of the holder's ops (GLOB.cell_grid_button_ops), run on the holder when pressed.
/atom/movable/screen/grid_button
	name = "button"
	icon = 'icons/mob/screen1.dmi'
	icon_state = "block"
	plane = PLANE_PLAYER_HUD
	maptext_width = 32
	maptext_y = 11
	/// The holder op this button runs.
	var/op_key //: text

CAPABILITIES(/atom/movable/screen/grid_button)
	click_on(PROC_REF(button_pressed))

/// Runs the button's op on the holder for whoever pressed it, as a pick from the Inspect tab's actions would.
/atom/movable/screen/grid_button/proc/button_pressed(datum/act/input/A)
	var/obj/holder = master_ref
	if(!holder || !op_key)
		return
	var/datum/op_result/result = perform_op(A.actor, holder, op_key, A.actor.held_for_ops(), ORIGIN_MENU)
	log_world("CELL_GRID: [key_name(A.actor)] pressed the [op_key] button of [holder] ([holder.type]): [result ? (isnull(result.outcome) ? "started" : result.outcome) : "no result"]")

/// One cell of an open grid: a click with a thing in hand puts it here; a click with an empty hand on a taken cell is a click on what takes it.
/atom/movable/screen/grid_cell
	name = "cell"
	icon = 'icons/mob/screen1.dmi'
	icon_state = "block"
	plane = PLANE_PLAYER_HUD
	var/cell_x = 1 as num
	var/cell_y = 1 as num

// Its input is a part of its own: code/content/inventory/cell_grid_input.dm.
CAPABILITIES(/atom/movable/screen/grid_cell)

/// A thing in an open grid, drawn over its cells. Clicking it is clicking the thing; a middle click turns it; dragging it onto a cell moves it.
/atom/movable/screen/grid_piece
	name = "stored"
	icon = 'icons/effects/effects.dmi'
	icon_state = "nothing"
	plane = PLANE_PLAYER_HUD_ITEMS
	mouse_opacity = MOUSE_OPACITY_OPAQUE
	/// The thing this piece shows.
	var/atom/movable/thing
	/// How the thing looks here: its appearance, moved to the middle of its rectangle and turned with it.
	var/mutable_appearance/shown
	/// The mob dragging this piece now (set by its drag_over(), cleared on the drop or the mouse's release), or null.
	var/mob/dragged_by
	/// The drag was turned (R or a right click while dragging): it is drawn and dropped the other way round.
	var/drag_turned = FALSE as num
	/// The placement the piece was last laid out at (its turn and rectangle), for drawing it turned while dragged.
	var/laid_cell //: num
	/// The size in cells of the frame drawn round the thing (its footprint as it lies), so a thing of several cells reads as one; 0 draws none.
	var/outline_w = 0 as num //: num
	var/outline_h = 0 as num //: num

CAPABILITIES(/atom/movable/screen/grid_piece)
	ref_one(nameof(thing), /atom/movable)
	ref_one(nameof(dragged_by), /mob)

/// The frame round its footprint first, then the thing over it.
/atom/movable/screen/grid_piece/draw(datum/look/look)
	..()
	if(outline_w && outline_h)
		look.overlay(cell_grid_rect_image(CELL_GRID_RECT_TOP, outline_w, outline_h))
		look.overlay(cell_grid_rect_image(CELL_GRID_RECT_BOTTOM, outline_w, outline_h))
		look.overlay(cell_grid_rect_image(CELL_GRID_RECT_LEFT, outline_w, outline_h))
		look.overlay(cell_grid_rect_image(CELL_GRID_RECT_RIGHT, outline_w, outline_h))
	if(shown)
		look.overlay(shown)

/atom/movable/screen/grid_piece/proc/show_thing(atom/movable/AM, rotated, fw as num, fh as num)
	set_shown(cell_grid_thing_appearance(AM, rotated, fw, fh))
	set_outline_w(fw)
	set_outline_h(fh)
	draw_now(src)

/// How `AM` is drawn over a fw x fh rectangle of cells from its bottom left cell: its appearance at the rectangle's middle, turned with it.
/proc/cell_grid_thing_appearance(atom/movable/AM, rotated, fw, fh)
	var/mutable_appearance/MA = new(AM)
	MA.plane = FLOAT_PLANE
	MA.layer = FLOAT_LAYER
	MA.pixel_x = (fw - 1) * 16
	MA.pixel_y = (fh - 1) * 16
	MA.transform = rotated ? turn(matrix(), 90) : matrix()
	return MA

/// Where the held or dragged thing would go: its footprint over the cells it would take, tinted green when it would go there and red when it would
/// be refused, with the thing's ghost in it. It never takes the mouse (the cells under it keep their hover and clicks).
/atom/movable/screen/grid_preview
	name = ""
	icon = 'icons/effects/effects.dmi'
	icon_state = "nothing"
	plane = PLANE_PLAYER_HUD_ABOVE
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	/// The footprint shown, in cells; 0 shows nothing.
	var/preview_w = 0 as num //: num
	var/preview_h = 0 as num //: num
	/// Whether the thing would go there (green) or be refused (red).
	var/preview_fits = FALSE as num
	/// The thing's ghost over the footprint.
	var/mutable_appearance/ghost

CAPABILITIES(/atom/movable/screen/grid_preview)

/atom/movable/screen/grid_preview/draw(datum/look/look)
	..()
	if(preview_w && preview_h)
		look.overlay(cell_grid_rect_image(preview_fits ? CELL_GRID_RECT_FITS : CELL_GRID_RECT_REFUSED, preview_w, preview_h))
	if(ghost)
		look.overlay(ghost)

/atom/movable/screen/grid_preview/proc/show(atom/movable/AM, rotated, fw as num, fh as num, fits as num)
	var/mutable_appearance/MA = cell_grid_thing_appearance(AM, rotated, fw, fh)
	MA.alpha = 140
	MA.color = fits ? "#a0ffa0" : "#ffa0a0"
	set_ghost(MA)
	set_preview_w(fw)
	set_preview_h(fh)
	set_preview_fits(fits)
	draw_now(src)

/atom/movable/screen/grid_preview/proc/clear()
	set_ghost(null)
	set_preview_w(0)
	set_preview_h(0)
	draw_now(src)

// ---- the rectangles: one shared image per kind and footprint size, never one per thing ----

DECLARE_SHARED_CACHE_EX(cell_grid_rects, GLOBAL_PROC_REF(build_cell_grid_rect_image), SC_NEVER, 512, 0)

/// The shared image of a fw x fh rectangle of cells drawn from its bottom left cell: one edge of the frame round a stored thing
/// (CELL_GRID_RECT_TOP, _BOTTOM, _LEFT, _RIGHT) or the preview's fill (CELL_GRID_RECT_FITS, _REFUSED). Built once per kind and size.
/proc/cell_grid_rect_image(kind, fw, fh)
	READS_FROM()
	return CACHED_KEY(cell_grid_rects, "[kind]|[fw]|[fh]", kind, fw, fh)

/// A plain white tile stretched over the rectangle (a 2 pixel line along one edge for a frame's edge), tinted. A transform scales and moves an
/// overlay about its tile's middle, so a stretch of n tiles moves (n - 1) * 16 pixels to start at the bottom left cell.
/proc/build_cell_grid_rect_image(kind, fw, fh)
	var/line = 2 / world.icon_size
	var/matrix/M
	var/colour = "#c8c8c8"
	var/alpha = 200
	switch(kind)
		if(CELL_GRID_RECT_TOP)
			M = matrix(fw, 0, (fw - 1) * 16, 0, line, fh * world.icon_size - 1 - 16)
		if(CELL_GRID_RECT_BOTTOM)
			M = matrix(fw, 0, (fw - 1) * 16, 0, line, 1 - 16)
		if(CELL_GRID_RECT_LEFT)
			M = matrix(line, 0, 1 - 16, 0, fh, (fh - 1) * 16)
		if(CELL_GRID_RECT_RIGHT)
			M = matrix(line, 0, fw * world.icon_size - 1 - 16, 0, fh, (fh - 1) * 16)
		else
			M = matrix(fw, 0, (fw - 1) * 16, 0, fh, (fh - 1) * 16)
			colour = kind == CELL_GRID_RECT_FITS ? "#30ff30" : "#ff3030"
			alpha = 70
	return look_overlay_image('icons/effects/effects.dmi', "white", alpha = alpha, color = colour, transform = M, appearance_flags = PIXEL_SCALE | RESET_COLOR | RESET_ALPHA)
