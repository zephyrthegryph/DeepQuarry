// Requirements for a holder's cell grid `access` (code/library/containers/cell_grid.dm): what taking a thing out of a holder through its grid
// needs when today's way of taking it out is a tool in hand. A put in is always the holder's own click op, which keeps its own requirements, so
// these answer null for it.
//
//   cell_grid(w = 1, h = 2, holds = nameof(bcell), access = needs(req(PROC_REF(grid_screwdriver_held))))

MSG_DEF_SELF(grid_access/needs_screwdriver, "you need a screwdriver to get it out")

/// The thing the grid op `A` takes out of this holder (its "thing" argument is inside it), or null when the op is a put in or names nothing.
/obj/proc/grid_taken(datum/act/op/A) as /atom/movable
	var/handle = A.arg("thing")
	if(isnull(handle))
		return null
	var/atom/movable/thing = handle_get(handle)
	return (istype(thing) && thing.loc == src) ? thing : null

/// Requirement: taking a thing out needs a screwdriver (or anything of that quality) in the actor's active hand, as the holder's screwdriver op does.
/obj/proc/grid_screwdriver_held(datum/act/op/A) /*returns: path*/
	if(!grid_taken(A))
		return null
	var/mob/user = A.actor
	var/obj/item/tool = user?.get_active_hand()
	return (istype(tool) && tool.has_tool_quality(TOOL_SCREWDRIVER)) ? null : MSG(grid_access/needs_screwdriver)
