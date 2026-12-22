/mob/proc/setMoveCooldown(timeout as num) as null
	STATE_SET(src, cooldowns, next_move, max(world.time + timeout, STATE_PEEK(src, cooldowns, next_move)))

/mob/proc/checkMoveCooldown() as num
	if(COOLDOWN_TIMELEFT(cooldowns_view(src), next_move) > 0) // Inclusive deadline: moving is allowed on the tick next_move is reached.
		return FALSE // Need to wait more.
	return TRUE

/// Relative pull weight. An ordinary empty locker contributes 25 units.
/// ITEMSIZE_NO_CONTAINER is an admission flag, never a physical weight.
/obj/proc/drag_burden() as num
	var/size = clamp(w_class, ITEMSIZE_TINY, ITEMSIZE_HUGE)
	return size * size

/obj/item/drag_burden()
	. = ..()
	if(istype(src, /obj/item/stack))
		var/obj/item/stack/S = src
		. *= max(1, S.get_amount()) / max(1, S.max_amount)
	// Human movement applies worn encumbrance separately for directly pulled items.
	if(!isturf(loc))
		. += max(0, worn_factor(STAT_ITEM_ENCUMBRANCE)) * 5
	if(istype(src, /obj/item/storage))
		FOR_REAL_CONTENTS(var/obj/item/packed, src)
			. += packed.drag_burden()

/// Only physical occupants travel with the shell. Contents of bags add weight
/// but only the bag itself occupies locker cells. Crates inherit this calculation.
/obj/structure/closet/drag_burden()
	. = ..()
	var/occupied = 0
	FOR_REAL_CONTENTS(var/atom/movable/resident, src)
		if(isitem(resident) || istype(resident, /obj/structure/closet))
			var/obj/packed = resident
			. += packed.drag_burden()
		else if(isliving(resident))
			var/mob/living/body = resident
			var/weight = body.get_effective_weight()
			. += weight > 0 ? weight : 75 * body.get_effective_size(FALSE)
		else
			continue
		var/list/fp /*: list(num) */ = cell_footprint(resident)
		occupied += fp[1] * fp[2]
	. += 25 * clamp(occupied / max(1, grid_w * grid_h), 0, 1)

/mob/proc/movement_delay(oldloc /*: /atom */, direct as num) as num
	. = 0
	var/atom/movable/load = pulling_target()
	if(isliving(load))
		var/mob/living/body = load
		var/weight = body.get_effective_weight()
		. += clamp((weight > 0 ? weight / 75 : body.get_effective_size(FALSE)) * (0.2 SECONDS), 0, 0.6 SECONDS)
	else if(isobj(load))
		var/obj/cargo = load
		// Smooth saturation keeps additional cargo relevant even near capacity.
		var/load_units = cargo.drag_burden()
		. += (0.6 SECONDS) * load_units / (35 + load_units)
	if(locate_within(src, /obj/item/grab))
		. += 5

	if(lying)
		if(has_status(STAT_WEAKENED))
			. += 14			// Very slow when weakened.
		else
			. += 8

	// Movespeed delay based on movement mode
	switch(m_intent)
		if(I_RUN)
			if(has_status(STAT_DROWSY))
				. += 6
			. += CONFIG_GET(number/run_speed)
		if(I_WALK)
			. += CONFIG_GET(number/walk_speed)

/client/proc/client_dir(input as num, direction=-1 as num) as num
	return turn(input, direction*dir2angle(dir))

/client/Northeast()
	diagonal_action(NORTHEAST)
/client/Northwest()
	diagonal_action(NORTHWEST)
/client/Southeast()
	diagonal_action(SOUTHEAST)
/client/Southwest()
	// R (the throw mode key) while a cell grid piece is dragged turns the piece instead, and over an open grid with a thing in hand it turns that thing
	// before it is put down (code/content/inventory/cell_grid_input.dm).
	if(cell_grid_turn_dragged(mob) || cell_grid_turn_held(mob))
		return
	diagonal_action(SOUTHWEST)

/client/proc/diagonal_action(direction as num) as null
	var/resolved_direction = client_dir(direction, 1)
	switch(resolved_direction)
		if(NORTHEAST)
			swap_hand()
			return
		if(SOUTHEAST)
			attack_self()
			return
		if(SOUTHWEST, NORTHWEST)
			mob?.diagonal_inventory_action(resolved_direction)
			return

/// Inventory hotkeys support every living mob; nonliving mobs receive the existing refusal.
/mob/proc/diagonal_inventory_action(direction as num) as null
	var/mob/living/C = src
	if(!istype(C))
		if(direction == SOUTHWEST)
			to_chat(src, span_red("This mob type cannot throw items."))
		else if(direction == NORTHWEST)
			to_chat(src, span_red("This mob type cannot drop items."))
		return
	switch(direction)
		if(SOUTHWEST)
			C.toggle_throw_mode()
		if(NORTHWEST)
			if(!C.get_active_hand())
				if(C.pulling_target())
					C.stop_pulling()
					return
				to_chat(C, span_red("You have nothing to drop in your hand."))
				return
			// Preserve the native client's drop guard, including drops inside bellies.
			if(!isrobot(C) && C.stat == CONSCIOUS && (isturf(C.loc) || isbelly(C.loc)))
				C.drop_item()

//This gets called when you press the delete button.
/client/verb/delete_key_pressed() as null
	set hidden = 1

	if(!usr?.pulling_target())
		to_chat(usr, span_blue("You are not pulling anything."))
		return
	usr.stop_pulling()

/client/verb/swap_hand() as null
	set hidden = 1
	if(isliving(mob))
		var/mob/living/L = mob
		L.swap_hand()
	if(istype(mob,/mob/living/silicon/robot))
		var/mob/living/silicon/robot/R = mob
		R.cycle_modules()
	return



/client/verb/attack_self() as null
	set name = "Use Held Item"
	set hidden = 1
	var/mob/living/L = mob
	if(istype(L))
		L.activate_held()
	return


/// The Q key: select the left hand; with the left hand already selected, use what it holds.
/client/verb/select_left_hand() as null
	set name = "select-left-hand"
	set hidden = 1
	var/mob/living/L = mob
	if(istype(L))
		L.hand_key(TRUE)

/// The E key: select the right hand; with the right hand already selected, use what it holds.
/client/verb/select_right_hand() as null
	set name = "select-right-hand"
	set hidden = 1
	var/mob/living/L = mob
	if(istype(L))
		L.hand_key(FALSE)

/// The Use held module key (Ctrl+Z) of a cyborg: the module in use, multibelt aware.
/client/verb/robot_alt_mode() as null
	set name = "Use Held Module"
	set hidden = 1
	var/mob/living/silicon/robot/R = mob
	if(istype(R))
		R.alt_mode()
	return

/// The Holster key: holster or draw with the holster attached to the worn uniform, through the uniform's own op.
/client/verb/holster_key() as null
	set name = "Holster"
	set hidden = 1
	if(!istype(mob, /mob/living/carbon/human))
		return
	var/mob/living/carbon/human/H = mob
	var/obj/item/clothing/under/uniform = H.get_equipped_item(SLOT_ID_UNIFORM)
	if(!istype(uniform))
		return
	perform_op(H, uniform, "under_holster_verb", null, ORIGIN_HOTKEY)

/client/verb/toggle_throw_mode() as null
	set hidden = 1
	if(!istype(mob, /mob/living/carbon))
		return
	var/mob/living/carbon/C = mob
	if (!C.stat && isturf(C.loc) && !C.restrained())
		C.toggle_throw_mode()
	else
		return


/client/verb/drop_item() as num
	set hidden = 1
	if(!isrobot(mob) && mob.stat == CONSCIOUS && (isturf(mob.loc) || isbelly(mob.loc))) // dropping in bellies
		return mob.drop_item()
	return


/client/Center()
	/* No 3D movement in 2D spessman game. dir 16 is Z Up
	if (isobj(mob.loc))
		var/obj/O = mob.loc
		if (mob.canmove)
			return O.relaymove(mob, 16)
	*/
	return

/client/proc/Move_object(direct as num) as null
	var/obj/possessed = mob ? possessed_obj_of(mob) : null
	if(possessed)
		if(possessed.density)
			step(possessed, direct)
			possessed = possessed_obj_of(mob)
			if(!possessed)
				return
			possessed.set_dir(direct)
		else
			possessed.forceMove(get_step(possessed, direct))
	return

// NB: This is called for 'self movement', not for being pulled or things like that, which COULD be the case for /mob/Move
// But to be honest, A LOT OF THIS CODE should be in /mob/Move
/client/Move(n /*: /turf */, direct as num)
	// Prevents a double-datum lookup each time this is referenced
	// May seem dumb, but it's faster to look up a var on my_mob than dereferencing mob on client, then dereferencing the var on that mob
	// Having it in a var here means it's more available to look up things on. It won't speed up that second dereference, though.
	var/mob/my_mob = mob
	my_mob.input_activity() // a step is real input: it brings an AFK mob back at once

	// Nothing to do in nullspace
	if(!my_mob.loc)
		return

	// Used many times below, faster reference.
	var/atom/loc = my_mob.loc

	if(has_trait(my_mob, TRAIT_NO_TRANSFORM))
		return FALSE //This is sorta the goto stop mobs from moving trait

	// We're controlling an object which is when admins possess an object.
	if(possessed_obj_of(my_mob))
		Move_object(direct)

	// The exterior stays in world coordinates. Rotate only the player's
	// input while braced against a moving hull, never an inertial step.
	var/contact_dir = 0
	if(direct && istype(loc, /turf/space) && SHUTTLE_GRIDS_ENABLED)
		contact_dir = flight_contact_dir(tile = loc, direction = direct)
		if(contact_dir)
			direct = contact_dir
			n = get_step(loc, direct)

	// Ghosty mob movement
	if(my_mob.is_incorporeal())
		if(isobserver(my_mob)) //We're an observer! Don't worry about any more checks. Be free!
			Process_Incorpmove(direct)
			DEBUG_INPUT("--------")
			next_move_dir_add = 0	// This one I *think* exists so you can tap move and it will move even if delay isn't quite up.
			next_move_dir_sub = 0 	// I'm not really sure why next_move_dir_sub even exists.
			return
		else //We are anything BUT an observer.
			if(!my_mob.canmove || my_mob.has_status(STAT_PARALYZED) || my_mob.has_status(STAT_STUNNED))//If you want to be very restrictive, add my_mob.restrained() and it'll stop people cuffed/straight jacketed. For now, that's too restrictive for a bugfix PR.
				return
			else //Proceed like normal.
				Process_Incorpmove(direct)
				DEBUG_INPUT("--------")
				next_move_dir_add = 0
				next_move_dir_sub = 0
				return

	// We're in the middle of another move we've already decided to do
	// (the tick it began: a runtime in a move never reaches the line clearing it, and must not freeze the player for good)
	if(moving == TIME_NOW(CLOCK_WORLD))
		return 0

	// We're still cooling down from the last move
	if(!my_mob.checkMoveCooldown())
		DEBUG_INPUT("--------")
		return
	next_move_dir_add = 0	// This one I *think* exists so you can tap move and it will move even if delay isn't quite up.
	next_move_dir_sub = 0 	// I'm not really sure why next_move_dir_sub even exists.

	// Only steer a blocked stride or an approach in space. Keep get_step, reach, AI and
	// collision queries exact, and run the normal movement checks below.
	if(direct && isturf(loc) && (contact_dir || !n || (istype(loc, /turf/space) && istype(n, /turf/space))) && SHUTTLE_GRIDS_ENABLED)
		var/turf/edge = flight_walk_edge(tile = loc, direction = direct)
		if(edge)
			n = edge
			direct = get_dir(loc, edge)
	if(!n || !direct)
		return

	// If dead and we try to move in our mob, it leaves our body
	if(my_mob.stat == DEAD && isliving(my_mob) && !STATE_GET(my_mob, mob_misc, forbid_seeing_deadchat))
		my_mob.setMoveCooldown(my_mob.movement_delay(n, direct))
		my_mob.ghostize()
		return

	// If we have an eyeobj, it moves instead
	if(my_mob?.active_eye())
		return my_mob.EyeMove(n,direct)

	// This is sota the goto stop mobs from moving var (for some reason)
	if(my_mob.transforming)
		return

	if(isliving(my_mob))
		var/mob/living/L = my_mob
		if(L.is_incorporeal())//Move though walls
			Process_Incorpmove(direct)
			return

	if(Process_Grab())
		return

	// Can't move
	if(!my_mob.canmove)
		return

	// Relaymove could handle it
	var/datum/act/relay_movement/relay = ACT_ATTEMPT(my_mob, relay_movement, direct)
	if(ACT_REFUSED_BY(relay))
		return TRUE
	act_cancel(relay)

	// Can't control ourselves when drifting
	if((isspace(loc) || my_mob.lastarea?.get_gravity() == 0) && isturf(loc))
		if(!my_mob.Process_Spacemove(0))
			// Without traction, directional input still turns the body.
			// Keep inertia, an explicit facing lock and the move deadline.
			if(my_mob.canface() && !my_mob.restrained() && !my_mob.buckled_to())
				my_mob.set_dir(direct)
			return 0

	// Inside an object, tell it we moved
	if(isobj(loc) || ismob(loc))
		return loc.relaymove(my_mob, direct)

	// Can't move unless you're in the world somewhere
	if(!isturf(loc))
		return

	// Why being pulled while cuffed prevents you from moving
	if(my_mob.restrained())
		for(var/mob/M in exterior_range(my_mob, 1))
			if(M?.pulling_target() == my_mob)
				if(!M.restrained() && M.stat == 0 && M.canmove && my_mob.Adjacent(M))
					to_chat(src, span_blue("You're restrained! You can't move!"))
					my_mob.setMoveCooldown(my_mob.movement_delay()) //Prevent no-cooldown attempts at moving while restrained.
					return 0
				else
					M.stop_pulling()

	if(LAZYLEN(my_mob.pinned))
		to_chat(src, span_blue("You're pinned to a wall by [my_mob.pinned[1]]!"))
		return 0

	var/old_delay = STATE_PEEK(mob, cooldowns, next_move)

	if(istype(my_mob?.buckled_to(), /obj/vehicle) || ismob(my_mob?.buckled_to()))
		//manually set move_delay for vehicles so we don't inherit any mob movement penalties
		//specific vehicle move delays are set in code\modules\vehicles\vehicle.dm
		STATE_SET(my_mob, cooldowns, next_move, world.time)
		//drunk driving
		if(my_mob.has_status(STAT_CONFUSED) && prob(20)) //vehicles tend to keep moving in the same direction
			direct = turn(direct, pick(90, -90))
		if(ismob(my_mob?.buckled_to()))
			var/mob/M = my_mob?.buckled_to()
			if(STATE_PEEK(M, cooldowns, next_move) > STATE_PEEK(my_mob, cooldowns, next_move)) // Don't let piggyback riders move their mob IN ADDITION TO the mob moving
				return
		var/atom/movable/_tmp_buck_30 = my_mob?.buckled_to()
		return _tmp_buck_30.relaymove(my_mob,direct)

	var/total_delay = my_mob.movement_delay(n, direct)

	if(my_mob?.pulled_by_mob() || my_mob?.buckled_to()) // Wheelchair driving!
		if(isspace(loc))
			return // No wheelchair driving in space
		if(istype(my_mob?.pulled_by_mob(), /obj/structure/bed/chair/wheelchair))
			total_delay += 3
		else if(istype(my_mob?.buckled_to(), /obj/structure/bed/chair/wheelchair))
			if(ishuman(my_mob))
				var/mob/living/carbon/human/driver = my_mob
				var/obj/item/organ/external/l_hand = driver.get_organ(BP_L_HAND)
				var/obj/item/organ/external/r_hand = driver.get_organ(BP_R_HAND)
				if((!l_hand || l_hand.is_stump()) && (!r_hand || r_hand.is_stump()))
					return // No hands to drive your chair? Tough luck!
			//drunk wheelchair driving
			else if(my_mob.has_status(STAT_CONFUSED))
				switch(my_mob.m_intent)
					if(I_RUN)
						if(prob(50))
							direct = turn(direct, pick(90, -90))
					if(I_WALK)
						if(prob(25))
							direct = turn(direct, pick(90, -90))
			total_delay += 3

	// We are now going to move
	STAMP(src, moving, CLOCK_WORLD)
	var/pre_move_loc = loc

	// Confused direction randomization
	if(my_mob.has_status(STAT_CONFUSED))
		switch(my_mob.m_intent)
			if(I_RUN)
				if(prob(75))
					direct = turn(direct, pick(90, -90))
					n = get_step(my_mob, direct)
			if(I_WALK)
				if(prob(25))
					direct = turn(direct, pick(90, -90))
					n = get_step(my_mob, direct)


	var/atom/movable/my_mob_puller = my_mob?.pulled_by_mob()
	if(istype(my_mob_puller, /obj/structure/bed/chair/wheelchair))
		. = my_mob_puller.relaymove(my_mob, direct)
	else if(istype(my_mob?.buckled_to(), /obj/structure/bed/chair/wheelchair))
		var/atom/movable/_tmp_buck_31 = my_mob?.buckled_to()
		. = _tmp_buck_31.relaymove(my_mob,direct)
	else
		// MOVE_COST: this step's cost by part (code/domains/world_model/atom/move_cost.dm)
		var/turf/cost_from = get_turf(my_mob)
		var/cost_marks = GLOB.refresh_marks_raised
		var/cost_chunks = GLOB.gaze_chunks_entered
		var/cost_lights = SSlighting.pending_source_count()
		var/cost_started = move_cost_begin()
		. = my_mob.SelfMove(n, direct, total_delay)
		move_cost_end(cost_started, my_mob, cost_from, cost_marks, cost_chunks, cost_lights)

	// The same stride can be diagonal outside and cardinal on deck.
	// Resolve facing in the frame we actually reached.
	var/edge_step = FALSE
	if(my_mob.loc == n && isturf(n) && isturf(pre_move_loc) && SHUTTLE_GRIDS_ENABLED)
		var/turf/arrived = n
		var/turf/departed = pre_move_loc
		if(arrived.z != departed.z || abs(arrived.x - departed.x) > 1 || abs(arrived.y - departed.y) > 1)
			var/arrival_dir = STATE_PEEK(my_mob, movement_log, last_move)
			if(arrival_dir)
				edge_step = IS_CARDINAL(arrival_dir) || IS_CARDINAL(direct)
				direct = arrival_dir

	// If we ended up moving diagonally, increase delay.
	if(!edge_step && (direct & (direct - 1)) && mob.loc == n)
		total_delay *= SQRT_2

	//total_delay = DS2NEARESTTICK(total_delay) //Rounded to the next tick in equivalent ds
	if((TIME_NOW(CLOCK_WORLD, mob) - STATE_PEEK(mob, cooldowns, last_move_time)) < total_delay * 1.25)
		STATE_SET(mob, cooldowns, next_move, DS2NEARESTTICK(old_delay + total_delay))
	else
		STATE_SET(mob, cooldowns, next_move, DS2NEARESTTICK(world.time + total_delay))

	if(!isliving(my_mob))
		moving = 0
		return

	// If we have a grab
	var/list/grablist = my_mob.ret_grab()
	if(LAZYLEN(grablist))
		grablist -= my_mob // Just in case we're in a circular grab chain

		// It's just us and another person
		if(grablist.len == 1)
			var/mob/M = grablist[1]
			if(M && !my_mob.Adjacent(M)) //Oh no, we moved away
				M.Move(pre_move_loc, get_dir(M, pre_move_loc), total_delay) //Have them step towards where we were

		// It's a grab chain
		else
			for(var/mob/M in grablist)
				STATE_SET(my_mob, mob_misc, other_mobs, 1)
				STATE_SET(M, mob_misc, other_mobs, 1) //Has something to do with people being able or unable to pass a chain of mobs

				// Step the chained mob towards where we were, then clear the
				// pass-through flags a tick later (preserves old spawn(0)/spawn(1) timing).
				// grab_chain_step wraps the built-in Move() (no sleep; called directly).
				M.grab_chain_step(pre_move_loc, get_dir(M, pre_move_loc), total_delay)
				after(M, 1 DECISECONDS, TYPE_PROC_REF(/mob, clear_other_mobs))
				after(my_mob, 1 DECISECONDS, TYPE_PROC_REF(/mob, clear_other_mobs))

	// Update all the grabs!
	for (var/obj/item/grab/G in my_mob)
		if (G.state == GRAB_NECK)
			mob.set_dir(GLOB.reverse_dir[direct])
		G.adjust_position()
	for (var/obj/item/grab/G in my_mob?.grabbed_by_list())
		G.adjust_position()

	// We're not in the middle of a move anymore
	moving = 0
	STATE_SET(mob, cooldowns, last_move_time, TIME_NOW(CLOCK_WORLD, mob))

/mob/proc/SelfMove(turf/n, direct as num, movetime as num) as num
	return Move(n, direct, movetime)

/// Forces this mob to step toward `target` as part of a grab chain. Wraps the
/// built-in Move() so it can be referenced as a proc; calling Move()
/// on src still virtual-dispatches to this mob's Move override, exactly like the
/// old direct `M.Move(...)` call did.
/mob/proc/grab_chain_step(turf/target, dir as num, delay as num) as null
	Move(target, dir, delay)

/// Clears the grab-chain pass-through flag. Used as a deferred callback after a chain step.
/mob/proc/clear_other_mobs() as null
	STATE_SET(src, mob_misc, other_mobs, null)


//Set your incorporeal movespeed
//Important to note: world.time is always in deciseconds. Higher tickrates mean more subdivisions of world.time (20fps = 0.5, 40fps = 0.25)
/client
	var/is_leaving_belly = FALSE as num
	var/incorporeal_speed = 0.5 as num

/client/verb/set_incorporeal_speed() as null
	set hidden = TRUE // Ghost panel settings
	set name = "Set Incorporeal Speed"

	open_request(src, /datum/prompt/number, PROC_REF(incorporeal_speed_entered), answerer = usr, title = "Incorporeal movement speed", question = "Set an incorporeal movement delay between 0 (fastest) and 5 (slowest)", default = (incorporeal_speed/world.tick_lag), max_value = 5, min_value = 0, timeout = 0)

/client/proc/incorporeal_speed_entered(datum/act/request/A) as null
	if(!A.answer)
		return
	incorporeal_speed = num_or_null(A.answer.value) * world.tick_lag

///Process_Incorpmove
///Called by client/Move()
///Allows mobs to run though walls
/// Leaving a predator's belly as a ghost; any answer but yes clears the pending leave.
/datum/prompt/yes_no/leave_belly
	title = "Leave belly?"
	question = "Do you want to leave your predator's belly?"
	timeout = 0
	/// The direction the ghost pressed.
	var/dir //: num|null

/// Confirmed: the ghost moves out on the direction it pressed. Anything else clears the pending leave.
/client/proc/leave_belly_answered(datum/act/request/A) as null
	var/datum/prompt/yes_no/leave_belly/asked = A.request
	if(!A.answer?.value)
		is_leaving_belly = FALSE
		return
	is_leaving_belly = 2
	Process_Incorpmove(asked.dir)

/client/proc/Process_Incorpmove(direct as num) as num
	if(isbelly(mob.loc) && isobserver(mob))
		if(is_leaving_belly == TRUE)
			return
		if(!is_leaving_belly)
			is_leaving_belly = TRUE
			open_request(src, /datum/prompt/yes_no/leave_belly, PROC_REF(leave_belly_answered), answerer = mob, dir = direct)
			return
		is_leaving_belly = FALSE
	if(isghosttrap(mob.loc))
		return
	var/turf/mobloc = get_turf(mob)

	if(incorporeal_speed)
		var/mob/my_mob = mob
		if(!my_mob.checkMoveCooldown()) //Only bother with speed if it isn't 0
			return
		my_mob.setMoveCooldown(incorporeal_speed)

	switch(mob.incorporeal_move)
		if(1)
			var/turf/T
			if(isobserver(mob) && mobloc && SHUTTLE_GRIDS_ENABLED)
				T = flight_ghost_step(tile = mobloc, direction = direct)
				if(T)
					direct = flight_frame_dir(departure = mobloc, arrival = T, direction = direct)
			else if(length(GLOB.exterior_route_levels))
				// On an exterior route a ghost crosses page seams onto the real cell like a step, but only onto a resident page: it leases
				// nothing and stops (logged) where the next page is not resident (code/world/systems/mapping_exterior.dm).
				var/next = exterior_next_cell(mob, direct, mob, FALSE)
				T = isturf(next) ? next : null
			else
				T = get_step(mob, direct)
			if(!T)
				return
			var/area/A = T.loc	//RS Port #658
			if(mob.check_holy(T))
				to_chat(mob, span_warning("You cannot get past holy grounds while you are in this plane of existence!"))
				return
			else if(!istype(mob, /mob/observer/dead) && T.blocks_nonghost_incorporeal)
				return
			//RS Port #658 Start
			if(!check_rights_for(src, R_HOLDER))
				if(isliving(mob) && A.flag_check(AREA_BLOCK_PHASE_SHIFT))
					to_chat(mob, span_warning("Something blocks you from entering this location while phased out."))
					return
				if(isobserver(mob) && A.flag_check(AREA_BLOCK_GHOSTS) && !isbelly(mob.loc))
					to_chat(mob, span_warning("Ghosts can't enter this location."))
					var/area/our_area = mobloc.loc
					if(our_area.flag_check(AREA_BLOCK_GHOSTS) && !isbelly(mob.loc))
						var/mob/observer/dead/D = mob
						D.return_to_spawn()
					return
			mob.forceMove(T)
			mob.set_dir(direct)
			//RS Port #658 End
		if(2)
			if(prob(50))
				var/locx
				var/locy
				switch(direct)
					if(NORTH)
						locx = mobloc.x
						locy = (mobloc.y+2)
						if(locy>world.maxy)
							return
					if(SOUTH)
						locx = mobloc.x
						locy = (mobloc.y-2)
						if(locy<1)
							return
					if(EAST)
						locy = mobloc.y
						locx = (mobloc.x+2)
						if(locx>world.maxx)
							return
					if(WEST)
						locy = mobloc.y
						locx = (mobloc.x-2)
						if(locx<1)
							return
					else
						return
				var/turf/landing = locate(locx,locy,mobloc.z)
				if(length(GLOB.exterior_route_levels))
					// Two cells on through a route's page seams (exterior_get_step(): only onto resident pages).
					var/turf/first = exterior_get_step(mobloc, direct)
					landing = first ? exterior_get_step(first, direct) : null
					if(!landing)
						return
				mob.forceMove(landing)
				var/limit = 2//For only two trailing shadows.
				for(var/turf/T in (mob.z == mobloc.z ? getline(mobloc, mob.loc) : list(mobloc)))
					anim(T,mob,'icons/mob/mob.dmi',,"shadow",,mob.dir)
					limit--
					if(limit<=0)	break
			else
				anim(mobloc,mob,'icons/mob/mob.dmi',,"shadow",,mob.dir)
				mob.forceMove(length(GLOB.exterior_route_levels) ? exterior_get_step(mob, direct) : get_step(mob, direct))
			mob.set_dir(direct)

	mob.Post_Incorpmove()
	return 1

/mob/proc/Post_Incorpmove() as null
	return

/mob/proc/get_jetpack() as /obj/item
	return

///Process_Spacemove
///Called by /client/Move()
///For moving in space
///Return 1 for movement 0 for none
/mob/proc/Process_Spacemove(check_drift = 0 as num) as num

	if(is_incorporeal())
		return

	// A projected hull does not appear in oview(). Allow deliberate
	// push-off here without arresting outbound drift on the first tile.
	var/hull_grip = FALSE
	if(!check_drift && istype(loc, /turf/space) && SHUTTLE_GRIDS_ENABLED)
		hull_grip = flight_contact_dir(tile = loc, direction = NORTH)
	if(!hull_grip && !Check_Dense_Object()) //Nothing to push off of so end here
		update_floating(0)
		return 0

	update_floating(1)

	if(restrained()) //Check to see if we can do things
		return 0
	STATE_SET(src, mob_misc, inertia_dir, 0)
	return 1

/mob/proc/Check_Dense_Object() as num //checks for anything to push off in the vicinity. also handles magboots on gravity-less floors tiles

	var/dense_object = 0
	var/shoegrip
	// What is within reach: oview(1) inside one grid; beside an exterior page seam the real neighbours across it, so a hull across the seam is a
	// handhold exactly as it is mid-page (exterior_oview1(), code/world/systems/mapping_exterior.dm).
	var/list/near /*: list(/atom) */ = length(GLOB.exterior_route_levels) ? exterior_oview1(src) : oview(1, src)

	for(var/turf/turf in near)
		if(isspace(turf))
			continue

		if(istype(turf,/turf/simulated/floor)) // Floors don't count if they don't have gravity
			var/area/A = turf.loc
			if(istype(A) && A.get_gravity() == 0)
				if(shoegrip == null)
					shoegrip = Check_Shoegrip() //Shoegrip is only ever checked when a zero-gravity floor is encountered to reduce load
				if(!shoegrip)
					continue

		dense_object++
		break

	if(!dense_object && (locate_in_list(near, /obj/structure/lattice)))
		dense_object++

	if(!dense_object && (locate_in_list(near, /obj/structure/catwalk)))
		dense_object++


	//Lastly attempt to locate any dense objects we could push off of
	//TODO: If we implement objects drifing in space this needs to really push them
	//Due to a few issues only anchored and dense objects will now work.
	if(!dense_object)
		for(var/obj/O in near)
			if((O) && (O.density) && (O.anchored))
				dense_object++
				break

	return dense_object

/mob/proc/Check_Shoegrip() as num
	return 0

/mob/proc/mob_get_gravity(turf/T) as num
	return get_gravity(src, T)

/mob/proc/update_gravity() as null
	return

#define DO_MOVE(this_dir) var/final_dir = turn(this_dir, -dir2angle(dir)); Move(get_step(mob, final_dir), final_dir);

/client/verb/moveup() as null
	set name = ".moveup"
	set instant = 1
	DO_MOVE(NORTH)

/client/verb/movedown() as null
	set name = ".movedown"
	set instant = 1
	DO_MOVE(SOUTH)

/client/verb/moveright() as null
	set name = ".moveright"
	set instant = 1
	DO_MOVE(EAST)

/client/verb/moveleft() as null
	set name = ".moveleft"
	set instant = 1
	DO_MOVE(WEST)

#undef DO_MOVE


/mob/living/can_pathfinding_enter(atom/movable/actor, dir as num, datum/pathfinding/search)
	// mobs are ignored by pathfinding for now
	// in the future we'll need a way for mobs to not collide into
	// each other during cooperative AI actions
	// or even for say, mulebots moving around humans when blocked.
	return TRUE

/mob/living/can_pathfinding_exit(atom/movable/actor, dir as num, datum/pathfinding/search)
	// mobs are ignored by pathfinding for now
	// in the future we'll need a way for mobs to not collide into
	// each other during cooperative AI actions
	// or even for say, mulebots moving around humans when blocked.
	return TRUE
