/atom/movable
	layer = OBJ_LAYER
	glide_size = 8
	appearance_flags = TILE_BOUND|PIXEL_SCALE|KEEP_TOGETHER|LONG_GLIDE

	var/anchored = FALSE as num
	var/tmp/moving_diagonally as num|null
	var/tmp/l_move_time = 0 as num
	l_move_time = 1
	var/datum/thrownthing/throwing // running: set only mid-throw
	// throw_source lives in code/datums/sparse_vars/movable_misc.dm
	// moved_recently lives in code/datums/sparse_vars/movable_misc.dm
	var/item_state = null /* Used to specify the item state for the on-mob overlays. */ //: text|null
	var/icon_scale_x = DEFAULT_ICON_SCALE_X as num // Used to scale icons up or down horizonally in update_transform().
	var/icon_scale_y = DEFAULT_ICON_SCALE_Y as num // Used to scale icons up or down vertically in update_transform().
	// icon_rotation (rotates icons in update_transform()) lives in code/datums/sparse_vars/movable_misc.dm
	var/icon_expected_width = 32 as num
	var/datum/riding/riding_datum = null
	var/movement_type = NONE as num

	// get_cloaked(src) lives in code/datums/sparse_vars/movable_misc.dm
	// cloaked_selfimage lives in code/datums/sparse_vars/movable_misc.dm
	// belly_cycles lives in code/datums/sparse_vars/movable_misc.dm
	// autotransferable (toggle for autotransfer mechanics, default TRUE) lives in code/datums/sparse_vars/movable_misc.dm
	// recursive_listeners lives in code/datums/sparse_vars/movable_misc.dm
	// listening_recursive lives in code/datums/sparse_vars/movable_misc.dm

/atom/movable/Initialize(mapload as num)
	. = ..()
	movable_instance_setup()

/// The table path (atom_type_table.dm) runs the same per-instance setup as Initialize().
/atom/movable/table_initialize()
	..()
	movable_instance_setup()

/// The per-instance part of /atom/movable/Initialize(), shared with table_initialize().
/atom/movable/proc/movable_instance_setup() as null
	PRIVATE_PROC(TRUE)
	// L3 (doc/rewrite/lifecycle.md §5): a declared `lifetime` self-arms here
	// instead of every timed-delete type calling expire()/QDEL_IN by hand.
	lifecycle_arm_lifetime()
	if(proximity_tracked)
		MOVE_COST_BEGIN(proximity_started)
		SSproximity.member_update(src)
		MOVE_COST_END(MOVE_COST_PROXIMITY, proximity_started)

	emissive_blocker_attach()

	if(opacity)
		start_blocking_light()
	if(icon_scale_x != DEFAULT_ICON_SCALE_X || icon_scale_y != DEFAULT_ICON_SCALE_Y || STATE_PEEK(src, movable_misc, icon_rotation) != DEFAULT_ICON_ROTATION)
		update_transform()
	// A movable light that is dark now (a hat with no lamp, a flashlight switched off) makes no overlay light: light_changed() makes it when the light first casts.
	// The overlay light is up to three more atoms and eight observers, and most head items and flashlights are never lit.
	if(atom_casts_light(src))
		add_movable_light()

/// World registration moved out of Initialize() (L2): radiation shielding,
/// static lighting and recursive listening reach outside the object.
/atom/movable/on_materialize()
	BOOT_PHASE_BEGIN(bp_base)
	. = ..()
	BOOT_PHASE_END(bp_base, "movable on_materialize: parent chain" + BOOT_KIND(src), src)
	BOOT_PHASE_BEGIN(bp_rad)
	if(rad_insulation != RAD_NO_INSULATION)
		RAD_SHIELDING_CHANGED(loc)
	BOOT_PHASE_END(bp_rad, "movable on_materialize: rad shielding" + BOOT_KIND(src), src)
	BOOT_PHASE_BEGIN(bp_light)
	if(atom_rules_of(src).light_system == STATIC_LIGHT)
		update_light()
	BOOT_PHASE_END(bp_light, "movable on_materialize: static light" + BOOT_KIND(src), src)
	// Unchanged from Initialize(): set_recursive_listening() is a no-op when the var is
	// already set, so this never registered anything. Destroy() clears it.
	if (STATE_PEEK(src, movable_misc, listening_recursive))
		set_recursive_listening(STATE_PEEK(src, movable_misc, listening_recursive))
	// R10 bind (doc/rewrite/rust_bindings.md §4): one call creates the Rust
	// entity and every component this type declares (vg_gas, and future
	// vg_power/vg_heat/...), from the init_* values and the current inputs.
	// Last, so registries and signals this atom's inputs might read (e.g.
	// REGISTRY_MACHINES via join_registries() in the base on_materialize())
	// are already in place.
	BOOT_PHASE_BEGIN(bp_vg)
	vg_bind()
	if(vg_entity)
		SSvg.register(src)
	BOOT_PHASE_END(bp_vg, "movable on_materialize: vg_bind" + BOOT_KIND(src), src)

/atom/movable/on_dematerialize()
	// R10 unbind. J1's pre_destroy() is the design's intended call site
	// (rust_bindings.md §4); it has not landed yet (rewrite/ledger-joint).
	// Until it does, this is the earliest guaranteed point every Destroy()
	// path reaches (mirrors how L3's leave_registries() piggybacks on the
	// same hook, __defines/misc.dm). Move this single call into pre_destroy()
	// when J1 lands; do not add a second unbind mechanism.
	if(vg_entity)
		var/datum/destroy_batch/batch = GLOB.destroy_batch
		if(batch?.doomed[src])
			// Batched destroy: one pass over SSvg.bound and one unbind call at the end. Only the handle is queued (a number): SSvg's own
			// entity table still names the mover under it until the flush resolves it (SSvg.unregister_entities()).
			batch.unbind_entities += vg_entity
		else
			SSvg.unregister(src)
			vg_entity_unbind(vg_entity)
		vg_entity = 0
	if(rad_insulation != RAD_NO_INSULATION)
		RAD_SHIELDING_CHANGED(loc)
	if(atom_rules_of(src).light_system == STATIC_LIGHT && light)
		rel_clear(src, nameof(light))
	return ..()

/atom/movable/Destroy()
	// L1 (doc/rewrite/lifecycle.md §2): contents already went where each
	// slot's declared policy said, in the destroy transaction's phase 3
	// (destroy_transaction() -> lifecycle_resolve_contents()), before
	// Destroy() ever runs. Nothing decides that here any more; phase 3 itself
	// checks that it released them (lifecycle_check_released()).
	emissive_blocker_detach()
	client_flat_light_drop(src)
	// Leave the turf's opacity_sources while loc is still valid.
	stop_blocking_light()
	. = ..()

	// Any mobs buckled to us were already unbuckled in the destroy
	// transaction's phase 5 teardown, before Destroy() ran: the buckled_to
	// relation (code/engine/library.dm) unlinks its edges -- and runs its
	// on_unlink() cleanup -- for both ends of a deleted entity automatically.

	// Snapshot: each member's Destroy() pulls it out of contents mid-iteration
	// (moveToNullspace), which makes DM's for-in skip members — skipped ones
	// never run Destroy() and keep a loc ref to this deleted container.
	for(var/atom/movable/AM in contents.Copy())
		ended_with(AM, src)
	clear_containment_ledger()

	moveToNullspace()

	vis_clear(src)
	for(var/atom/movable/A as anything in vis_locs)
		vis_remove(A, src)
	client_images_drop_for(src) // the images riding on it leave every client (relations proposal D11)

	var/atom/movable/pulledby = src?.pulled_by_mob()
	if(pulledby)
		pulledby.release_pull()

	stop_orbit()
	STATE_REF_SET(src, movable_misc, throw_source, null)
	rel_clear(src, nameof(riding_datum))
	set_recursive_listening(NON_LISTENING_ATOM)

////////////////////////////////////////
// Pure prediction, repeated after Exit and Enter in case a callback changed the seam.
/atom/movable/proc/grid_admission(turf/oldloc, turf/newloc, direct as num) /*returns: num|/turf*/
	return flight_grid_crossing(departure = oldloc, arrival = newloc, direction = direct)

/atom/movable/Move(atom/newloc, direct = 0 as num, movetime as num)
	// Didn't pass enough info
	if(!loc || !newloc)
		return FALSE

	MOVE_COST_BEGIN(move_started)
	var/datum/act/pre_move/step = ACT_ATTEMPT(src, pre_move, direct, newloc)
	if(ACT_REFUSED_BY(step))
		return FALSE
	act_cancel(step)

	// Store this early before we might move, it's used several places
	var/atom/oldloc = loc

	var/arrival_axis = 0
	// If we're not moving to the same spot (why? does that even happen?)
	if(loc != newloc)
		// Continuous exterior space (opt-in; code/world/systems/mapping_exterior.dm): a step whose next cell lies past a backing seam is
		// resolved through the spatial mapping first, so the mover takes one ordinary step onto the real cell and never stands on a seam.
		// With no live route the list is empty and nothing here runs.
		var/exterior_seam = FALSE
		if(length(GLOB.exterior_route_levels) && isturf(oldloc) && isturf(newloc))
			var/seam = exterior_step_target(src, oldloc, newloc, direct)
			if(seam == EXTERIOR_STEP_REFUSED)
				return FALSE // its page is requested and the step kept: it resumes when the page is resident
			if(islist(seam))
				var/list/through = seam
				newloc = through[1]
				direct = through[2]
				exterior_seam = TRUE
		if(!direct)
			direct = get_dir(oldloc, newloc)
		var/single_step = IS_CARDINAL(direct)
		if(!exterior_seam && isturf(oldloc) && isturf(newloc) && SHUTTLE_GRIDS_ENABLED)
			var/axis = grid_admission(oldloc, newloc, direct)
			if(!isnull(axis))
				if(!axis)
					return FALSE
				arrival_axis = axis
				single_step = TRUE
		if(single_step)
			// Track our failure if any in this value
			. = TRUE

			// Face the direction of movement
			set_dir(direct)

			// Check to make sure we can leave
			if(!loc.Exit(src, newloc))
				. = FALSE

			// Check to make sure we can enter, if we haven't already failed
			if(. && !newloc.Enter(src, src.loc))
				. = FALSE

			// Check to make sure if we're multi-tile we can move, if we haven't already failed
			if(. && !check_multi_tile_move_density_dir(direct, locs))
				. = FALSE

			// Enter/Exit can redirect us, close a hatch or move the deck.
			if(. && (loc != oldloc || (arrival_axis && grid_admission(oldloc, newloc, direct) != arrival_axis)))
				. = FALSE

			// Definitely moving if you enter this, no failures so far
			if(. && locs.len <= 1)	// We're not a multi-tile object.
				var/area/oldarea = get_area(oldloc)
				var/area/newarea = get_area(newloc)
				var/old_z = get_z(oldloc)
				var/dest_z = get_z(newloc)

				// Do The Move
				if(movetime)
					glide_for(movetime) // First attempt, lets let the diag do it.
				loc = newloc // ALLOW(containment): Move()'s own commit point (the ledger is only on holders, a turf-to-turf step)
				. = TRUE

				// So objects can be informed of z-level changes
				if (old_z != dest_z)
					onTransitZ(old_z, dest_z)

				// We don't call parent so we are calling this for byond
				oldloc.Exited(src, newloc)
				if(oldarea != newarea)
					oldarea.Exited(src, newloc)

				// Multi-tile objects can't reach here, otherwise you'd need to avoid uncrossing yourself
				for(var/atom/movable/thing as anything in oldloc)
					// We don't call parent so we are calling this for byond
					thing.Uncrossed(src)

				// We don't call parent so we are calling this for byond
				newloc.Entered(src, oldloc)
				if(oldarea != newarea)
					newarea.Entered(src, oldloc)

				// Multi-tile objects can't reach here, otherwise you'd need to avoid uncrossing yourself
				// ALLOW(spatial): Move() hot path, raw Crossed loop avoids a list copy per step
				for(var/atom/movable/thing as anything in loc)
					// The mover is in loc now: it does not cross itself (BYOND's own Crossed never names the mover, nor does doMove()).
					if(thing == src)
						continue
					// We don't call parent so we are calling this for byond
					thing.Crossed(src, oldloc)

			// We're a multi-tile object (multiple locs)
			else if(. && newloc)
				. = doMove(newloc)

		//Diagonal move, split it into GLOB.cardinal moves
		else
			moving_diagonally = FIRST_DIAG_STEP
			var/first_step_dir
			// The `&& moving_diagonally` checks are so that a forceMove taking
			// place due to a Crossed, Bumped, etc. call will interrupt
			// the second half of the diagonal movement, or the second attempt
			// at a first half if step() fails because we hit something.
			glide_for(movetime * SQRT_2)
			if (direct & NORTH)
				if (direct & EAST)
					if (step(src, NORTH) && moving_diagonally)
						first_step_dir = NORTH
						moving_diagonally = SECOND_DIAG_STEP
						. = step(src, EAST)
					else if (moving_diagonally && step(src, EAST))
						first_step_dir = EAST
						moving_diagonally = SECOND_DIAG_STEP
						. = step(src, NORTH)
				else if (direct & WEST)
					if (step(src, NORTH) && moving_diagonally)
						first_step_dir = NORTH
						moving_diagonally = SECOND_DIAG_STEP
						. = step(src, WEST)
					else if (moving_diagonally && step(src, WEST))
						first_step_dir = WEST
						moving_diagonally = SECOND_DIAG_STEP
						. = step(src, NORTH)
			else if (direct & SOUTH)
				if (direct & EAST)
					if (step(src, SOUTH) && moving_diagonally)
						first_step_dir = SOUTH
						moving_diagonally = SECOND_DIAG_STEP
						. = step(src, EAST)
					else if (moving_diagonally && step(src, EAST))
						first_step_dir = EAST
						moving_diagonally = SECOND_DIAG_STEP
						. = step(src, SOUTH)
				else if (direct & WEST)
					if (step(src, SOUTH) && moving_diagonally)
						first_step_dir = SOUTH
						moving_diagonally = SECOND_DIAG_STEP
						. = step(src, WEST)
					else if (moving_diagonally && step(src, WEST))
						first_step_dir = WEST
						moving_diagonally = SECOND_DIAG_STEP
						. = step(src, SOUTH)
			// If we failed, turn to face the direction of the first step at least
			if(!. && moving_diagonally == SECOND_DIAG_STEP)
				set_dir(first_step_dir)
			// Done, regardless!
			moving_diagonally = 0
			// We return because step above will call Move() and we don't want to do shenanigans back in here again
			return

	else if(!loc || (loc == oldloc))
		STATE_SET(src, movement_log, last_move, 0)
		return

	MOVE_COST_END(MOVE_COST_MOVE, move_started)
	// If we moved, call Moved() on ourselves
	if(.)
		// The next automatic step and movement notices use the destination
		// axes, even for drift, pulling or other moves without a client.
		if(loc == newloc && arrival_axis && arrival_axis != direct)
			direct = arrival_axis
			set_dir(direct)
			if(ismob(src))
				var/mob/traveller = src
				if(STATE_PEEK(traveller, mob_misc, inertia_dir))
					STATE_SET(traveller, mob_misc, inertia_dir, direct)
		MOVE_COST_BEGIN(moved_started)
		Moved(oldloc, direct, FALSE, movetime ? movetime : MOVE_GLIDE_CALC(glide_size, moving_diagonally) )
		MOVE_COST_END(MOVE_COST_MOVED, moved_started)

	// Update timers/cooldown stuff
	STAMP(src, l_move_time, CLOCK_WORLD)
	STATE_SET(src, movement_log, last_move, direct) // The direction you last moved
	// set_dir(direct) //Don't think this is necessary

///Called after a successful Move(). By this point, we've already moved
/atom/movable/proc/Moved(atom/old_loc, direction as num, forced = FALSE as num, movetime as num) as num
	// BYOND turns a mover natively on Move(), bypassing set_dir(): publish the dir a drawn atom now shows, only when it changed.
	if((rx?.look_key || rel_watchers) && dir != rx?.look_seen_dir)
		rx_of(src).look_seen_dir = dir
		tracked_changed(src, nameof(dir))
	MOVE_COST_BEGIN(notices_started)
	if(STATE_PEEK(src, movable_misc, blocks_light))
		MOVE_COST_BEGIN(blocking_started)
		light_blocking_moved(old_loc)
		move_cost_listener(blocking_started, "light blocking", "moved", "light_blocking_moved", src)
	if(WANTS(src, /datum/notice/moved))
		PUBLISH(src, move, old_loc = old_loc, direction = direction, forced = forced)
	// A window watching this thing as its host re-checks its status (code/modules/tgui/ui_status.dm); nobody else reads this key.
	if(rx?.observed)
		MOVE_COST_BEGIN(loc_change_started)
		PUBLISH_CHANGE(src, ATOM_KEY_LOC)
		move_cost_listener(loc_change_started, "key change", "loc", "publish_key_changed", src)
	MOVE_COST_END(MOVE_COST_NOTICES, notices_started)
	loc_changed(old_loc)
	// Covers Destroy() too, which moves to nullspace.
	if(rad_insulation != RAD_NO_INSULATION)
		RAD_SHIELDING_CHANGED(old_loc)
		RAD_SHIELDING_CHANGED(loc)
	// Handle any buckled mobs on this movable
	if(has_buckled_mobs())
		handle_buckled_mob_movement(old_loc, direction, movetime)
	if(riding_datum)
		riding_datum.handle_vehicle_layer()
		riding_datum.handle_vehicle_offsets()
	MOVE_COST_BEGIN(lights_started)
	for (var/datum/light_source/light as anything in light_sources) // Cycle through the light sources on this atom and tell them to update.
		light.source_atom.update_light()
	MOVE_COST_END(MOVE_COST_LIGHTS, lights_started)
	MOVE_COST_BEGIN(heat_started)
	if(!isnull(heat_body))
		heat_recouple()
	if(GLOB.heat_followers_of[src])
		heat_followers_moved(src)
	MOVE_COST_END(MOVE_COST_HEAT, heat_started)
	if(proximity_tracked)
		SSproximity.member_update(src)
	MOVE_COST_BEGIN(gaze_started)
	if(length(GLOB.gaze_anchors))
		gaze_anchor_moved(src) // it may carry a client's eye or mob
	MOVE_COST_END(MOVE_COST_INTEREST, gaze_started)
	if(lifeform_moves)
		MOVE_COST_BEGIN(lifeform_started)
		lifeform_moved(src, old_loc) // registry(by = REG_Z | REG_AREA) and adjacency() (code/engine/lifeforms/)
		MOVE_COST_END(MOVE_COST_LIFEFORM, lifeform_started)
	return TRUE

/mob/Moved(atom/old_loc, direction as num, forced as num, movetime as num)
	. = ..()
	// One publish; it returns before any turf lookup while nothing is subscribed (Q12).
	if(GLOB.mob_chunk_watches || (client && GLOB.player_chunk_watches) || length(GLOB.mob_chunks))
		MOVE_COST_BEGIN(publish_started)
		publish_mob_move(old_loc, src, !!client)
		MOVE_COST_END(MOVE_COST_MOB_PUBLISH, publish_started)
	//If we return focus to our own mob, but we are still inside something with an inherent remote view. Restart it.
	if(client)
		MOVE_COST_BEGIN(eye_started)
		restore_remote_views()
		SSproximity.eye_update(client)
		MOVE_COST_END(MOVE_COST_EYE, eye_started)

/atom/movable/set_dir(newdir as num)
	. = ..(newdir)
	if(rx?.look_key || rel_watchers)
		rx_of(src).look_seen_dir = dir
	if(riding_datum)
		riding_datum.handle_vehicle_offsets()

/atom/movable/relaymove(mob/user, direction as num)
	. = ..()
	if(riding_datum)
		riding_datum.handle_ride(user, direction)

// Make sure you know what you're doing if you call this, this is intended to only be called by byond directly.
// You probably want CanPass()
/atom/movable/Cross(atom/movable/AM)
	var/datum/act/cross/crossing = ACT_ATTEMPT(src, cross, AM)
	if(ACT_REFUSED_BY(crossing))
		return FALSE
	act_done(crossing)
	return CanPass(AM, loc)

/atom/movable/CanPass(atom/movable/mover, turf/target)
	. = ..()
	if(locs && locs.len >= 2)	// If something is standing on top of us, let them pass.
		if(mover.loc in locs)
			. = TRUE
	return .

/// From base of atom/movable/Bump(): (/atom)
ACTION(movable_bump, atom/bumped_into, FIXED, notice = /datum/notice/movable_bump)

/atom/movable/Bump(atom/A)
	if(!A)
		CRASH("Bump was called with no argument.")
	. = ..()
	if(!QDELETED(throwing))
		throwing.finalize(hit = TRUE, t_target = A)
		if(QDELETED(A))
			return

	PUBLISH(src, movable_bump, bumped_into = A)

	bump_into(A)

/// The bump action (doc/rewrite/final_api.html, section 8 "World actions"): `src` walked into `A`. The one emitter of /datum/act/bump: the
/// action runs on the bumped atom, whose hooks (extend(/datum/act/bump, ...), on_notice(/datum/notice/bumped, ...)) answer it; a refused or
/// taken-over bump stops there.
/atom/movable/proc/bump_into(atom/A) as null
	var/datum/act/bump/B = ACT_ATTEMPT(A, bump, src, A, get_dir(src, A))
	if(ACT_REFUSED_BY(B))
		return
	act_done(B)
	if(QDELETED(A))
		return
	STATE_SET(A, cooldowns, last_bumped, TIME_NOW(CLOCK_WORLD, A))

/atom/movable/proc/forceMove(atom/destination, direction as num, movetime as num) as num
	. = FALSE
	if(destination)
		. = doMove(destination, direction, movetime)
	else
		CRASH("No valid destination passed into forceMove")

/atom/movable/proc/moveToNullspace() as num
	return doMove(null)

/atom/movable/proc/doMove(atom/destination, direction as num, movetime as num) as num
	var/atom/oldloc = loc
	var/area/old_area = get_area(oldloc)
	var/same_loc = oldloc == destination

	if(destination)
		var/area/destarea = get_area(destination)

		// J5: the before-hook, right before the loc write. Gated on one var
		// test, so an unhooked mover (almost everything) pays nothing.
		if(containment_move_flags())
			move_hooks_dispatch(TRUE)

		// Do The Move
		glide_for(movetime)
		STATE_SET(src, movement_log, last_move, isnull(direction) ? 0 : direction)
		loc = destination // ALLOW(containment): doMove()'s commit point; note_exit/note_enter follow
		// The containment ledger's commit point: account for the move before
		// anything else can react to it.
		if(!same_loc)
			var/datum/ledger/departing = oldloc?.containment_ledger()
			if(departing && !isturf(destination) && destination.containment_ledger() && !QDELING(src) && !GLOB.state_batch_depth)
				// Publish only after both ledgers agree. Slot hooks still run in order.
				state_batch(src, PROC_REF(commit_slot_move), list(departing, destination), TRUE)
			else if(departing)
				commit_slot_move(departing, destination)
			else
				var/datum/ledger/entered = destination.containment_ledger()
				if(entered)
					entered.note_enter(src)
				else if(!isturf(destination))
					ledger_for_arrival(destination) // initial sync adopts the arrival

		// J5: the after-hook, right after note_enter(), before Exited()/
		// Uncrossed(). Not run for a same-loc "move" (nothing left or entered).
		if(containment_move_flags() && !same_loc)
			move_hooks_dispatch(FALSE)

		// Unset this in case it was set in some other proc. We're no longer moving diagonally for sure.
		moving_diagonally = 0

		// We are moving to a different loc
		if(!same_loc)
			// Not moving out of nullspace
			if(oldloc)
				oldloc.Exited(src, destination)
				// If it's not the same area, Exited() it
				if(old_area && old_area != destarea)
					old_area.Exited(src, destination)

			// Uncross everything where we left
			for(var/atom/movable/AM as anything in oldloc)
				if(AM == src)
					continue
				AM.Uncrossed(src)
				if(loc != destination) // Uncrossed() triggered a separate movement
					return

			// Information about turf and z-levels for source and dest collected
			var/turf/oldturf = get_turf(oldloc)
			var/turf/destturf = get_turf(destination)
			var/old_z = (oldturf ? oldturf.z : null)
			var/dest_z = (destturf ? destturf.z : null)

			// So objects can be informed of z-level changes
			if (old_z != dest_z)
				onTransitZ(old_z, dest_z)

			// Destination atom Entered
			destination.Entered(src, oldloc)

			// Entered() the new area if it's not the same area
			if(destarea && old_area != destarea)
				destarea.Entered(src, oldloc)

			// We ignore ourselves because if we're multi-tile we might be in both old and new locs
			for(var/atom/movable/AM as anything in destination)
				if(AM == src)
					continue
				AM.Crossed(src, oldloc)
				if(loc != destination) // Crossed triggered a separate movement
					return

			// Call our thingy to inform everyone we moved
			Moved(oldloc, NONE, TRUE)

		// The pulling relation's holds_while = in_range(1) (code/engine/library.dm)
		// unlinks pulling/pulledby on its own once the live scheduler re-checks
		// it, replacing the hand-rolled distance/z check that used to live here.

		// We moved
		return TRUE

	//If no destination, move the atom into nullspace (don't do this unless you know what you're doing)
	else if(oldloc)
		// J5: the before-hook still runs on a deletion move (there is no
		// "after" -- nothing to settle into), so clocks settle and cancel
		// instead of being silently dropped by moveToNullspace().
		if(containment_move_flags())
			move_hooks_dispatch(TRUE)
		loc = null // ALLOW(containment): doMove()'s nullspace commit point; note_exit follows
		oldloc.containment_ledger()?.note_exit(src)
		loc_changed(oldloc)

		// Uncross everything where we left (no multitile safety like above because we are definitely not still there)
		for(var/atom/movable/AM as anything in oldloc)
			AM.Uncrossed(src)

		// Exited() our loc and area
		oldloc.Exited(src, null)
		if(old_area)
			old_area.Exited(src, null)

		// Leaving the map is a z-level change like any other.
		var/turf/oldturf = get_turf(oldloc)
		if(oldturf)
			onTransitZ(oldturf.z, null)

		// We moved
		return TRUE

/// The container hop's publisher (doc/rewrite/final_api.html section 7, "Hop kinds"): this thing's `loc` changed, at the one place every move ends
/// (Moved(), and doMove() into nullspace). What reads `loc`, or a var of what the thing is in (`loc.lit`), hears it through the path a relation
/// write takes: the stat layer re-attaches the thing to its new container's readers (stat_hop_attach), derived() entries and on_change() hooks that
/// read it re-evaluate, a pending operation re-resolves its watched pairs. Nothing runs while nothing reads `loc`.
/atom/movable/proc/loc_changed(atom/old_loc) as null
	MOVE_COST_BEGIN(reads_started)
	if(GLOB.stat_input_keys?[nameof(loc)] || GLOB.derived_read_vars?[nameof(loc)] || (length(GLOB.generated_reads_table) && READERS(src, nameof(loc))))
		own_field_changed(src, nameof(loc))
	MOVE_COST_END(MOVE_COST_LOC_READS, reads_started)
	// A draw that reads `loc` (a syringe drawn upright in a case) redraws: the plan names it, and no reaction or stat has to read it for the look to follow the move.
	MOVE_COST_BEGIN(draw_started)
	if(plan_bits(src, nameof(loc)) & PLAN_DRAW)
		tracked_changed(src, nameof(loc))
	MOVE_COST_END(MOVE_COST_LOC_DRAW, draw_started)
	// The turf and area hops: what reads get_turf(src).x or get_area(src).x, here or on anything inside this (refs/hops.dm).
	MOVE_COST_BEGIN(hops_started)
	hop_moved(src, old_loc)
	MOVE_COST_END(MOVE_COST_HOPS, hops_started)

/// From base of atom/movable/on_changed_z_level(): (turf/old_turf, turf/new_turf, same_z_layer)
ACTION(movable_z_changed, old_z as num, new_z as num, FIXED, notice = /datum/notice/movable_z_changed)

/atom/movable/proc/onTransitZ(old_z as num,new_z as num) as null
	PUBLISH(src, movable_z_changed, old_z = old_z, new_z = new_z)
	for(var/atom/movable/AM as anything in contents_of(src)) // Notify contents of Z-transition. This can be overridden IF we know the items contents do not care.
		AM.onTransitZ(old_z,new_z)

/atom/movable/proc/reset_glide_size() as null
	glide_size = initial(glide_size)

/// Anchors or frees it. Anchored is a tracked base var (G8): this is its only writer. A change publishes
/// nameof(anchored) to its readers.
/atom/movable/proc/set_anchored(state as num) as num
	if(anchored == state)
		return FALSE
	anchored = state
	tracked_changed(src, nameof(anchored))
	return TRUE
SETTER(/atom/movable, anchored)

/atom/movable/proc/glide_for(movetime as num) as null
	if(movetime)
		glide_size = WORLD_ICON_SIZE/max(DS2TICKS(movetime), 1)
		// Keyed: a step that begins as the last one's delay runs out replaces its pending reset, which would otherwise fire during the new step and snap its glide to the
		// default (a held key steps at the previous deadline, with input before timers, so a crawl step jumped).
		after(src, movetime, PROC_REF(reset_glide_size), key = "reset_glide")
	else
		glide_size = initial(glide_size)

/////////////////////////////////////////////////////////////////

/// From base of atom/movable/throw_impact() after confirming a hit: (/atom/hit_atom, /datum/thrownthing/throwingdatum)
ACTION(movable_impact, atom/hit_atom, datum/throwingdatum, FIXED, notice = /datum/notice/movable_impact)

//called when src is thrown into hit_atom
/atom/movable/proc/throw_impact(atom/hit_atom, datum/thrownthing/throwingdatum) as num
	PUBLISH(src, movable_impact, hit_atom = hit_atom, throwingdatum = throwingdatum)
	if(isliving(hit_atom))
		var/mob/living/M = hit_atom
		if(M?.buckled_to() == src)
			return // Don't hit the thing we're buckled to.
		M.hitby(src, throwingdatum)

	else if(isobj(hit_atom))
		var/obj/O = hit_atom
		if(!O.anchored)
			step(O, STATE_PEEK(src, movement_log, last_move))
		O.hitby(src, throwingdatum)

	else if(isturf(hit_atom))
		var/turf/T = hit_atom
		T.hitby(src, throwingdatum)

/atom/movable/proc/throw_at(atom/target, range as num, speed as num, mob/thrower, spin = TRUE as num, then /*: /proc|text */ = null, datum/then_owner = null, list/then_with /*: list(/datum|num|text|path|list(json)) */ = null) as num //If this returns FALSE then then_owner.then() will not be called.
	PROC_SLOT(then)
	. = TRUE
	// Another level is out of reach, unless an exterior route holds both on one deck (a throw across a page seam: mapping_exterior.dm).
	if (!target || speed <= 0 || QDELETED(src) || (target.z != src.z && !exterior_frame_delta(src, target)))
		return FALSE

	var/atom/movable/pulledby = src?.pulled_by_mob()
	if (pulledby)
		pulledby.release_pull()

	var/real_force = 0
	if(isitem(src))
		var/obj/item/thrown_item = src
		real_force = thrown_of(thrown_item).force

	var/datum/thrownthing/TT = new(src, target, dir, range, speed, thrower, FALSE, real_force, FALSE, then, then_owner, then_with)
	rel_set(src, nameof(throwing), TT)

	set_pixel_z(0)
	if(spin && motion_of(src).does_spin)
		SpinAnimation(4,1)

	SSthrow_steps.kernel_join(TT) // code/datums/thrownthing.dm

//Overlays
/atom/movable/overlay
	var/atom/master = null
	anchored = TRUE

// An overlay passes touches and items on to what it overlays.
CAPABILITIES(/atom/movable/overlay)
	op("pass_touch", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), then(PROC_REF(overlay_pass_touch)))
	op("pass_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 2), then(PROC_REF(overlay_pass_item)))
	ref_one(nameof(master))

/atom/movable/overlay/proc/overlay_pass_touch(datum/act/op/A) as num
	var/mob/user = A.actor
	if(master)
		master.attack_hand(user)
	return OP_OK

/atom/movable/overlay/proc/overlay_pass_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(master)
		return master.attackby(W, user) ? OP_OK : OP_PASS
	return OP_OK

/atom/movable/proc/touch_map_edge() as null
	if(z in using_map.sealed_levels)
		return

	if(using_map.use_overmap)
		overmap_spacetravel(get_turf(src), src)
		return

	var/move_to_z = src.get_transit_zlevel()
	if(move_to_z)
		var/new_z = move_to_z
		var/new_x
		var/new_y

		if(x <= TRANSITIONEDGE)
			new_x = world.maxx - TRANSITIONEDGE - 2
			new_y = rand(TRANSITIONEDGE + 2, world.maxy - TRANSITIONEDGE - 2)

		else if (x >= (world.maxx - TRANSITIONEDGE + 1))
			new_x = TRANSITIONEDGE + 1
			new_y = rand(TRANSITIONEDGE + 2, world.maxy - TRANSITIONEDGE - 2)

		else if (y <= TRANSITIONEDGE)
			new_y = world.maxy - TRANSITIONEDGE -2
			new_x = rand(TRANSITIONEDGE + 2, world.maxx - TRANSITIONEDGE - 2)

		else if (y >= (world.maxy - TRANSITIONEDGE + 1))
			new_y = TRANSITIONEDGE + 1
			new_x = rand(TRANSITIONEDGE + 2, world.maxx - TRANSITIONEDGE - 2)

		if(SSticker && istype(ticker_mode(), /datum/game_mode/nuclear)) //only really care if the game mode is nuclear
			var/datum/game_mode/nuclear/G = ticker_mode()
			G.check_nuke_disks()

		var/turf/T = locate(new_x, new_y, new_z)
		if(istype(T))
			forceMove(T)

//by default, transition randomly to another zlevel
/atom/movable/proc/get_transit_zlevel() as num
	var/list/candidates /*: list(text = num) */ = using_map.accessible_z_levels.Copy()
	candidates.Remove("[src.z]")

	if(!candidates.len)
		return null
	return text2num(pickweight(candidates))

// Returns the current scaling of the sprite.
// Note this DOES NOT measure the height or width of the icon, but returns what number is being multiplied with to scale the icons, if any.
/atom/movable/proc/get_icon_scale_x() as num
	return icon_scale_x

/atom/movable/proc/get_icon_scale_y() as num
	return icon_scale_y

/atom/movable/proc/update_transform() as null
	var/matrix/M = matrix()
	M.Scale(icon_scale_x, icon_scale_y)
	M.Turn(STATE_PEEK(src, movable_misc, icon_rotation))
	src.transform = M

// Use this to set the object's scale.
/atom/movable/proc/adjust_scale(new_scale_x as num, new_scale_y as num) as null
	if(isnull(new_scale_y))
		new_scale_y = new_scale_x
	if(new_scale_x != 0)
		set_icon_scale_x(new_scale_x)
	if(new_scale_y != 0)
		set_icon_scale_y(new_scale_y)
	update_transform()

/atom/movable/proc/adjust_rotation(new_rotation as num) as null
	STATE_SET(src, movable_misc, icon_rotation, new_rotation)
	update_transform()

// Called when touching a lava tile.
/atom/movable/proc/lava_act() as null
	fire_act(10000, 1000)

// Procs to cloak/uncloak
/atom/movable/proc/cloak() as num
	if(!cloak_begin())
		return FALSE
	cloak_animation(1 SECOND) // cloak_finish() when it has played
	return TRUE

/// Cloaking without waiting: marks the atom cloaked and starts the fade. TRUE when it did work.
/// cloak_finish() completes it after the animation (cloak() sleeps for it; a task doesn't).
/atom/movable/proc/cloak_begin() as num
	if(get_cloaked(src))
		return FALSE
	assign_cloaked(src, TRUE)
	assign_cloaked_selfimage(src, get_cloaked_selfimage())
	return TRUE

/atom/movable/proc/cloak_finish() as null
	//Needs to be last so people can actually see the effect before we become invisible
	if(get_cloaked(src)) // Ensure we are still get_cloaked(src) after the animation delay
		set_plane(CLOAKED_PLANE)

/atom/movable/proc/uncloak() as num
	if(!get_cloaked(src))
		return FALSE
	assign_cloaked(src, FALSE)
	. = TRUE // We did work

	var/static/animation_time = 1 SECOND
	// cloaked_selfimage in component
	var/image/csi = cloaked_selfimage_of(src)
	if(csi)
		spent(csi)
		assign_cloaked_selfimage(src, null)

	//Needs to be first so people can actually see the effect, so become uninvisible first
	set_plane(initial(plane))

	//Oooooo
	uncloak_animation(animation_time)

// Animations for cloaking/uncloaking
/atom/movable/proc/cloak_animation(length = 1 SECOND as num) as null
	//Save these
	var/initial_alpha = alpha

	//Animate alpha fade
	animate(src, alpha = 0, time = length)

	//Animate a cloaking effect
	var/our_filter = filters.len+1 //Filters don't appear to have a type that can be stored in a var and accessed. This is how the DM reference does it.
	filters += filter(type="wave", x = 0, y = 16, size = 0, offset = 0, flags = WAVE_SIDEWAYS)
	animate(filters[our_filter], offset = 1, size = 8, time = length, flags = ANIMATION_PARALLEL)

	//When the animations finish
	after(src, length + 0.5 SECONDS, PROC_REF(cloak_animation_done), with = list(initial_alpha))

/atom/movable/proc/cloak_animation_done(initial_alpha as num) as null
	//Remove those
	filters -= filter(type="wave", x = 0, y = 16, size = 8, offset = 1, flags = WAVE_SIDEWAYS)

	//Back to original alpha
	set_alpha(initial_alpha)
	cloak_finish()

/atom/movable/proc/uncloak_animation(length = 1 SECOND as num) as null
	//Save these
	var/initial_alpha = alpha

	//Put us back to normal, but no alpha
	set_alpha(0)

	//Animate alpha fade up
	animate(src, alpha = initial_alpha, time = length)

	//Animate a cloaking effect
	var/our_filter = filters.len+1 //Filters don't appear to have a type that can be stored in a var and accessed. This is how the DM reference does it.
	filters += filter(type="wave", x=0, y = 16, size = 8, offset = 1, flags = WAVE_SIDEWAYS)
	animate(filters[our_filter], offset = 0, size = 0, time = length, flags = ANIMATION_PARALLEL)

	//When the animations finish
	after(src, length + 0.5 SECONDS, PROC_REF(uncloak_animation_done))

/atom/movable/proc/uncloak_animation_done() as null
	//Remove those
	filters -= filter(type="wave", x=0, y = 16, size = 0, offset = 0, flags = WAVE_SIDEWAYS)

// So get_cloaked(src) things can see themselves, if necessary
/atom/movable/proc/get_cloaked_selfimage() as /image
	var/icon/selficon = icon(icon, icon_state)
	selficon.MapColors(0,0,0, 0,0,0, 0,0,0, 1,1,1) //White
	var/image/selfimage = image(selficon)
	selfimage.color = "#0000FF"
	selfimage.alpha = 100
	selfimage.layer = initial(layer)
	selfimage.plane = initial(plane)
	image_anchor(selfimage, src)

	return selfimage

/atom/movable/proc/get_cell() as /obj/item/cell
	return

/atom/movable/proc/abstract_move(atom/new_loc) as null
	var/atom/old_loc = loc
	var/direction = get_dir(old_loc, new_loc)
	loc = new_loc // ALLOW(containment): abstract_move(): the deliberate no-Enter/Exit move primitive
	Moved(old_loc, direction, TRUE)

// Helper procs called on entering/exiting a belly. Does nothing by default, override on children for special behavior.
/atom/movable/proc/enter_belly(obj/belly/B) as null
	return

/atom/movable/proc/exit_belly(obj/belly/B) as null
	return

/atom/movable/proc/set_recursive_listening(set_to as num) as null
	var/listening = STATE_PEEK(src, movable_misc, listening_recursive)
	if (listening && !set_to)
		recursive_listeners_remove(src, src)
		if (!recursive_listeners_len(src))
			for (var/atom/movable/location as anything in get_nested_locs(src))
				recursive_listeners_remove(location, src)
	if (!listening && set_to)
		recursive_listeners_or(src, src)
		for (var/atom/movable/location as anything in get_nested_locs(src))
			recursive_listeners_or(location, src)
	STATE_SET(src, movable_misc, listening_recursive, set_to)

///Returns a list of all locations (except the area) the movable is within.
/proc/get_nested_locs(atom/movable/atom_on_location, include_turf = FALSE as num) as /list /*returns: list(/atom|/turf)*/
	. = list()
	var/atom/location = atom_on_location.loc
	var/turf/our_turf = get_turf(atom_on_location)
	while(location && location != our_turf)
		. += location
		location = location.loc
	if(our_turf && include_turf) //At this point, only the turf is left, provided it exists.
		. += our_turf

/atom/movable/Exited(atom/movable/gone, atom/new_loc)
	. = ..()

	var/list/gone_listeners = get_recursive_listeners(gone)
	if (!length(gone_listeners))
		return
	for (var/atom/movable/location as anything in get_nested_locs(src)|src)
		for(var/listener in gone_listeners)
			recursive_listeners_remove(location, listener)

/atom/movable/Entered(atom/movable/arrived, atom/old_loc)
	. = ..()

	var/list/arrived_listeners = get_recursive_listeners(arrived)
	if (!length(arrived_listeners))
		return
	for (var/atom/movable/location as anything in get_nested_locs(src)|src)
		for(var/listener in arrived_listeners)
			recursive_listeners_or(location, listener)

/atom/movable/proc/show_message(msg as text, type as num|text, alt as num|text, alt_type as num, chat_type as text) as num//Message, type of message (1 or 2), alternative message, alt message type (1 or 2)
	return

/atom/movable/vv_get_dropdown()
	. = ..()
	VV_DROPDOWN_OPTION("", "---------")
	VV_DROPDOWN_OPTION(VV_HK_GET_MOVABLE, "Get Movable")
	VV_DROPDOWN_OPTION(VV_HK_EDIT_PARTICLES, "Edit Particles")


/atom/movable/proc/vv_topic_get_movable(datum/act/op/A) as num
	var/mob/user = A.actor
	if(ismob(src)) // incase there was a client inside an object being yoinked
		var/mob/M = src
		M.reset_perspective(src) // Force reset to self before teleport
	forceMove(get_turf(user))
	return TRUE

/atom/movable/proc/vv_topic_edit_particles(datum/act/op/A) as num
	var/mob/user = A.actor
	user.client?.open_particle_editor(src)
	return TRUE


// The throw_of relation's view field: its on_unlink() clears it.

CAPABILITIES(/atom/movable)
	section(lazy_state, "Rare state, one lazy row per feature in an engine table (storage contract): airborne, cloak, movable_misc, movement_log, swarm")
	lazy_state(airborne, /datum/airborne_state)
	lazy_state(cloak, /datum/cloak_state)
	lazy_state(movable_misc, /datum/movable_misc_state)
	lazy_state(movement_log, /datum/movement_log_state)
	lazy_state(swarm, /datum/swarm_state)
	buckle_rules(movable = 0, dir = 0, lying = -1, require_restraints = 0, max_mobs = 1)
	movable_motion(throw_speed = 2, icon_height = 32, does_spin = TRUE, unacidable = TRUE)
	ref_many(nameof(swarm_members))
	ref_one(nameof(heat_fire_turf), /turf)
	owns_one(nameof(experiment_handler), /datum/experiment_handler)
	owns_one(nameof(recursive_move), /datum/recursive_move)
	owns_one(nameof(riding_datum), /datum/riding)
	owns_many(nameof(hose_connectors))
	// What a mob is buckled to, what a puller pulls, what a grab holds and what an orbiter circles: sparse pairs, because a base type takes no var for them (code/engine/declare/link_state.dm).
	// Their writers are buckle_link(), pull_link() and the grab's grab_made(); their readers are buckled_to(), buckled_mob_list(), pulling_target(), pulled_by_mob(),
	// grab_target() and grabbed_by_list() (code/engine/relation.dm).
	links(LINK_END(/mob/living, LK_BUCKLED_TO), LINK_END(/atom/movable, LK_BUCKLED_MOBS), sparse = TRUE, b_many = TRUE, holds_while = PROC_REF(link_stays_seated), a_contributes = list(STAT_BUCKLED, TRUE), a_on_unlink = TYPE_PROC_REF(/mob/living, buckle_released), b_on_unlink = PROC_REF(buckle_vacated))
	links(LINK_END(/atom/movable, LK_PULLING), LINK_END(/atom/movable, LK_PULLED_BY), sparse = TRUE, holds_while = PROC_REF(link_stays_in_pull_range), a_on_unlink = PROC_REF(pull_released))
	links(LINK_END(/atom/movable, LK_ORBITING), LINK_END(/atom, LK_ORBITERS), sparse = TRUE, b_many = TRUE, a_on_unlink = PROC_REF(orbit_released))
	links(LINK_END(/obj/item/grab, LK_GRABBING), LINK_END(/mob/living, LK_GRABBED_BY), sparse = TRUE, b_many = TRUE, a_on_other_deleted = OTHER_DELETE_ME, b_on_unlink = TYPE_PROC_REF(/mob/living, grab_released))
	// the default drag of every movable: buckle the dragged mob (code/game/objects/buckling.dm)
	op("drag_buckle", item(/mob/living), gesture(GESTURE_DRAG), priority(OP_PRIORITY_DEFAULT), label("Buckle"), when(all_of(nameof(can_buckle), nameof(drag_buckle))), then(PROC_REF(interaction_drag_buckle)))
	op("disconnect_hose", menu(inspect_only = TRUE, desc = "Quickly disconnect a hose from all machines it is attached to."), label("Disconnect Hose"), needs(req_adjacent(), req_capable(), req(PROC_REF(has_hosed_socket), fails = FAILS_HIDDEN)), asks(/datum/prompt/choice, fields = list("title" = "Socket Disconnect", "question" = "Select a target hose connector.", "choices" = computed(PROC_REF(hose_socket_choices)), "timeout" = 0), step = "socket", when_proc = PROC_REF(hose_needs_choice)), then(PROC_REF(disconnect_hose_chosen)))
	op("vv_get_movable", topic_in(VV_TOPIC, VV_HK_GET_MOVABLE), needs(req_rights(R_ADMIN)), then(PROC_REF(vv_topic_get_movable)))
	op("vv_edit_particles", topic_in(VV_TOPIC, VV_HK_EDIT_PARTICLES), needs(req_rights(R_VAREDIT)), then(PROC_REF(vv_topic_edit_particles)))
	ref_one(nameof(throwing))
