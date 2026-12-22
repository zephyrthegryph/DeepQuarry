// movable_misc: lazy state of /atom/movable (storage contract, doc/rewrite/storage_contract.md): a row of an engine table keyed by the holder's slot, no var on the holder.
// read a field with STATE_PEEK(A, movable_misc, field), write with STATE_SET(A, movable_misc, field, value), end it with movable_misc_clear(A).

/datum/movable_misc_state
	parent_type = /datum/lazy_state
	/// The fields of one holder's row.
	var/affecting_dynamic_lumi = 0 as num
	/// Toggle for autotransfer mechanics (default TRUE; the slot is set only when FALSE).
	var/autotransferable = TRUE as num
	var/belly_cycles = 0 as num
	/// base_vars wave 3
	var/blocks_light = FALSE as num
	var/icon_rotation = DEFAULT_ICON_ROTATION as num
	var/listening_recursive = NON_LISTENING_ATOM as num
	var/move_resist = MOVE_RESIST_DEFAULT as num
	var/list/dynamic_lights //: list(/datum/overlay_lighting = num)
	var/list/recursive_listeners //: list(/atom/movable)
	var/throw_source //: num|text|null
	/// Where it sits in the cell grid of the holder it is in (code/library/containers/cell_grid.dm): CELL_MAKE(x, y, rotated), or null when it is not placed.
	/// Saved with the object (lazy_state_saved.dm), so a reloaded bag keeps its layout; a thing that comes back without one is placed at the first free cell.
	var/grid_cell //: num|null
	/// The holder whose grid grid_cell is a cell of (a weak reference, not saved). Set ahead of an insertion it is a request for that cell.
	var/grid_holder //: num|text|null

CAPABILITIES(/datum/movable_misc_state)
	ref_one(nameof(throw_source), /turf, weak = TRUE)
	ref_one(nameof(grid_holder), /obj, weak = TRUE)

