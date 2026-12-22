#define MOVES_HITSCAN -1		//Not actually hitscan but close as we get without actual hitscan.
#define MUZZLE_EFFECT_PIXEL_INCREMENT 17	//How many pixels to move the muzzle flash up so your character doesn't look like they're shitting out lasers.

/// Projectile motion tuning (was on SSprojectiles). Admins may edit these live.
GLOBAL_VAR_INIT(projectile_max_tick_moves, 10) //: num|null
GLOBAL_VAR_INIT(projectile_pixel_speed, 2) //: num|null
GLOBAL_VAR_INIT(projectile_iterations_per_move, 16) //: num|null

/obj/item/projectile
	name = "projectile"
	icon = 'icons/obj/projectiles.dmi'
	icon_state = "bullet"
	density = FALSE
	anchored = TRUE
	pass_flags = PASSTABLE
	mouse_opacity = 0


	var/hitsound_wall = null as text|null // Played when something hits a wall, or anything else that isn't a mob.

	////TG PROJECTILE SYTSEM
	//Projectile stuff
	var/range = 50 as num
	var/originalRange as num|null

	//Fired processing vars
	var/fired = FALSE as num	//Have we been fired yet
	var/last_projectile_move = 0 as num
	var/last_process = 0 as num
	var/time_offset = 0 as num
	var/datum/point/vector/trajectory
	var/trajectory_ignore_forcemove = FALSE as num	//instructs forceMove to NOT reset our trajectory to the new location!
	var/ignore_source_check = FALSE as num

	var/speed = 0.8 as num			//Amount of deciseconds it takes for projectile to travel
	var/Angle = 0 as num
	var/original_angle = 0 as num		//Angle at firing
	var/nondirectional_sprite = FALSE as num //Set TRUE to prevent projectiles from having their sprites rotated based on firing angle
	var/spread = 0 as num			//amount (in degrees) of projectile spread
	animate_movement = 0	//Use SLIDE_STEPS in conjunction with legacy
	var/ricochets = 0 as num
	var/ricochets_max = 2 as num
	var/ricochet_chance = 30 as num
	var/can_miss = TRUE as num
	var/bump_targets = TRUE as num //Should we bump and/or attack objects we hit? Used only for 'raytraces' e.g. subtype /test

	//Hitscan
	var/hitscan = FALSE as num		//Whether this is hitscan. If it is, speed is basically ignored.
	var/list/beam_segments /* owned /datum/point list in path order (start, collisions..., end). Consecutive points are the hitscan tracer segments. */ //: list(/datum/point)
	var/tmp/datum/point/beam_index
	var/tmp/turf/hitscan_last	//last turf touched during hitscanning.
	var/tracer_type //: path|null
	var/muzzle_type //: path|null
	var/impact_type //: path|null

	//Fancy hitscan lighting effects!
	var/hitscan_light_intensity = 1.5 as num
	var/hitscan_light_range = 0.75 as num
	var/hitscan_light_color_override //: text|null
	var/muzzle_flash_intensity = 3 as num
	var/muzzle_flash_range = 1.5 as num
	var/muzzle_flash_color_override //: text|null
	var/impact_light_intensity = 3 as num
	var/impact_light_range = 2 as num
	var/impact_light_color_override //: text|null

	//Homing
	var/homing = FALSE as num
	var/tmp/atom/homing_target
	var/homing_turn_speed = 10 as num		//Angle per tick.
	var/homing_inaccuracy_min = 0 as num		//in pixels for these. offsets are set once when setting target.
	var/homing_inaccuracy_max = 0 as num
	var/homing_offset_x = 0 as num
	var/homing_offset_y = 0 as num

	//Targetting
	var/yo = null as num|null
	var/xo = null as num|null
	var/tmp/atom/original	// the original target clicked
	var/turf/starting = null // the projectile's starting turf
	// ALLOW(instance_list): d: filled as the projectile crosses atoms; projectiles are short-lived
	var/list/permutated = list() /* we've passed through these atoms, don't try to hit them again */ //: list(/atom)
	var/p_x = 16 as num
	var/p_y = 16 as num			// the pixel location of the tile that the player clicked. Default is the center

	//Misc/Polaris variables

	/// Aiming at
	var/def_zone = "" as text //: text
	/// Who shot it: a mob, or a thing that fires on its own (a turret, an emitter, a reflector, a blob, point defence).
	var/atom/movable/firer = null
	var/silenced = FALSE as num //Attack message
	var/shot_from = "" as text   // name of the object which shot us

	var/accuracy = 0 as num
	var/dispersion = 0.0 as num

	// Sub-munitions. Basically, multi-projectile shotgun, rather than pellets.
	var/use_submunitions = FALSE as num
	var/only_submunitions = FALSE as num // Will the projectile delete itself after firing the submunitions?
	var/list/submunitions /* Assoc list of the paths of any submunitions, and how many they are. [projectilepath] = [projectilecount]. */ //: list(path = num)
	var/submunition_spread_max = 30 as num // Divided by 10 to get the percentile dispersion.
	var/submunition_spread_min = 5 as num // Above.
	var/force_max_submunition_spread = FALSE as num // Do we just force the maximum?
	var/spread_submunition_damage = FALSE as num // Do we assign damage to our sub projectiles based on our main projectile damage?

	var/damage = 10 as num
	// injury_kind / injury_kinds (inherited from /obj/item): what this projectile inflicts. Armour is looked up by that kind.
	/// Ion rounds: pulse the target with an EMP scaled by the unblocked damage instead of injuring it.
	var/emp_on_hit = FALSE as num
	var/mob_bonus_damage = 0 as num // Some bullets inflict extra damage on simple animals.
	var/nodamage = 0 as num //Determines if the projectile will skip any damage inflictions
	var/taser_effect = 0 as num //If set then the projectile will apply it's agony damage using stun_effect_act() to mobs it hits, and other damage will be ignored
	var/projectile_type = /obj/item/projectile //: path
	var/penetrating = 0 as num //If greater than zero, the projectile will pass through dense objects as specified by on_penetrate()
		//Effects
	var/incendiary = 0 as num //1 for ignite on hit, 2 for trail of fire. 3 for intense fire. - Mech
	var/flammability = 0 as num //Amount of fire stacks to add for the above.
	var/combustion = TRUE as num	//Does this set off flammable objects on fire/hit?
	var/stun = 0 as num
	var/weaken = 0 as num
	var/paralyze = 0 as num
	var/irradiate = 0 as num
	var/stutter = 0 as num
	var/eyeblur = 0 as num
	var/drowsy = 0 as num
	var/agony = 0 as num
	var/reflected = 0 as num // This should be set to 1 if reflected by any means, to prevent infinite reflections.
	var/modifier_type_to_apply = null /* If set, will apply a modifier to mobs that are hit by this projectile. */ //: path|null
	var/modifier_duration = null as num|null // How long the above modifier should last for. Leave null to be permanent.
	var/excavation_amount = 0 as num // How much, if anything, it drills from a mineral turf.


	var/fire_sound = SFX_WEAPONS_GUNSHOT_OLD as text // Can be overriden in gun.dm's fire_sound var. It can also be null but I don't know why you'd ever want to do that. -Ace

	var/vacuum_traversal = TRUE as num //Determines if the projectile can exist in vacuum, if false, the projectile will be deleted if it enters vacuum.

	var/temporary_unstoppable_movement = FALSE as num

	// When a non-hitscan projectile hits something, a visual effect can be spawned.
	// This is distinct from the hitscan's "impact_type" var.
	var/impact_effect_type = null //: path|null

	var/list/impacted_mobs //: list(/mob/living)

	// TGMC Ammo HUD Port
	var/hud_state = "unknown" as text // What HUD state we use when we have ammunition.
	var/hud_state_empty = "unknown" as text // The empty state. DON'T USE _FLASH IN THE NAME OF THE EMPTY STATE STRING, THAT IS ADDED BY THE CODE.

	///If the rounds dephase or not
	var/dephasing = FALSE as num
	///If the rounds hit phased entities or not.
	var/hits_phased = FALSE as num

	var/tmp/obj/item/ammo_casing/my_case

	var/crawl_destroy = FALSE as num // Making bullet hell lite mobs, need something to add to their projectiles to destroy laying folks


CAPABILITIES(/obj/item/projectile)
	configure(item_combat(embed_chance = 0))
	configure(movable_motion(blocks_emissive = EMISSIVE_BLOCK_GENERIC, unacidable = TRUE))
	setup(PROC_REF(item_projectile_setup))
	configure(item_sounds(hit = SFX_WEAPONS_PIERCE))
	owns_one(nameof(trajectory), /datum/point/vector)
	owns_many(nameof(beam_segments))
	ref_many(nameof(permutated)) // the atoms passed through: a deleted one leaves the list
	ref_one(nameof(beam_index))
	ref_one(nameof(firer))
	ref_one(nameof(hitscan_last))
	ref_one(nameof(homing_target))
	ref_many(nameof(impacted_mobs))
	ref_one(nameof(my_case))
	ref_one(nameof(original))
	ref_one(nameof(starting))

/obj/item/projectile/proc/item_projectile_setup() as null
	if(istype(loc, /obj/item/ammo_casing))
		rel_set(src, nameof(my_case), loc)

/obj/item/projectile/proc/Range() as null
	range--
	if(range <= 0 && loc)
		on_range()

/obj/item/projectile/proc/on_range() as null //if we want there to be effects when they reach the end of their range
	impact_sounds(loc)
	impact_visuals(loc) // So it does a little 'burst' effect, but not actually do anything (unless overrided).
	consume(src)

/obj/item/projectile/proc/return_predicted_turf_after_moves(moves as num, forced_angle) /*returns: num|/turf*/		//I say predicted because there's no telling that the projectile won't change direction/location in flight.
	if(!trajectory && isnull(forced_angle) && isnull(Angle))
		return FALSE
	var/datum/point/vector/current = trajectory
	if(!current)
		var/turf/T = get_turf(src)
		current = new(T.x, T.y, T.z, pixel_x, pixel_y, isnull(forced_angle)? Angle : forced_angle, GLOB.projectile_pixel_speed)
	var/datum/point/vector/v = current.return_vector_after_increments(moves * GLOB.projectile_iterations_per_move)
	return v.return_turf()

/obj/item/projectile/proc/set_pixel_speed(new_speed as num) as num
	if(trajectory)
		trajectory.set_speed(new_speed)
		return TRUE
	return FALSE

/obj/item/projectile/proc/record_hitscan_start(datum/point/pcache) as null
	if(pcache)
		rel_clear(src, nameof(beam_segments))
		rel_add(src, nameof(beam_segments), pcache) //record start.
		rel_set(src, nameof(beam_index), pcache)

/obj/item/projectile/proc/process_hitscan() as /list /*returns: list(/atom)*/
	var/safety = range * 3
	record_hitscan_start(RETURN_POINT_VECTOR_INCREMENT(src, Angle, MUZZLE_EFFECT_PIXEL_INCREMENT, 1))
	while(loc && !QDELETED(src))
		if(safety-- <= 0)
			if(loc)
				Bump(loc)
			if(!QDELETED(src))
				consume(src)
			return	//Kill!
		pixel_move(1, TRUE)

// Resolve the segment in the travelling frame. A backing level is storage,
// so crossing onto it must still go through ordinary Move and Bump.
/obj/item/projectile/proc/grid_segment(turf/from) as /list /*returns: list(/turf|num|null)*/
	return flight_pixel_step(departure = from, end_x = trajectory.x, end_y = trajectory.y, delta_x = trajectory.mpx, delta_y = trajectory.mpy)

/obj/item/projectile/grid_admission(turf/oldloc, turf/newloc, direct as num)
	if(fired && trajectory)
		var/list/segment = grid_segment(oldloc)
		if(length(segment))
			return segment[1] == newloc && direct == segment[5] ? segment[6] : 0
	return ..()

/obj/item/projectile/proc/pixel_move(trajectory_multiplier as num, hitscanning = FALSE as num) as null
	if(!loc || !trajectory)
		return
	STAMP(src, last_projectile_move, CLOCK_WORLD)
	if(homing)
		process_homing()
	var/forcemoved = FALSE
	var/grids = SHUTTLE_GRIDS_ENABLED
	for(var/i in 1 to GLOB.projectile_iterations_per_move)
		if(QDELETED(src))
			return
		trajectory.increment(trajectory_multiplier)
		var/list/segment = grids ? grid_segment(get_turf(src)) : null
		var/turf/T = length(segment) ? segment[1] : trajectory.return_turf()
		if(!istype(T))
			consume(src)
			return
		if(length(segment))
			before_move()
			var/arrived = Move(T, segment[5])
			if(arrived && loc == T && trajectory && !QDELETED(src))
				trajectory.initialize_location(T.x, T.y, T.z, segment[2], segment[3])
				setAngle(trajectory.angle + segment[4])
				if(!hitscanning)
					set_pixel_x(segment[2])
					set_pixel_y(segment[3])
				forcemoved = TRUE
				rel_set(src, nameof(hitscan_last), loc)
			after_move()
			if(!arrived || loc != T || !trajectory || QDELETED(src))
				return
		else if(T.z != loc.z)
			var/old = loc
			before_z_change(loc, T)
			trajectory_ignore_forcemove = TRUE
			forceMove(T)
			trajectory_ignore_forcemove = FALSE
			after_z_change(old, loc)
			if(!hitscanning)
				set_pixel_x(trajectory.return_px())
				set_pixel_y(trajectory.return_py())
			forcemoved = TRUE
			rel_set(src, nameof(hitscan_last), loc)
		else if(T != loc)
			if(length(GLOB.exterior_route_levels) && exterior_next_cell(src, get_dir(loc, T), src) == EXTERIOR_STEP_REFUSED)
				// The next cell's page is not resident (requested): the shot holds where it is, its trajectory not advanced, and flies on when the
				// page is there. Missing data is never vacuum.
				trajectory.increment(-trajectory_multiplier)
				log_mapping("exterior: projectile [global.log_info_line(src)] holds at [global.log_info_line(loc)]: its next cell's page is not resident")
				return
			before_move()
			step_towards(src, T)
			// Across an exterior page seam the step landed on the cell's real turf on another backing level (or another slot): the trajectory
			// is carried in the old level's raw pixels, so it is translated by the frames' offset and keeps its angle, speed and sub-tile
			// position (code/world/systems/mapping_exterior.dm). Inside one grid nothing changes.
			if(length(GLOB.exterior_route_levels) && loc != T && isturf(loc) && trajectory && !QDELETED(src))
				exterior_rebase(T)
			rel_set(src, nameof(hitscan_last), loc)
			after_move()
		if(can_hit_target(original(), permutated))
			Bump(original())
	if(!hitscanning && !forcemoved && trajectory)
		set_pixel_x(trajectory.return_px() - trajectory.mpx * trajectory_multiplier * GLOB.projectile_iterations_per_move)
		set_pixel_y(trajectory.return_py() - trajectory.mpy * trajectory_multiplier * GLOB.projectile_iterations_per_move)
		animate(src, pixel_x = trajectory.return_px(), pixel_y = trajectory.return_py(), time = 1, flags = ANIMATION_END_NOW)
	Range()

/// The step toward `aimed` (a turf of the trajectory's level) landed somewhere else: when that is a crossing of an exterior seam, translates the
/// trajectory into the frame of the level it is on now (exterior_frame_shift()), logged once per crossing. A blocked step shifts nothing.
/obj/item/projectile/proc/exterior_rebase(turf/aimed) as null
	var/turf/here = get_turf(src)
	var/list/shift /*: list(num) */ = exterior_frame_shift(aimed, here)
	if(!shift || (!shift[1] && !shift[2] && trajectory.z == shift[3]))
		return
	trajectory.translate_frame(shift[1], shift[2], shift[3])
	log_mapping("exterior: projectile [global.log_info_line(src)] crossed a seam onto [global.log_info_line(here)]: trajectory moved by [shift[1]],[shift[2]] tiles to z[shift[3]], angle [round(Angle, 0.01)], range left [range]")

/obj/item/projectile/Crossed(atom/movable/AM) //A mob moving on a tile with a projectile is hit by it.
	if(AM.is_incorporeal() && !hits_phased)
		return
	..()
	if(isliving(AM) && !(pass_flags & PASSMOB))
		var/mob/living/L = AM
		if(can_hit_target(L, permutated, (AM == original())))
			Bump(AM)
			if(dephasing)
				L.phase_in() //If the mob is phased, dephase them. If they're not phased, this does nothing.

/obj/item/projectile/proc/process_homing() as num			//may need speeding up in the future performance wise.
	if(!homing_target())
		return FALSE
	var/datum/point/PT = RETURN_PRECISE_POINT(homing_target())
	PT.x += CLAMP(homing_offset_x, 1, world.maxx)
	PT.y += CLAMP(homing_offset_y, 1, world.maxy)
	var/angle = closer_angle_difference(Angle, angle_between_points(RETURN_PRECISE_POINT(src), PT))
	setAngle(Angle + CLAMP(angle, -homing_turn_speed, homing_turn_speed))

/obj/item/projectile/proc/set_homing_target(atom/A) as num
	if(!A || (!isturf(A) && !isturf(A.loc)))
		return FALSE
	homing = TRUE
	rel_set(src, nameof(homing_target), A)
	homing_offset_x = rand(homing_inaccuracy_min, homing_inaccuracy_max)
	homing_offset_y = rand(homing_inaccuracy_min, homing_inaccuracy_max)
	if(prob(50))
		homing_offset_x = -homing_offset_x
	if(prob(50))
		homing_offset_y = -homing_offset_y

/obj/item/projectile/proc/projectile_step() as num
	STAMP(src, last_process, CLOCK_WORLD)
	if(!loc || !fired || !trajectory)
		fired = FALSE
		return PROCESS_KILL
	if(!isturf(loc))
		last_projectile_move += world.time - last_process
		return
	var/elapsed_time_deciseconds = (world.time - last_projectile_move) + time_offset
	time_offset = 0
	var/move_limit = num_or_null(GLOB.projectile_max_tick_moves)
	var/required_moves = speed > 0? FLOOR(elapsed_time_deciseconds / speed, 1) : MOVES_HITSCAN			//Would be better if a 0 speed made hitscan but everyone hates those so I can't make it a universal system :<
	if(required_moves == MOVES_HITSCAN)
		required_moves = move_limit
	else
		if(required_moves > move_limit)
			var/overrun = required_moves - move_limit
			required_moves = move_limit
			time_offset += overrun * speed
		time_offset += MODULUS(elapsed_time_deciseconds, speed)

	for(var/i in 1 to required_moves)
		pixel_move(1, FALSE)

/obj/item/projectile/proc/setAngle(new_angle as num) as num	//wrapper for overrides.
	Angle = new_angle
	if(!nondirectional_sprite)
		var/matrix/M = new
		M.Turn(Angle)
		transform = M
	if(trajectory)
		trajectory.set_angle(new_angle)
	return TRUE

/obj/item/projectile/forceMove(atom/destination, direction as num, movetime as num)
	if(!isloc(destination) || !isloc(loc) || !z)
		return ..()
	var/zc = destination.z != z
	var/old = loc
	if(zc)
		before_z_change(old, destination)
	. = ..()
	if(trajectory && !trajectory_ignore_forcemove && isturf(destination))
		if(hitscan)
			finalize_hitscan_and_generate_tracers(FALSE)
		trajectory.initialize_location(destination.x, destination.y, destination.z, 0, 0)
		if(hitscan)
			record_hitscan_start(RETURN_PRECISE_POINT(src))
	if(zc)
		after_z_change(old, destination)

/obj/item/projectile/proc/fire(angle as num, atom/direct_target) as /list /*returns: list(/atom)*/
	//If no angle needs to resolve it from xo/yo!
	if(direct_target)
		if(loc?.release_refusal(src))
			spent(src) // its holder won't let it go, so it never leaves: a projectile nobody can fire is used up, not left behind
			return
		if(bump_targets)
			var/impact_result = direct_target.bullet_act(src, def_zone)
			// mob/living/bullet_act() already calls on_hit() internally with the correct
			// absorb value before returning.  Non-mob atoms return PROJECTILE_CONTINUE or
			// a truthy stop value; on_hit() is a no-op for non-living targets in any case.
			if(impact_result == PROJECTILE_CONTINUE)
				// The target (e.g. a reflector) told the projectile to keep flying.
				// Fall through to the normal launch path below instead of qdel-ing.
				direct_target = null
			else
				consume(src)
				return
		else
			consume(src)
			return
	if(isnum(angle))
		setAngle(angle)
	rel_set(src, nameof(starting), get_turf(src))
	if(!starting)
		consume(src)
		return
	if(isnull(Angle))	//Try to resolve through offsets if there's no angle set.
		if(isnull(xo) || isnull(yo))
			stack_trace("WARNING: Projectile [type] deleted due to being unable to resolve a target after angle was null!")
			consume(src)
			return
		var/turf/target = locate(CLAMP(starting.x + xo, 1, world.maxx), CLAMP(starting.y + yo, 1, world.maxy), starting.z)
		setAngle(Get_Angle(src, target))
	if(dispersion)
		setAngle(Angle + rand(-dispersion, dispersion))
	original_angle = Angle
	trajectory_ignore_forcemove = TRUE
	forceMove(starting)
	trajectory_ignore_forcemove = FALSE
	rel_set(src, nameof(trajectory), new /datum/point/vector(starting.x, starting.y, starting.z, pixel_x, pixel_y, Angle, GLOB.projectile_pixel_speed))
	STAMP(src, last_projectile_move, CLOCK_WORLD)
	rel_clear(src, nameof(permutated))
	originalRange = range
	fired = TRUE
	if(hitscan)
		. = process_hitscan()
	SSprojectile_steps.kernel_join(src)
	pixel_move(1, FALSE)	//move it now!

/obj/item/projectile/Moved(atom/old_loc, direction as num, forced = FALSE as num)
	. = ..()
	if(temporary_unstoppable_movement)
		temporary_unstoppable_movement = FALSE
		DISABLE_BITFIELD(movement_type, UNSTOPPABLE)
	if(fired && can_hit_target(original(), permutated, TRUE))
		Bump(original())

/obj/item/projectile/proc/after_z_change(atom/olcloc, atom/newloc) as null

/obj/item/projectile/proc/before_z_change(atom/oldloc, atom/newloc) as null

/obj/item/projectile/proc/before_move() as null
	return

/obj/item/projectile/proc/after_move() as null
	return

//Spread is FORCED!
/obj/item/projectile/proc/preparePixelProjectile(atom/target, atom/source, params as text, spread = 0 as num) as null
	var/turf/curloc = get_turf(source)
	var/turf/targloc = get_turf(target)

	if(istype(source, /atom/movable))
		var/atom/movable/MT = source
		if(MT.locs && MT.locs.len)	// Multi tile!
			for(var/turf/T in MT.locs)
				if(exterior_dist(T, target) < exterior_dist(curloc, target))
					curloc = get_turf(T)

	trajectory_ignore_forcemove = TRUE
	forceMove(get_turf(source))
	trajectory_ignore_forcemove = FALSE
	rel_set(src, nameof(starting), curloc)
	rel_set(src, nameof(original), target)
	if(targloc)
		// Aimed through the spatial mapping: across an exterior seam the canonical delta (exterior_frame_delta(), exterior_angle()); else raw.
		var/list/through /*: list(num) */ = exterior_frame_delta(curloc, targloc)
		yo = through ? through[2] : targloc.y - curloc.y
		xo = through ? through[1] : targloc.x - curloc.x
		setAngle(exterior_angle(src, targloc) + spread)

	if(isliving(source) && params)
		var/list/calculated /*: list(num) */ = calculate_projectile_angle_and_pixel_offsets(source, params)
		p_x = num_or_null(calculated[2])
		p_y = num_or_null(calculated[3])

		setAngle(calculated[1] + spread)
	else if(targloc)
		var/list/aim /*: list(num) */ = exterior_frame_delta(curloc, targloc) // through the spatial mapping, as above
		yo = aim ? aim[2] : targloc.y - curloc.y
		xo = aim ? aim[1] : targloc.x - curloc.x
		setAngle(exterior_angle(src, targloc) + spread)
	else
		stack_trace("WARNING: Projectile [type] fired without either mouse parameters, or a target atom to aim at!")
		consume(src)

/proc/calculate_projectile_angle_and_pixel_offsets(mob/user, params as text) as /list /*returns: list(num)*/
	var/list/mouse_control /*: list(text = text) */ = params2list(params)
	var/p_x = 0
	var/p_y = 0
	var/angle = 0
	if(mouse_control["icon-x"])
		p_x = text2num(mouse_control["icon-x"])
	if(mouse_control["icon-y"])
		p_y = text2num(mouse_control["icon-y"])
	if(mouse_control["screen-loc"])
		//Split screen-loc up into X+Pixel_X and Y+Pixel_Y
		var/list/screen_loc_params /*: list(text) */ = splittext(mouse_control["screen-loc"], ",")

		//Split X+Pixel_X up into list(X, Pixel_X)
		var/list/screen_loc_X /*: list(text) */ = splittext(screen_loc_params[1],":")

		//Split Y+Pixel_Y up into list(Y, Pixel_Y)
		var/list/screen_loc_Y /*: list(text) */ = splittext(screen_loc_params[2],":")
		var/x = text2num(screen_loc_X[1]) * 32 + text2num(screen_loc_X[2]) - 32
		var/y = text2num(screen_loc_Y[1]) * 32 + text2num(screen_loc_Y[2]) - 32

		//Calculate the "resolution" of screen based on client's view and world's icon size. This will work if the user can view more tiles than average.
		var/list/screenview = user.client? getviewsize(user.client.view) : world.view
		var/screenviewX = screenview[1] * world.icon_size
		var/screenviewY = screenview[2] * world.icon_size

		var/ox = round(screenviewX/2) - user.client.pixel_x //"origin" x
		var/oy = round(screenviewY/2) - user.client.pixel_y //"origin" y
		angle = ATAN2(y - oy, x - ox)
	return list(angle, p_x, p_y)

/obj/item/projectile/proc/redirect(x as num, y as num, starting /*: /turf */, source) as null
	old_style_target(locate(x, y, z), starting? get_turf(starting) : get_turf(source))

/obj/item/projectile/proc/old_style_target(atom/target, atom/source) as null
	if(!source)
		source = get_turf(src)
	rel_set(src, nameof(starting), get_turf(source))
	rel_set(src, nameof(original), target)
	setAngle(Get_Angle(source, target))

/// A hitscan draws its tracers from its trajectory and beam points before phase 4 deletes them.
/obj/item/projectile/lifecycle_prerelease()
	if(hitscan)
		finalize_hitscan_and_generate_tracers()
	cleanup_beam_segments()
	return ..()

// its casing forgets it.

/obj/item/projectile/proc/cleanup_beam_segments() as null
	rel_clear(src, nameof(beam_segments)) // beam_index names one of these: its view clears

/obj/item/projectile/proc/vol_by_damage() as num
	if(damage || agony)
		var/value_to_use = damage > agony ? damage : agony
		// Multiply projectile damage by 1.2, then CLAMP the value between 30 and 100.
		// This was 0.67 but in practice it made all projectiles that did 45 or less damage play at 30,
		// which is hard to hear over the gunshots, and is rather rare for a projectile to do that much.
		return CLAMP((value_to_use) * 1.2, 30, 100)
	else
		return 50 //if the projectile doesn't do damage or agony, play its hitsound at 50% volume.

/obj/item/projectile/proc/finalize_hitscan_and_generate_tracers(impacting = TRUE as num) as null
	var/datum/point/end_point
	if(trajectory && beam_index())
		end_point = trajectory.copy_to()
		rel_add(src, nameof(beam_segments), end_point) // refused while we are being destroyed (guard.dm)
	generate_hitscan_tracers(null, null, impacting, end_point)

/obj/item/projectile/proc/generate_hitscan_tracers(cleanup = TRUE as num, duration = 5 as num, impacting = TRUE as num, datum/point/end_point) as null
	var/list/points /*: list(/datum/point) */ = beam_segments ? beam_segments.Copy() : list()
	if(end_point && !(end_point in points)) // not recorded when the projectile is being destroyed
		points += end_point
	if(!length(points))
		return
	// The drawn tracers belong to their timer, not to us (phase 4 would delete them at once, and a
	// dying projectile adopts nothing): the cache is made detached and handed to the timer.
	var/datum/beam_components_cache/drawn = new
	if(tracer_type)
		var/tempref = handle_of(src)
		for(var/i in 1 to length(points) - 1)
			generate_tracer_between_points(points[i], points[i + 1], drawn, tracer_type, color, duration, hitscan_light_range, hitscan_light_color_override, hitscan_light_intensity, tempref)
	if(muzzle_type && duration > 0)
		var/datum/point/p = points[1]
		var/atom/movable/thing = new muzzle_type
		p.move_atom_to_src(thing)
		var/matrix/M = new
		M.Turn(original_angle)
		thing.transform = M
		thing.set_color(color)
		set_glow(thing, GLOW(muzzle_flash_range, muzzle_flash_intensity, muzzle_flash_color_override? muzzle_flash_color_override : color))
		rel_add(drawn, nameof(drawn.beam_components), thing)
	if(impacting && impact_type && duration > 0)
		var/datum/point/p = points[length(points)]
		var/atom/movable/thing = new impact_type
		p.move_atom_to_src(thing)
		var/matrix/M = new
		M.Turn(Angle)
		thing.transform = M
		thing.set_color(color)
		set_glow(thing, GLOW(impact_light_range, impact_light_intensity, impact_light_color_override? impact_light_color_override : color))
		rel_add(drawn, nameof(drawn.beam_components), thing)
	drawn.expire(duration)

//Returns true if the target atom is on our current turf and above the right layer
//If direct target is true it's the originally clicked target.
/obj/item/projectile/proc/can_hit_target(atom/target, list/passthrough, direct_target = FALSE as num, ignore_loc = FALSE as num) as num
	if(QDELETED(target))
		return FALSE
	if(!ignore_source_check && firer)
		if((target == firer) || ((target == firer.loc) && istype(firer.loc, /obj/mecha)) || (target in firer.buckled_mob_list()))
			return FALSE
		var/atom/movable/shooter = firer
		if(ismob(shooter))
			var/mob/M = shooter
			if(M.buckled_to() == target)
				return FALSE
	if(!ignore_loc && (loc != target.loc))
		return FALSE
	if(target in passthrough)
		return FALSE
	if(target.density)		//This thing blocks projectiles, hit it regardless of layer/mob stuns/etc.
		return TRUE
	if(!isliving(target))
		if(target.layer < PROJECTILE_HIT_THRESHOLD_LAYER)
			return FALSE
	else
		var/mob/living/L = target
		if(!direct_target)
			// Swarms are special scuffed critters. They must have density FALSE to swarm, but then they don't get hit.
			// So we'll check before, just in case. Lying might gives a chance to dodge, however.
			if(is_swarmer(L) && L.stat != DEAD && !L.lying)
				return TRUE
			if(crawl_destroy == TRUE)
				return TRUE
			if(!L.density)
				var/datum/shadekin/SK = L.get_shadekin_state()
				if(!SK || (SK.in_phase && !hits_phased)) //We don't have the phasing component, or we do but we're currently phased and the bullet can't hit phased things...This is needed for simple mobs.
					return FALSE
	return TRUE

/obj/item/projectile/Bump(atom/A)
	if(A in permutated)
		trajectory_ignore_forcemove = TRUE
		forceMove(get_turf(A))
		trajectory_ignore_forcemove = FALSE
		return FALSE
	if(firer && !reflected)
		if(A == firer || (A == firer.loc && istype(A, /obj/mecha))) //cannot shoot yourself or your mech
			trajectory_ignore_forcemove = TRUE
			forceMove(get_turf(A))
			trajectory_ignore_forcemove = FALSE
			return FALSE

	var/distance = exterior_dist(starting, get_turf(src)) // through any exterior seam it crossed; get_dist() off a route
	var/turf/target_turf = get_turf(A)
	var/passthrough = FALSE

	if(ismob(A))
		var/mob/M = A
		if(isliving(A))
			//if they have a neck grab on someone, that person gets hit instead
			var/obj/item/grab/G = locate_within(M, /obj/item/grab)
			if(G && G.state >= GRAB_NECK)
				var/mob/grabbed = G?.grab_target()
				if(grabbed.stat == DEAD)
					var/shield_chance = min(80, (30 * (MOB_EFFECTIVE_CLASS(M) / 10)))	//Small mobs have a harder time keeping a dead body as a shield than a human-sized one. Unathi would have an easier job, if they are made to be SIZE_LARGE in the future. -Mech
					if(prob(shield_chance))
						visible_message(span_danger("\The [M] uses [G?.grab_target()] as a shield!"))
						if(bump_targets)
							if(Bump(G?.grab_target()))
								return
					else
						visible_message(span_danger("\The [M] tries to use [G?.grab_target()] as a shield, but fails!"))
				else
					visible_message(span_danger("\The [M] uses [G?.grab_target()] as a shield!"))
					if(bump_targets)
						if(Bump(G?.grab_target()))
							return //If Bump() returns 0 (keep going) then we continue on to attack M.

			if(bump_targets)
				passthrough = !attack_mob(M, distance)
			else
				passthrough = 1 //Projectiles that don't bump (raytraces) always pass through
		else
			passthrough = 1 //so ghosts don't stop bullets
	else
		passthrough = (A.bullet_act(src, def_zone) == PROJECTILE_CONTINUE) //backwards compatibility
		if(bump_targets) // only attack/act a turf's contents if our projectile is not a raytrace
			if(isturf(A))
				for(var/obj/O in contents_of(A))
					O.bullet_act(src)
				for(var/mob/living/M in contents_of(A))
					attack_mob(M, distance)

	//penetrating projectiles can pass through things that otherwise would not let them
	if(!passthrough && penetrating > 0)
		if(check_penetrate(A))
			passthrough = TRUE
		penetrating--
	/*
	var/obj/item/projectile/bullet/this = src
	if(istype(this))
		if(!this.velocity)
			passthrough = FALSE
			penetrating = 0
	*/

	if(passthrough)
		trajectory_ignore_forcemove = TRUE
		forceMove(target_turf)
		rel_add(src, nameof(permutated), A)
		trajectory_ignore_forcemove = FALSE
		return FALSE

	if(QDELETED(src))
		return TRUE // the hit already used it up (a stun round ends in bullet_act())
	if(A && bump_targets)
		on_impact(A)
	consume(src)
	return TRUE

// Authoritative effect-application hook.  Called from within mob/living/bullet_act()
// (which has access to the per-target absorb value) immediately after damage is dealt.
// Subtype projectiles that want custom on-hit effects should override this proc and
// chain ..() to preserve base effects.  Non-mob targets: returns 0 (no-op).
//
// blocked: armor absorption percentage (0-100+).  >= 100 means a full block — skip
//   all stun/weaken/modifier effects since no damage got through.
// def_zone: the body zone that was struck (string from check_zone).
/obj/item/projectile/proc/on_hit(atom/target, blocked = 0 as num, def_zone as text) as num
	if(blocked >= 100)
		return 0 // Full block — no effects pass through.
	if(!isliving(target))
		return 0 // on_hit only affects living mobs; non-mob targets are handled in bullet_act() implementations.
	var/mob/living/L = target
	// taser_effect projectiles already delivered their agony through
	// stun_effect_act() in /mob/living/bullet_act (the electric path: halloss on
	// the zone, stutter, blur, the omen stun notification). Passing it again here
	// double-applied every taser's agony. Subtype overrides that read `agony`
	// directly (e.g. the disabler's borg power drain) still see the real value.
	L.apply_effects(stun, weaken, paralyze, irradiate, stutter, eyeblur, drowsy, taser_effect ? 0 : agony, blocked, incendiary, flammability)
	if(modifier_type_to_apply)
		L.apply_body_effect(modifier_type_to_apply, modifier_duration)
	return 1

/// Applies this projectile's harm to a living target: the single entry point
/// mob/living/bullet_act() calls. Armour, shields and resistances apply in
/// injure(). Ion rounds (emp_on_hit) pulse the target instead. Returns the
/// amount applied.
/obj/item/projectile/proc/inflict_injury(mob/living/target, def_zone as text) as num
	if(!istype(target))
		return 0
	if(nodamage || !damage)
		target.react_to_entry(DAMAGE_ENTRY_PROJECTILE, 0, src, firer)
		return 0
	if(emp_on_hit)
		target.react_to_entry(DAMAGE_ENTRY_PROJECTILE, 0, src, firer)
		target.receive_ionic(damage * (100 - target.armor_against(combat_of(src).injury_kind, def_zone, combat_of(src).armor_penetration)) / 100)
		return 0
	return target.receive_projectile(src, def_zone)

//called when the projectile stops flying because it Bump'd with something
/obj/item/projectile/proc/on_impact(atom/A) as num
	impact_sounds(A)
	impact_visuals(A)

	if(damage && obj_damage_type() == BURN)
		var/turf/T = get_turf(A)
		if(T)
			T.hotspot_expose(700, 5)

	// A round forged from a substance alloy discharges where the bullet lands — the
	// same form-trigger path a substance blade uses on a strike. Only fires if the
	// bullet carries a substance infusion AND the substance's trigger is one a strike
	// presents (IMPACT/PRESSURE, plus ENERGY for energy shots); inert otherwise.
	material_response_impact(get_turf(A) || get_turf(src), firer)

//Checks if the projectile is eligible for embedding. Not that it necessarily will.
/obj/item/projectile/proc/can_embed() as num
	//embed must be enabled and the round must do physical harm
	if(combat_of(src).embed_chance == 0 || injury_category(combat_of(src).injury_kind) != INJURY_CATEGORY_PHYSICAL)
		return 0
	return 1

/obj/item/projectile/proc/get_structure_damage() as num
	// Only kinds with an object damage type (injury_kind_obj_damage_type()) hurt structures.
	if(emp_on_hit || !obj_damage_type())
		return 0
	return damage

//return 1 if the projectile should be allowed to pass through after all, 0 if not.
/obj/item/projectile/proc/check_penetrate(atom/A) as num
	return 1

/obj/item/projectile/CanPass()
	return TRUE

//Called when the projectile intercepts a mob. Returns 1 if the projectile hit the mob, 0 if it missed and should keep flying.
/obj/item/projectile/proc/attack_mob(mob/living/target_mob, distance as num, miss_modifier = 0 as num) as num
	if(!istype(target_mob))
		return

	if(target_mob.is_incorporeal() && !hits_phased)
		return

	if(target_mob in impacted_mobs)
		return

	// Accuracy here is inverted as accuracy is being applied as a negative miss_chance_mod.
	// This means that, accuracy negates evasion 1:1 when it comes to PvP combat (or for PvE combat if you give a mob natural evasion)
	// Things that affect accuracy: gun_accuracy_mod species var (Bad Shot/Eagle Eye), Fear, Gun Accuracy.
	// +accuracy = higher chance to hit through evasion. -accuracy = lower chance to hit through evasion.
	// These ONLY matter if the mob you are attacking has evasion OR if it's coming from a non-living attacker (Mines/Turrets)
	// The get_zone_with_miss_chance() proc is HIGHLY variable and can be changed server to server with multiple simple var switches built in without having to do specialty code or multiple edits.
	var/miss_chance = (-accuracy + miss_modifier) //Chance to miss the target. Higher
	var/hit_zone = get_zone_with_miss_chance(def_zone, target_mob, miss_chance, ranged_attack=(distance > 1 || original() != target_mob), force_hit = !can_miss, attacker = firer) //if the projectile hits a target we weren't originally aiming at then retain the chance to miss

	var/result = PROJECTILE_FORCE_MISS
	if(hit_zone)
		def_zone = hit_zone //set def_zone, so if the projectile ends up hitting someone else later (to be implemented), it is more likely to hit the same part
		result = target_mob.bullet_act(src, def_zone)

	if(!istype(target_mob))
		return FALSE // Mob deleted itself or something.
	if(QDELETED(src))
		return TRUE // bullet_act() used the projectile up: the hit is done, and its messages, log and sound would read a deleted object

	// Safe to add the target to the list that is soon to be poofed. No double jeopardy, pixel projectiles.
	if(islist(impacted_mobs))
		rel_add(src, nameof(impacted_mobs), target_mob)

	if(result == PROJECTILE_FORCE_MISS)
		if(!silenced)
			act_message(src, target_mob, others = span_infoplain(span_bold("%U%") + " misses %T% narrowly!"))
			play_sfx(target_mob, SFX_BULLET_MISS)
		return FALSE

	var/impacted_organ = parse_zone(def_zone)
	if(isanimal(target_mob))
		var/mob/living/simple_mob/SM = target_mob
		var/datum/decl/mob_organ_names/organ_plan = SM.organ_names
		impacted_organ = pick(TYPE_TABLE_GET(organ_plan, mob_organ_hit_zones))

	//hit messages
	if(silenced)
		playsound(target_mob, sounds_of(src).hit, 5, 1, -1)
		to_chat(target_mob, span_critical("You've been hit in the [impacted_organ] by \the [src]!"))
	else
		var/volume = vol_by_damage()
		playsound(target_mob, sounds_of(src).hit, volume, 1, -1)
		// X has fired Y is now given by the guns so you cant tell who shot you if you could not see the shooter
		act_message(target_mob, src, MSG_SELF(span_critical("You've been hit in the [impacted_organ] by %T%!")), \
			MSG_OTHERS(span_danger("%U% was hit in the [impacted_organ] by %T%!")))

	//admin logs
	if(!handling_of(src).no_attack_log)
		var/atom/movable/shooter = firer
		if(ismob(shooter) && istype(target_mob))
			add_attack_logs(shooter, target_mob, "Shot with \a [src.type] projectile")

	if(dephasing)
		target_mob.phase_in() //If the mob is phased, dephase them. If they're not phased, this does nothing.

	//sometimes bullet_act() will want the projectile to continue flying
	if (result == PROJECTILE_CONTINUE)
		return FALSE

	return TRUE

/obj/item/projectile/proc/launch_projectile(atom/target, target_zone as text, atom/movable/user, params as text, angle_override as num, forced_spread = 0 as num) as /list /*returns: list(/atom)*/

	if(!get_turf(user) && !get_turf(src)) // if both the user of the projectile AND the projectile itself are in nullspace, don't fire, just remove ourselves
		expire(0.1 SECONDS)
		return //fire returns nothing, so neither do we need to

	rel_set(src, nameof(original), target)
	def_zone = check_zone(target_zone)
	rel_set(src, nameof(firer), user)
	var/direct_target
	if(get_turf(target) == get_turf(src))
		direct_target = target

	if(use_submunitions && length(submunitions))
		var/temp_min_spread = 0
		if(force_max_submunition_spread)
			temp_min_spread = submunition_spread_max
		else
			temp_min_spread = submunition_spread_min

		var/damage_override = null

		if(spread_submunition_damage)
			damage_override = damage
			if(nodamage)
				damage_override = 0

			var/projectile_count = 0

			for(var/proj in submunitions)
				projectile_count += LAZYACCESS(submunitions, proj)

			damage_override = round(damage_override / max(1, projectile_count))

		for(var/path in submunitions)
			for(var/count = 1 to LAZYACCESS(submunitions, path))
				var/obj/item/projectile/SM = new path(get_turf(loc))
				SM.shot_from = shot_from
				SM.silenced = silenced
				SM.dispersion = rand(temp_min_spread, submunition_spread_max) / 10
				if(!isnull(damage_override))
					SM.damage = damage_override
				SM.launch_projectile(target, target_zone, user, params, angle_override)

	preparePixelProjectile(target, user? user : get_turf(src), params, forced_spread)
	return fire(angle_override, direct_target)

//called to launch a projectile from a gun
/obj/item/projectile/proc/launch_from_gun(atom/target, target_zone as text, mob/user, params, angle_override as num, forced_spread as num, obj/item/gun/launcher) as /list /*returns: list(/atom)*/

	shot_from = launcher.name
	silenced |= launcher.silenced // Silent bullets (e.g., BBs) are always silent
	if(user)
		rel_set(src, nameof(firer), user)

	return launch_projectile(target, target_zone, user, params, angle_override, forced_spread)

/obj/item/projectile/proc/launch_projectile_from_turf(atom/target, target_zone as text, atom/movable/user, params as text, angle_override as num, forced_spread = 0 as num) as /list /*returns: list(/atom)*/
	rel_set(src, nameof(original), target)
	def_zone = check_zone(target_zone)
	rel_set(src, nameof(firer), user)
	var/direct_target
	if(get_turf(target) == get_turf(src))
		direct_target = target

	if(use_submunitions && length(submunitions))
		var/temp_min_spread = 0
		if(force_max_submunition_spread)
			temp_min_spread = submunition_spread_max
		else
			temp_min_spread = submunition_spread_min

		var/damage_override = null

		if(spread_submunition_damage)
			damage_override = damage
			if(nodamage)
				damage_override = 0

			var/projectile_count = 0

			for(var/proj in submunitions)
				projectile_count += LAZYACCESS(submunitions, proj)

			damage_override = round(damage_override / max(1, projectile_count))

		for(var/path in submunitions)
			for(var/count = 1 to LAZYACCESS(submunitions, path))
				var/obj/item/projectile/SM = new path(get_turf(loc))
				SM.shot_from = shot_from
				SM.silenced = silenced
				SM.dispersion = rand(temp_min_spread, submunition_spread_max) / 10
				if(!isnull(damage_override))
					SM.damage = damage_override
				SM.launch_projectile_from_turf(target, target_zone, user, params, angle_override)

	preparePixelProjectile(target, get_turf(src), params, forced_spread)
	return fire(angle_override, direct_target)

// Makes a brief effect sprite appear when the projectile hits something solid.
/obj/item/projectile/proc/impact_visuals(atom/A, hit_x, hit_y) as null
	if(impact_effect_type && !hitscan) // Hitscan things have their own impact sprite.
		if(isnull(hit_x) && isnull(hit_y))
			if(trajectory)
				// Effect goes where the projectile 'stopped'.
				hit_x = A.pixel_x + trajectory.return_px()
				hit_y = A.pixel_y + trajectory.return_py()
			else if(A == original())
				// Otherwise it goes where the person who fired clicked.
				hit_x = A.pixel_x + p_x - 16
				hit_y = A.pixel_y + p_y - 16
			else
				// Otherwise it'll be random.
				hit_x = A.pixel_x + rand(-8, 8)
				hit_y = A.pixel_y + rand(-8, 8)
		new impact_effect_type(get_turf(A) || get_turf(src), src, hit_x, hit_y) // the target may be gone by now (a hit that destroyed it)

/obj/item/projectile/proc/impact_sounds(atom/A) as null
	if(hitsound_wall && !ismob(A)) // Mob sounds are handled in attack_mob().
		var/volume = CLAMP(vol_by_damage() + 20, 0, 100)
		if(silenced)
			volume = 5
		playsound(A, hitsound_wall, volume, 1, -1)

#undef MOVES_HITSCAN
#undef MUZZLE_EFFECT_PIXEL_INCREMENT

// === merged from projectile_ch.dm during hard-fork de-suffix (verified no override-order change) ===
/obj/item/projectile/bullet/pellet/shotgun/silver
	name = "shrapnel"
	fire_sound = SFX_WEAPONS_WEAPONSOUNDS_SHOTGUNSHOT
	damage = 10
	mob_bonus_damage = 16 // Potential 156 Damage against demons at point blank.
	pellets = 6
	range_step = 1
	spread_step = 20

CAPABILITIES(/obj/item/projectile/bullet/pellet/shotgun/silver)
	configure(item_combat(embed_chance = -1))

// === merged from projectile_fluff.dm during hard-fork de-suffix (manually verified: no middle override of the affected member) ===
/obj/item/projectile
	speed = 1.5 // Movespeed is in Deciseconds per movement. Lower is faster. default was 0.8, but we had it at 3.0 for a while.

// Tracer points (beam_segments, in path order); cleanup_beam_segments() deletes them in lifecycle_prerelease().

/// the beam_index this refers to (a relation view: null once it is deleted).
/obj/item/projectile/proc/beam_index() as /datum/point
	return beam_index

/// last turf touched during hitscanning. (a relation view: null once it is deleted).
/obj/item/projectile/proc/hitscan_last() as /turf
	return hitscan_last

/// the homing_target this refers to (a relation view: null once it is deleted).
/obj/item/projectile/proc/homing_target() as /atom
	return homing_target

/// the my_case this refers to (a relation view: null once it is deleted).
/obj/item/projectile/proc/my_case() as /obj/item/ammo_casing
	return my_case

/// the original target clicked (a relation view: null once it is deleted).
/obj/item/projectile/proc/original() as /atom
	return original

// A casing owns its bullet (BB, a default child); my_case is the bullet's one-sided view back.
