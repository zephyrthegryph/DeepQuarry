/mob/CanPass(atom/movable/mover, turf/target)
	if(ismob(mover))
		var/mob/moving_mob = mover
		if ((STATE_GET(src, mob_misc, other_mobs) && STATE_GET(moving_mob, mob_misc, other_mobs)))
			return TRUE
		if(is_shifted && (abs(pixel_x) >= 8 || abs(pixel_y) >= 8))
			// they're wallflowering, let 'em through
			return TRUE
	if(istype(mover, /obj/item/projectile))
		var/obj/item/projectile/P = mover
		return !P.can_hit_target(src, P.permutated, src == P.original(), TRUE)
	return (!mover.density || !density || lying || is_incorporeal())

/mob/CanZASPass(turf/T, is_zone)
	return ATMOS_PASS_YES

/mob/living/SelfMove(turf/n, direct, movetime)
	// If on walk intent, don't willingly step into hazardous tiles.
	// Unless the walker is confused.
	if(m_intent == I_WALK && !has_status(STAT_CONFUSED))
		if(!n.is_safe_to_enter(src))
			to_chat(src, span_warning("\The [n] is dangerous to move into."))
			return FALSE // In case any code wants to know if movement happened.
	return ..() // Parent call should make the mob move.

/*one proc, four uses
swapping: if it's TRUE, the mobs are trying to switch, if FALSE, non-passive is pushing passive
default behaviour is:
	- non-passive mob passes the passive version
	- passive mob checks to see if its mob_bump_flag is in the non-passive's mob_bump_flags
	- if si, the proc returns
*/
/mob/living/proc/can_move_mob(mob/living/swapped, swapping = FALSE, passive = FALSE)
	if(!swapped)
		return TRUE
	if(!passive)
		return swapped.can_move_mob(src, swapping, TRUE)
	else
		var/context_flags = FALSE
		if(swapping)
			context_flags = movement_of(swapped).swap
		else
			context_flags = movement_of(swapped).push
		if(!movement_of(src).bump) //nothing defined, go wild
			return TRUE
		if(movement_of(src).bump & context_flags)
			return TRUE
		return FALSE

/mob/living/Bump(atom/movable/AM)
	if(now_pushing || !loc || src?.buckled_to() == AM || AM.is_incorporeal())
		return
	now_pushing = TRUE
	if (isliving(AM))
		var/mob/living/tmob = AM
		// The bump entry: our input stance, read once. tmob's posture is its combat_mode.
		var/stance = input_stance()

		//Even if we don't push/swap places, we "touched" them, so spread fire
		spreadFire(tmob)

		for(var/mob/living/M in range(tmob, 1))
			if(LAZYLEN(tmob.pinned) ||  ((M?.pulling_target() == tmob && ( tmob.restrained() && !( M.restrained() ) && M.stat == CONSCIOUS)) || locate(/obj/item/grab, LAZYLEN(tmob?.grabbed_by_list()))) )
				if ( !(world.time % 5) )
					to_chat(src, span_warning("[tmob] is restrained, you cannot push past"))
				now_pushing = FALSE
				return
			if( tmob?.pulling_target() == M && ( M.restrained() && !( tmob.restrained() ) && tmob.stat == CONSCIOUS) )
				if ( !(world.time % 5) )
					to_chat(src, span_warning("[tmob] is restraining [M], you cannot push past"))
				now_pushing = FALSE
				return

		//BubbleWrap: people in handcuffs are always switched around as if they were in help stance to prevent a person being pulled from being seperated from their puller
		var/can_swap = TRUE
		if(loc.density || tmob.loc.density)
			can_swap = FALSE
		if(can_swap)
			for(var/atom/movable/A in contents_of(loc))
				if(A == src)
					continue
				if(!A.CanPass(tmob, loc))
					can_swap = FALSE
				if(!can_swap) break
		if(can_swap)
			for(var/atom/movable/A in tmob.loc)
				if(A == tmob)
					continue
				if(!A.CanPass(src, tmob.loc))
					can_swap = FALSE
				if(!can_swap) break

		//Leaping mobs just land on the tile, no pushing, no anything.
		if(status_flags & LEAPING)
			forceMove(tmob.loc)
			set_status_flags(status_flags & ~LEAPING)
			now_pushing = FALSE
			return

		if((movement_of(tmob).always_swap || (!tmob.combat_mode || tmob.restrained()) && (stance == I_HELP || src.restrained())) && tmob.canmove && canmove && !tmob?.buckled_to() && !src?.buckled_to() && can_swap && can_move_mob(tmob, 1, 0)) // mutual brohugs all around!
			var/turf/oldloc = loc

			//check bumpnom chance, if it's a simplemob that's doing the bumping
			var/mob/living/simple_mob/srcsimp = src
			if(istype(srcsimp))
				if(srcsimp.tryBumpNom(tmob))
					now_pushing = FALSE
					return

			//if it's a simplemob being bumped, and the above didn't make them start getting bumpnommed, they get a chance to bumpnom
			var/mob/living/simple_mob/tmobsimp = tmob
			if(istype(tmobsimp))
				if(tmobsimp.tryBumpNom(src))
					now_pushing = FALSE
					return

			forceMove(tmob.loc)
			//There's nothing fetishistic about politely stepping past someone.
			// In case of micros, we don't swap positions; instead occupying the same square!
			if(handle_micro_bump_helping(tmob))
				now_pushing = FALSE
				return
			// TODO - Check if we need to do something about the slime.UpdateFeed() we are skipping below.
			tmob.forceMove(oldloc)
			now_pushing = FALSE
			return
		else if((movement_of(tmob).always_swap || (!tmob.combat_mode || tmob.restrained()) && (stance == I_HELP || src.restrained())) && canmove && can_swap && handle_micro_bump_helping(tmob))
			forceMove(tmob.loc)
			now_pushing = FALSE
			return

		if(!can_move_mob(tmob, FALSE, FALSE))
			now_pushing = FALSE
			return
		if(stance == I_HELP || src.restrained())
			now_pushing = FALSE
			return
		// Plow that nerd.
		if(ishuman(tmob))
			var/mob/living/carbon/human/H = tmob
			if(H.species.lightweight == TRUE && prob(50))
				if(H.has_mutation(HULK)) //No knocking over the hulk
					return
				act_message(src, H, others = span_warning("%U% bumps into %T%, knocking them off balance!"))
				H.status_at_least(STAT_WEAKENED, 5)
				now_pushing = FALSE
				return
			if(H.species.lightweight_light == 1 && !H.combat_mode)
				act_message(src, H, others = span_warning("%U% bumps into %T%, knocking them off balance!"))
				H.status_at_least(STAT_WEAKENED, 5)
				now_pushing = FALSE
				return
		// Handle grabbing, stomping, and such of micros!
		if(pref_allowed(src, tmob, PREF_STEP))
			if(handle_micro_bump_other(tmob, 0, stance)) return
		else
			if(handle_micro_bump_other(tmob, 1, stance)) return
		if(ishuman(tmob) && (tmob.has_mutation(FAT)))
			if(prob(40) && !(src.has_mutation(FAT)))
				to_chat(src, span_danger("You fail to push [tmob]'s fat ass out of the way."), type = MESSAGE_TYPE_WARNING)
				now_pushing = FALSE
				return
		if(tmob.get_equipped_item(SLOT_ID_HAND_R) && istype(tmob.get_equipped_item(SLOT_ID_HAND_R), /obj/item/shield/riot))
			if(prob(99))
				now_pushing = FALSE
				return
		if(tmob.get_equipped_item(SLOT_ID_HAND_L) && istype(tmob.get_equipped_item(SLOT_ID_HAND_L), /obj/item/shield/riot))
			if(prob(99))
				now_pushing = FALSE
				return
		if(!(tmob.status_flags & CANPUSH))
			now_pushing = FALSE
			return

		tmob.note_assailant(src)

	now_pushing = FALSE
	. = ..()
	if (!istype(AM, /atom/movable) || AM.anchored)
		if(((has_status(STAT_CONFUSED) || is_blind()) && stat == CONSCIOUS && prob(50) && m_intent==I_RUN) || src.flying)
			AM.stumble_into(src)
		return
	if (!now_pushing)
		if(isobj(AM))
			var/obj/I = AM
			if(!movement_of(src).pull_size || movement_of(src).pull_size < I.w_class)
				return
		now_pushing = TRUE

		var/t = get_dir(src, AM)
		if (istype(AM, /obj/structure/window))
			for(var/obj/structure/window/win in get_step(AM,t))
				now_pushing = FALSE
				return

		var/turf/T = AM.loc
		var/turf/T2 = get_step(AM,t)
		if(!T2) // Map edge
			now_pushing = FALSE
			return
		var/move_time = movement_delay(loc, t)
		move_time = DS2NEARESTTICK(move_time)
		if(AM.Move(T2, t, move_time))
			Move(T, t, move_time)

		var/mob/living/carbon/human/pushed_human = ishuman(AM) ? AM : null
		if(pushed_human?.grabbed_by_list())
			for(var/obj/item/grab/G in pushed_human.grabbed_by_list())
				step(G?.grab_assailant(), get_dir(G?.grab_assailant(), AM))
				G.adjust_position()
		now_pushing = FALSE

/mob/living/CanPass(atom/movable/mover, turf/target)
	if(istype(mover, /obj/structure/blob) && mob_rules_of(src).faction == "blob") //Blobs should ignore things on their faction.
		return TRUE
	return ..()

// Called when something steps onto us. This allows for mulebots and vehicles to run things over. <3
/mob/living/Crossed(atom/movable/AM) // Transplanting this from /mob/living/carbon/human/Crossed()
	if(AM == src || AM.is_incorporeal()) // We're not going to run over ourselves or ghosts
		return

	if(istype(AM, /mob/living/bot/mulebot))
		var/mob/living/bot/mulebot/MB = AM
		MB.runOver(src)

	if(istype(AM, /obj/vehicle))
		if(!istype(src?.buckled_to(), /obj/vehicle) && !is_incorporeal()) // Don't run ourselves over, needed for going down stairs in vehicles!
			// Checks if we are riding a vehicle instead of our BUCKLED(src) vehicle, so that our trailers don't flatten us either!
			var/obj/vehicle/V = AM
			V.RunOver(src)

	// A mob stepping onto us while we lie down: its input stance (the movement entry reads it) picks the micro step.
	if(isliving(AM))
		var/mob/living/stepper = AM
		handle_micro_crossed_by(stepper, stepper.input_stance())

// Almost all of this handles pulling movables behind us
/mob/living/Move(atom/newloc, direct, movetime)
	var/obj/buckled = src?.buckled_to()
	if(buckled && !STATE_GET(src, mob_misc, skip_buckled_move_redirect) && buckled.loc != newloc) //not updating position
		if(!buckled.anchored && buckle_of(buckled).movable)
			return buckled.Move(newloc, direct)
		else
			return 0

	var/atom/movable/pullee = src?.pulling_target()
	// Prior to our move it's already too far away
	if(pullee && get_dist(src, pullee) > 1)
		stop_pulling()
	// Shenanigans! Pullee closed into locker for eg.
	if(pullee && !isturf(pullee.loc) && pullee.loc != loc)
		stop_pulling()
	// Can't pull with no hands
	if(restrained())
		stop_pulling()

	// Will move our mob (probably)
	. = ..() // Moved() called at this point if successful

	var/mob/pulledby = src?.pulled_by_mob()
	if(pulledby && moving_diagonally != FIRST_DIAG_STEP && get_dist(src, pulledby) > 1) //seperated from our puller and not in the middle of a diagonal move
		pulledby.stop_pulling()

	// An open cell grid of something not carried: still in reach, it is drawn again over the holder (it is anchored to where the viewer stands); out of
	// reach, it closes.
	if(s_active && !(s_active in contents) && get_turf(s_active) != get_turf(src))	//check !( s_active in contents ) first so we hopefully don't have to call get_turf() so much.
		var/datum/cell_grid_view/V = cell_grid_view_of(s_active, src)
		if(V && !V.carried() && s_active.Adjacent(src))
			V.layout()
		else
			cell_grid_close(s_active, src)

/mob/living/proc/dragged(mob/living/dragger, oldloc, forced)
	var/area/A = get_area(src)
	if(forced || (lying && !src?.buckled_to() && pull_damage() && A.get_gravity() && (prob(injury_load(INJURY_CATEGORY_PHYSICAL) * 200 / max(1, get_endurance())))))
		injure(INJURY_BLUNT, 2, null, dragger)
		act_message(src, null, others = span_danger("%U%'s [HAS_SYNTHETIC_BIOLOGY(src) ? "state" : "wounds"] worsen terribly from being dragged!"), runemessage = "is dragged, wounds worsening!", chat_type = MESSAGE_TYPE_WARNING)
		return TRUE

/mob/living/Moved(atom/oldloc, direct, forced, movetime)
	. = ..()
	MOVE_COST_BEGIN(living_started)
	MOVE_COST_BEGIN(publish_started)
	PUBLISH_CHANGE(src, MOB_KEY_LOC)
	MOVE_COST_END(MOVE_COST_LIVING_PUBLISH, publish_started)
	MOVE_COST_BEGIN(air_started)
	air_check_moved()
	MOVE_COST_END(MOVE_COST_LIVING_AIR, air_started)
	// The flat light takes the light of the turf it now stands on, or goes while it is in a container (client_flat_light.dm).
	client_flat_light_update(src)
	// A low-priority mob placed after it was made in nullspace joins its z-level's presence
	// (z-level changes after that come through onTransitZ()).
	if(low_priority && !STATE_GET(src, living_misc, life_z))
		life_update_relevance()
	MOVE_COST_BEGIN(foot_started)
	handle_footstep(loc)
	if(!forced && movetime /* && !is_incorporeal()*/)
		SSmotiontracker?.ping(src) // ? in case this runs before GLOB is set up (turf enter gravity).
	MOVE_COST_END(MOVE_COST_LIVING_FOOT, foot_started)
	if(is_shifted)
		set_is_shifted(FALSE)
		set_pixel_x(default_pixel_x)
		set_pixel_y(default_pixel_y)
		set_layer(initial(layer))
		set_plane(initial(plane))

	MOVE_COST_BEGIN(pull_started)
	var/atom/movable/pulling = src?.pulling_target()
	if(pulling) // we were pulling a thing and didn't lose it during our move.
		var/pull_dir = get_dir(src, pulling)

		if(pulling.anchored || !isturf(pulling.loc))
			stop_pulling()

		else if(get_dist(src, pulling) > 1 || (moving_diagonally != SECOND_DIAG_STEP && ((pull_dir - 1) & pull_dir))) // puller and pullee more than one tile away or in diagonal position
			// A valid pull can cross levels only through a still-open movement edge.
			if(get_dist(pulling.loc, oldloc) > 1 || (pulling.loc.z != oldloc?.z && !pulling.loc.Adjacent(oldloc)))
				stop_pulling()

			// living might take damage from drags
			else if(isliving(pulling))
				var/mob/living/M = pulling
				M.dragged(src, oldloc)

			pulling = src?.pulling_target()
			if(pulling)								// Check it AGAIN after previous steps just in case
				pulling.Move(oldloc, 0, movetime) // the pullee tries to reach our previous position
				if(get_dist(src, pulling) > 1) // the pullee couldn't keep up
					stop_pulling()

	MOVE_COST_END(MOVE_COST_LIVING_PULL, pull_started)
	MOVE_COST_BEGIN(after_started)
	if(!isturf(loc))
		MOVE_COST_END(MOVE_COST_LIVING_AFTER, after_started)
		MOVE_COST_END(MOVE_COST_LIVING, living_started)
		return
	else if(lastarea?.get_gravity() == 0)
		inertial_drift(oldloc, direct)
	else if(flying)
		inertial_drift(oldloc, direct)
		make_floating(1)
	else if(!isspace(loc))
		STATE_SET(src, mob_misc, inertia_dir, 0)
		make_floating(0)
	if(status_flags & HIDING)
		set_layer(HIDING_LAYER)
		set_plane(OBJ_PLANE)

	// Update client color if we're moving from an indoor turf to an outdoor one or vice versa. Needed to make weather blending update in mixed indoor/outdoor turfed areas
	var/turf/old_turf = oldloc
	var/turf/new_turf = loc
	if(istype(old_turf) && old_turf.is_outdoors() != new_turf.is_outdoors())
		update_client_color()
	MOVE_COST_END(MOVE_COST_LIVING_AFTER, after_started)
	MOVE_COST_END(MOVE_COST_LIVING, living_started)

/mob/living/proc/inertial_drift(atom/from, direct)
	if(x > 1 && x < (world.maxx) && y > 1 && y < (world.maxy))
		// Reaching a hull gives a handhold. A launch from the deck itself
		// still inherits the motion at the point of departure.
		var/braced = !throwing && !restrained() && istype(from, /turf/space) && istype(loc, /turf/space) && world.params[MERCHANT_GRID_PARAMETER] == "1" && flight_contact_dir(tile = loc, direction = NORTH)
		if(braced || Process_Spacemove(1))
			if(!throwing && world.params[MERCHANT_GRID_PARAMETER] == "1")
				flight_drift_stop(body = src)
			STATE_SET(src, mob_misc, inertia_dir, 0)
			return

		var/delay = 0.5 SECONDS
		var/stride_dir = 0
		if(isturf(from) && direct && !throwing && world.params[MERCHANT_GRID_PARAMETER] == "1")
			var/list/stride = flight_drift_stride(body = src, departure = from, direction = direct, tiles_per_second = (1 SECOND) / delay)
			if(length(stride))
				stride_dir = stride[1]
				if(!stride_dir)
					return
				delay = max(world.tick_lag, stride[2])
		after(src, delay, PROC_REF(handle_inertial_drift), with = list(loc, stride_dir, delay), key = "space_drift")

/mob/living/proc/handle_inertial_drift(locthen, stride_dir, delay)
	PRIVATE_PROC(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)
	if(!anchored && !src?.pulled_by_mob() && loc == locthen && !throwing)
		var/stepdir = stride_dir || STATE_GET(src, mob_misc, inertia_dir) || STATE_PEEK(src, movement_log, last_move)
		if(!stepdir)
			return
		var/turf/T = get_step(src, stepdir)
		if(!T)
			if(stride_dir)
				flight_drift_stop(body = src)
			return
		// Keep normal admission, bump, pulling and post-move callbacks.
		var/facing = dir
		var/drifting = isspace(loc) || lastarea?.get_gravity() == 0
		if(stride_dir)
			flight_drift_commit(body = src, arrival = T)
		Move(T, stepdir, delay)
		if(stride_dir && !QDELETED(src) && (loc != T || (!isspace(T) && lastarea?.get_gravity())))
			flight_drift_stop(body = src)
		if(drifting && !QDELETED(src) && (loc == locthen || loc == T) && canface() && !buckled_to())
			if(loc == T && stride_dir && isturf(locthen))
				facing = flight_frame_dir(departure = locthen, arrival = T, direction = facing)
			if(dir != facing)
				set_dir(facing)

/// The step's sound, played by the footstep capability (code/content/behaviours/footstep.dm) when the mob has it, type-declared or granted: a direct call, no moved notice per step.
/mob/living/proc/handle_footstep(turf/T)
	var/datum/capability/footstep/F = cap_of(src, CAP_FOOTSTEP)
	if(F)
		F.footstep_moved(src)
