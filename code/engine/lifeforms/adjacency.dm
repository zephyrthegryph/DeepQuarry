// adjacency(KIND, dirs =, connects = PROC_REF(x), into = nameof(var), when =, changed = PROC_REF(y)): a tracked neighbour relation the engine
// keeps (doc/rewrite/final_api.html section 6 "Lifecycle forms", form 4).
//
//	CAPABILITIES(/obj/structure/catwalk)
//		adjacency(ADJ_KIND_CATWALK, into = nameof(connections), changed = PROC_REF(update_icon))
//	CAPABILITIES(/obj/structure/table)
//		adjacency(ADJ_KIND_TABLE, dirs = ADJ_CARDINAL | ADJ_DIAGONALS, connects = PROC_REF(joins_table), into = nameof(connections),
//			when = nameof(anchored))
//
// Members of one KIND (a text id) see each other. The instance is placed in the index when it initializes on a turf (a turf is placed where it
// is), moved with it, taken out while `when =` is false (re-checked when the var it names is written) and removed when it is destroyed or
// leaves the map. Every change asks the index which members' neighbour sets changed and recomputes exactly those: `connects` is a holder
// proc x(other, junction_bit) answering whether it joins that neighbour (default: every member of the kind joins), `into` gets the junction
// mask (NORTH/SOUTH/EAST/WEST/UP/DOWN as BYOND writes them, the corners at ADJ_JUNCTION_NE..SW) and is published as a tracked write, and
// `changed` runs after the mask changed. So update_neighbours() in Initialize() and on_destroy() is gone: placing, moving, anchoring and a
// neighbour's creation or destruction all reach the members it concerns.
//
// Joins across types: members of one kind see each other whatever their type, so a group of types that smooth together (walls with low
// walls, tables beside windows) share one kind and each one's `connects` picks what it joins (ADJ_KIND_SMOOTH).
//
// Map loads: while a load batch runs (SSatoms.batch_defer(), code/world/systems/atoms_batch.dm), a member whose neighbours changed is
// queued instead of recomputed (BATCH_WORK_ADJACENCY), and every queued member recomputes once when the batch closes, after every atom of
// the load (and its materials) exists. adjacency_refresh(holder, neighbours) recomputes now, for a change the index cannot see (a material).
//
// The index lives in Rust (verdigris/core/src/adjacency.rs, binds in verdigris/ffi/src/adjacency.rs): DM holds a handle per member and asks
// for the members whose sets changed. adjacency_seen(holder, KIND) is the neighbours a member sees, for code that wants them by name.

/proc/adjacency(kind as text, dirs = ADJ_CARDINAL as num, connects = null as text, into = null as text, when = null as text, changed = null as text, when_proc = null as text) as /datum/entry
	PROC_SLOT(connects)
	PROC_SLOT(changed)
	PROC_SLOT(when_proc)
	if(!istext(kind) || !length(kind))
		declare_report("adjacency(): the kind is a text id, got [kind]")
		return null
	return entry_make(ENTRY_ADJACENCY, "adjacency:[kind]", list("kind" = kind, "dirs" = dirs, "connects" = connects, "into" = into, "when" = cond_with_proc(when, when_proc), "changed" = changed))

/// kind text -> the number the Rust index knows it by.
GLOBAL_LIST_EMPTY(adjacency_kind_ids) //: list(text = num)
/// handle -> the member's slot (a handle is an index into this list; a freed one is null and reused). Slots, not the members: the index keeps no reference.
GLOBAL_LIST_EMPTY(adjacency_members) //: list(null|num)
GLOBAL_LIST_EMPTY(adjacency_free) //: list(num)

/atom/var/tmp/adj_handle = 0 as num // ALLOW(base_vars, ownership): the engine's number for a member of the adjacency index (an index into GLOB.adjacency_members, not an entity)

/proc/adjacency_kind_id(kind as text) as num
	var/id = GLOB.adjacency_kind_ids[kind]
	if(!id)
		id = length(GLOB.adjacency_kind_ids) + 1
		GLOB.adjacency_kind_ids[kind] = id
	return id

/proc/adjacency_handle(atom/A) as num
	if(A.adj_handle)
		return A.adj_handle
	var/h
	if(length(GLOB.adjacency_free))
		h = GLOB.adjacency_free[length(GLOB.adjacency_free)]
		GLOB.adjacency_free.len--
		GLOB.adjacency_members[h] = SLOT(A)
	else
		var/member_slot = SLOT(A)
		LAZYADD(GLOB.adjacency_members, member_slot)
		h = length(GLOB.adjacency_members)
	A.adj_handle = h
	return h

/// The rust dirs mask of a declaration's dirs (the BYOND corner dirs ask for the diagonals).
/proc/adjacency_rust_dirs(dirs as num) as num
	. = dirs & (NORTH|SOUTH|EAST|WEST|UP|DOWN)
	if(dirs & ADJ_DIAGONALS)
		. |= ADJ_DIAGONALS

/proc/adjacency_init(atom/holder, datum/lifeform_plan/P) as null
	if(!isatom(holder))
		declare_report("adjacency() on [holder.type]: only atoms have neighbours")
		return
	if(ismovable(holder))
		var/atom/movable/AM = holder
		AM.lifeform_moves |= LIFEFORM_MOVES_ADJACENCY
	for(var/datum/centry/C as anything in P.adjacencies)
		adjacency_place(holder, C)

/proc/adjacency_teardown(atom/holder, datum/lifeform_plan/P) as null
	if(!holder.adj_handle)
		return
	for(var/datum/centry/C as anything in P.adjacencies)
		adjacency_take_out(holder, C)
	GLOB.adjacency_members[holder.adj_handle] = null
	LAZYADD(GLOB.adjacency_free, holder.adj_handle)
	holder.adj_handle = 0

/// A bulk retirement (code/content/expedition/api.dm, region_retire_accepted()): the members whose datum slots the runtime retired (`gone`:
/// slot -> TRUE) never run adjacency_teardown(), so their handles still name the freed slots, which the next datums reuse, and the Rust index
/// still places them. Each such handle leaves every kind and is freed, and the live neighbours whose sets changed recompute. Returns the
/// handles freed. One pass over the members table per retirement.
/proc/adjacency_forget_slots(alist/gone) as num
	var/list/members = GLOB.adjacency_members
	var/list/dropped /*: list(num) */ = list()
	for(var/h in 1 to length(members))
		var/member_slot = members[h]
		if(member_slot && gone[member_slot])
			members[h] = null
			dropped += h
	if(!length(dropped))
		return 0
	for(var/kind in GLOB.adjacency_kind_ids)
		var/kind_id = GLOB.adjacency_kind_ids[kind]
		var/list/changed /*: list(num) */ = list()
		for(var/h in dropped)
			changed |= vg_adjacency_remove(kind_id, h)
		adjacency_recompute_handles(changed, kind)
	for(var/h in dropped)
		LAZYADD(GLOB.adjacency_free, h)
	return length(dropped)

/// Puts `holder` where it is now (or takes it out when it is off the map or its when = is false), and recomputes what changed.
/proc/adjacency_place(atom/holder, datum/centry/C) as null
	var/datum/entry/E = C.item
	var/turf/T = isturf(holder) ? holder : (isturf(holder.loc) ? holder.loc : null)
	var/on = !!T
	if(on && C.whens && !op_whens_hold(holder, C.whens))
		on = FALSE
	if(on && !isnull(E.args["when"]) && !condition_holds(holder, E.args["when"]))
		on = FALSE
	if(!on)
		adjacency_take_out(holder, C)
		return
	var/h = adjacency_handle(holder)
	var/list/changed = vg_adjacency_place(adjacency_kind_id(E.args["kind"]), h, T.x, T.y, T.z, adjacency_rust_dirs(E.args["dirs"]))
	adjacency_recompute_handles(changed, E.args["kind"])

GLOBAL_VAR_INIT(adjacency_trace, 0) //: num|null
/// Test/debug tracing (GLOB.adjacency_trace): the references of the holder and of what shares its tile after each step of leaving the index.
#define ADJACENCY_TRACE(holder, what) if(GLOB.adjacency_trace) { log_world("ADJACENCY_TRACE: [holder.type] [what]: holder refs=[refcount(holder)], tile mates refs=[adjacency_mate_refs(holder)]") }

/proc/adjacency_mate_refs(atom/holder) as text
	var/list/out /*: list(text) */ = list()
	if(isturf(holder.loc))
		for(var/atom/movable/AM in holder.loc)
			if(AM != holder)
				out += "[AM.type]=[refcount(AM)]"
	return jointext(out, ",")

/// The adjacency handle of the turf ChangeTurf() is replacing in place, or 0 (a handle is a number, not a reference). Its successor is placed in the index within the same call, so the neighbours its removal
/// touches are not recomputed twice (once without the turf, once with its successor): they wait in `adjacency_pending` and recompute once with the
/// successor in place.
GLOBAL_VAR_INIT(adjacency_replacing, 0) //: num|null
/// While a replacement runs: kind -> list of the member handles of the neighbours whose recompute waits for the successor.
GLOBAL_LIST(adjacency_pending) //: list(text = list(num))

/// The successor of the replaced turf is in place: the neighbours that nothing recomputed meanwhile recompute now.
/proc/adjacency_replacement_done() as null
	var/list/pending = GLOB.adjacency_pending
	GLOB.adjacency_pending = null
	GLOB.adjacency_replacing = 0
	for(var/kind in pending)
		adjacency_recompute_handles(pending[kind], kind)

/proc/adjacency_take_out(atom/holder, datum/centry/C) as null
	if(!holder.adj_handle)
		return
	var/datum/entry/E = C.item
	var/list/changed = vg_adjacency_remove(adjacency_kind_id(E.args["kind"]), holder.adj_handle)
	ADJACENCY_TRACE(holder, "removed from the index")
	if(GLOB.adjacency_replacing && holder.adj_handle == GLOB.adjacency_replacing && GLOB.adjacency_pending)
		var/list/waiting = GLOB.adjacency_pending[E.args["kind"]]
		if(!waiting)
			waiting = GLOB.adjacency_pending[E.args["kind"]] = list()
		waiting |= changed
		adjacency_write(holder, C, 0)
		return
	adjacency_recompute_handles(changed, E.args["kind"])
	ADJACENCY_TRACE(holder, "neighbours recomputed")
	adjacency_write(holder, C, 0)
	ADJACENCY_TRACE(holder, "mask cleared")

/// While a bulk change holds the recomputes (adjacency_hold_begin()): the member handles (adj_handle, indexes into GLOB.adjacency_members), in the
/// order first asked, and handle -> TRUE (a handle is a number, so the set is an alist beside the ordered list). Handles, not datum slots: a member
/// the bulk change destroys frees its datum slot, which is reused by whatever is made next (an explosion's damage reports), so a held slot would
/// resolve to that unrelated datum. A member's teardown clears its adjacency handle's entry, and a reused adjacency handle names another member,
/// which a recompute only refreshes. Each member recomputes once when
/// the hold drains (adjacency_hold_drain()), instead of once per neighbour that changed: an explosion crater changes most turfs next to each other,
/// and every changed turf asked its 4-8 neighbours again (14 k recomputes for 2.3 k changed turfs in the supermatter bench).
GLOBAL_LIST(adjacency_held) //: list(num)
GLOBAL_ALIST(adjacency_held_seen) //: alist(num = num)
/// Where adjacency_hold_drain() resumes in the held list.
GLOBAL_VAR_INIT(adjacency_held_index, 1) //: num|null
/// Recomputes held and members recomputed by drains since boot (diagnostics: their ratio is the work the hold saved).
GLOBAL_VAR_INIT(adjacency_held_asks, 0) //: num|null
GLOBAL_VAR_INIT(adjacency_held_runs, 0) //: num|null

/// Starts holding neighbour recomputes for a bulk change (an explosion's resolve). The holder calls adjacency_hold_drain() until it returns TRUE.
/proc/adjacency_hold_begin() as null
	if(!GLOB.adjacency_held)
		GLOB.adjacency_held = list()
		GLOB.adjacency_held_seen = alist()
		GLOB.adjacency_held_index = 1

/// Recomputes each held member once, oldest first; a recompute asked while draining joins the list. With `tick_checked`, stops when the tick is
/// over budget and returns FALSE (call again); returns TRUE when the hold is drained and closed. `log_drain` FALSE: a caller that holds once per
/// slice of a long change (a level's teardown) logs the counts itself, once, instead of a line per drain.
/proc/adjacency_hold_drain(tick_checked = TRUE as num, log_drain = TRUE as num) as num
	var/list/held = GLOB.adjacency_held
	if(!held)
		return TRUE
	while(GLOB.adjacency_held_index <= length(held))
		var/atom/member = adjacency_member(held[GLOB.adjacency_held_index++])
		if(member)
			GLOB.adjacency_held_runs++
			var/datum/lifeform_plan/MP = lifeform_plan_of(member)
			for(var/datum/centry/MC as anything in MP.adjacencies)
				adjacency_recompute(member, MC)
		if(tick_checked && TICK_CHECK)
			return FALSE
	if(log_drain)
		log_world("ADJACENCY_HOLD: drained [length(held)] member(s); [GLOB.adjacency_held_asks] recompute(s) held, [GLOB.adjacency_held_runs] run since boot")
	GLOB.adjacency_held = null
	GLOB.adjacency_held_seen = null
	GLOB.adjacency_held_index = 1
	return TRUE

/// The live member adjacency handle `h` names now, or null (a freed handle, or a member being destroyed).
/proc/adjacency_member(h) as /atom
	var/atom/member = slot_datum(GLOB.adjacency_members[h])
	if(!member || QDELETED(member))
		return null
	if(!isatom(member) || member.adj_handle != h)
		declare_report("adjacency: handle [h] names a [member.type] that is not its member (its slot was reused without the member's teardown)")
		return null
	return member

/proc/adjacency_recompute_handles(list/changed, kind) as null
	var/list/waiting = GLOB.adjacency_pending?[kind]
	var/list/held = GLOB.adjacency_held
	for(var/h in changed)
		if(waiting)
			waiting -= h // recomputed here, with the successor in place
		if(held)
			if(GLOB.adjacency_members[h])
				GLOB.adjacency_held_asks++
				if(!GLOB.adjacency_held_seen[h])
					GLOB.adjacency_held_seen[h] = TRUE
					held += h
			continue
		var/atom/member = slot_datum(GLOB.adjacency_members[h])
		if(!member || QDELETED(member))
			continue
		if(materialization_host().batch_defer(BATCH_WORK_ADJACENCY, member))
			continue // a load batch runs: recomputed once when it closes
		var/datum/lifeform_plan/MP = lifeform_plan_of(member)
		for(var/datum/centry/MC as anything in MP.adjacencies)
			var/datum/entry/ME = MC.item
			if(ME.args["kind"] == kind)
				adjacency_recompute(member, MC)

/// The mask `holder` has now in the entry's kind: each neighbour it sees that it connects to.
/proc/adjacency_recompute(atom/holder, datum/centry/C) as null
	var/datum/entry/E = C.item
	var/connects = E.args["connects"]
	var/mask = 0
	ADJACENCY_TRACE(holder, "recompute begins")
	var/list/seen = vg_adjacency_seen(adjacency_kind_id(E.args["kind"]), holder.adj_handle)
	ADJACENCY_TRACE(holder, "recompute: neighbours read")
	for(var/i in 1 to length(seen) step 2)
		var/atom/other = slot_datum(GLOB.adjacency_members[seen[i]])
		var/bit = seen[i + 1]
		if(!other || QDELETED(other))
			continue
		if(connects && !PLANNED_CALL(holder, connects)(other, bit)) // a proc-ref slot of adjacency(): no guard
			continue
		mask |= bit
	ADJACENCY_TRACE(holder, "recompute: mask joined")
	adjacency_write(holder, C, mask)
	ADJACENCY_TRACE(holder, "recompute: mask written")

/proc/adjacency_write(atom/holder, datum/centry/C, mask as num) as null
	var/datum/entry/E = C.item
	var/into = E.args["into"]
	if(into)
		if(holder.get_var_by_name(into) == mask)
			return
		if(!holder.set_var_by_name(into, mask))
			declare_report("adjacency.dm: [holder.type].[into] refused the engine's value: it does not fit the var's declared type")
		ADJACENCY_TRACE(holder, "write: var set")
		tracked_changed(holder, into)
		ADJACENCY_TRACE(holder, "write: change published")
	var/changed = E.args["changed"]
	if(changed && !QDELETED(holder))
		PLANNED_CALL(holder, changed)(mask) // a proc-ref slot of adjacency(): no guard
		ADJACENCY_TRACE(holder, "write: changed proc ran")

/// A member moved: it is re-placed in each kind (a move off the map takes it out).
/proc/adjacency_moved(atom/movable/holder, atom/old_loc) as null
	var/datum/lifeform_plan/P = lifeform_plan_of(holder)
	for(var/datum/centry/C as anything in P.adjacencies)
		adjacency_place(holder, C)

/// The var a `when =` names was written: the member is placed or taken out.
/proc/adjacency_when_changed(atom/holder, datum/centry/C) as null
	adjacency_place(holder, C)

/// The members `holder` sees in `kind` (connected or not), as list(member = junction bit).
/proc/adjacency_seen(atom/holder, kind as text) as /list /*returns: list(/atom = num)*/
	. = list()
	if(!holder.adj_handle)
		return
	var/list/seen = vg_adjacency_seen(adjacency_kind_id(kind), holder.adj_handle)
	for(var/i in 1 to length(seen) step 2)
		var/atom/other = slot_datum(GLOB.adjacency_members[seen[i]])
		if(other)
			.[other] = seen[i + 1]

/// Recomputes every adjacency() entry of `holder` now (a change the index cannot see: a material, a flip); with `neighbours`, the members it
/// sees as well. The old update_connections(propagate) callers land here.
/proc/adjacency_refresh(atom/holder, neighbours = FALSE as num) as null
	if(!holder?.adj_handle || QDELETED(holder))
		return
	var/datum/lifeform_plan/P = lifeform_plan_of(holder)
	for(var/datum/centry/C as anything in P.adjacencies)
		adjacency_recompute(holder, C)
		if(!neighbours)
			continue
		var/datum/entry/E = C.item
		for(var/atom/other as anything in adjacency_seen(holder, E.args["kind"]))
			if(QDELETED(other))
				continue
			var/datum/lifeform_plan/OP = lifeform_plan_of(other)
			for(var/datum/centry/OC as anything in OP.adjacencies)
				var/datum/entry/OE = OC.item
				if(OE.args["kind"] == E.args["kind"])
					adjacency_recompute(other, OC)

/// A load batch closed (BATCH_WORK_ADJACENCY): each member it queued recomputes once.
/// Each member joins its neighbours as one construction step (silent construction, refresh.dm): what its joins write (its connections, the
/// icon_state and dir its look settles on) is published once when the step ends, only where a reader follows it, and its draw is queued once.
/proc/adjacency_flush_batch(list/queued /*: list(/atom) */) as null
	for(var/atom/member as anything in queued)
		if(QDELETED(member) || !member.adj_handle)
			continue
		var/reopened = GLOB.silent_construction && !(member.datum_flags & DF_CONSTRUCTING)
		if(reopened)
			member.datum_flags |= DF_CONSTRUCTING
		var/datum/lifeform_plan/P = lifeform_plan_of(member)
		for(var/datum/centry/C as anything in P.adjacencies)
			adjacency_recompute(member, C)
		if(reopened)
			GLOB.adjacency_joins_constructed++
			construction_birth(member)

/// Load-batch members whose joins ran as a construction step (adjacency_flush_batch()).
GLOBAL_VAR_INIT(adjacency_joins_constructed, 0) //: num|null

/// The BYOND directions a junction mask names: each face it holds, and each corner (NORTHEAST..SOUTHWEST) for the corner bits.
/proc/adjacency_mask_dirs(mask as num) as /list /*returns: list(num)*/
	. = list()
	for(var/dir in list(NORTH, SOUTH, EAST, WEST))
		if(mask & dir)
			. += dir
	if(mask & ADJ_JUNCTION_NE)
		. += NORTHEAST
	if(mask & ADJ_JUNCTION_NW)
		. += NORTHWEST
	if(mask & ADJ_JUNCTION_SE)
		. += SOUTHEAST
	if(mask & ADJ_JUNCTION_SW)
		. += SOUTHWEST

/// The member of `kind` that `holder` sees on the face or corner `bit` (a BYOND direction or an ADJ_JUNCTION_* bit), or null.
/proc/adjacency_member_at(atom/holder, kind as text, bit as num) as /atom
	switch(bit)
		if(NORTHEAST)
			bit = ADJ_JUNCTION_NE
		if(NORTHWEST)
			bit = ADJ_JUNCTION_NW
		if(SOUTHEAST)
			bit = ADJ_JUNCTION_SE
		if(SOUTHWEST)
			bit = ADJ_JUNCTION_SW
	var/list/seen = adjacency_seen(holder, kind)
	for(var/atom/other as anything in seen)
		if(seen[other] == bit)
			return other
	return null
