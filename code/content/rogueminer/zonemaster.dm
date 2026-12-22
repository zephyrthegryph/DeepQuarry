//////////////////////////////
// The zonemaster object, spawned to track the zone and
// clean/populate the zone with asteroids and loot
//////////////////////////////

/datum/rogue/zonemaster
	//our area
	var/tmp/area/asteroid/rogue/myarea
	var/tmp/obj/effect/shuttle_landmark/myshuttle_landmark

	//world.time
	var/prepared_at = 0 as num

	//accepting shuttles
	var/ready = 0 as num

	//completely empty
	var/clean = 1 as num

	//scored or not
	var/scored = 0 as num

	//for scoring
	var/list/mineral_rocks //: list(/turf)
	var/list/spawned_mobs //: list(/mob/living/simple_mob|null)
	var/original_mobs = 0 as num

	//in-use spawns from the area
	/// Relation lists: the spawners enabled for this preparation.
	var/list/obj/asteroid_spawner/rockspawns
	var/list/obj/rogue_mobspawner/mobspawns

/datum/rogue/zonemaster/New(area/asteroid/rogue/A)
	ASSERT(A)
	myarea = A
	rel_set(src, nameof(myshuttle_landmark), locate_within(myarea(), /obj/effect/shuttle_landmark))
	if(!istype(myshuttle_landmark(), /obj/effect/shuttle_landmark))
		WARNING("Zonemaster cannot find a shuttle landmark in its area '[A]'")
	after(src, 1 SECOND, PROC_REF(report_clean)) //This is called from controller New() and freaks out if this calls back too fast.

///////////////////////////////
///// Utility Procs ///////////
///////////////////////////////

/datum/rogue/zonemaster/proc/is_occupied() as num
	var/humans = 0
	for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_HUMANS))
		if(H.stat >= DEAD) //Conditions for exclusion here, like if disconnected people start blocking it.
			continue
		var/area/A = get_area(H)
		if(A == myarea()) //The loc of a turf is the area it is in.
			humans++
	return humans

///////////////////////////////
///// Asteroid Generation /////
///////////////////////////////
/datum/rogue/zonemaster/proc/generate_asteroid(core_min = 2 as num, core_max = 5 as num) as /datum/rogue/asteroid
	//Chance for a predefined structure instead, more common later
	if(prob(GLOB.rm_controller.diffstep*4))
		GLOB.rm_controller.dbg("ZM(ga): Fell into prefab asteroid chance.")
		var/prefab /*: path /datum/rogue/asteroid/predef */ = pick(GLOB.rm_controller.prefabs["tier[GLOB.rm_controller.diffstep]"])
		GLOB.rm_controller.dbg("ZM(ga): Picked [prefab] as the prefab.")
		var/prefabinst = new prefab(null)
		return prefabinst

	var/datum/rogue/asteroid/A = new(rand(core_min,core_max))
	GLOB.rm_controller.dbg("ZM(ga): New asteroid with C:[A.coresize], TW:[A.type_wall].")

	//Add the core to the asteroid's map
	GLOB.rm_controller.dbg("ZM(ga): Starting core generation for [A.coresize] size core..")
	for(var/x = 1, x <= A.coresize, x++)
		for(var/y = 1, y <= A.coresize, y++)
			GLOB.rm_controller.dbg("ZM(ga): Doing core-relative [x],[y] at [A.coresize+x],[A.coresize+y], [A.type_wall].")
			A.spot_add(A.coresize+x, A.coresize+y, A.type_wall)

	var/max_armlen = A.coresize - 1 //Can tweak to change appearance.

	//Add the arms to the asteroid's map
	//Vertical arms
	for(var/x = A.coresize+1, x <= A.coresize*2, x++) //Start at leftmost side of core, work towards higher X.
		GLOB.rm_controller.dbg("ZM(ga): Vert arms. My current column is x:[x].")
		var/B_arm = rand(0,max_armlen)
		var/T_arm = rand(0,max_armlen)
		GLOB.rm_controller.dbg("ZM(ga): B/T. Going to make B:[B_arm], T:[T_arm] for x:[x].")

		//Bottom arm
		for(var/y = A.coresize, y > A.coresize-B_arm, y--) //Start at bottom edge of the core, work towards lower Y.
			A.spot_add(x,y,A.type_wall)
		//Top arm
		for(var/y = (A.coresize*2)+1, y < ((A.coresize*2)+1)+T_arm, y++) //Start at top edge of the core, work towards higher Y.
			A.spot_add(x,y,A.type_wall)


	//Horizontal arms
	for(var/y = A.coresize+1, y <= A.coresize*2, y++) //Start at lower side of core, work towards higher Y.
		GLOB.rm_controller.dbg("ZM(ga): Horiz arms. My current row is y:[y].")
		var/R_arm = rand(0,max_armlen)
		var/L_arm = rand(0,max_armlen)
		GLOB.rm_controller.dbg("ZM(ga): R/L. Going to make R:[R_arm], L:[L_arm] for y:[y].")

		//Right arm
		for(var/x = (A.coresize*2)+1, x <= ((A.coresize*2)+1)+R_arm, x++) //Start at right edge of core, work towards higher X.
			A.spot_add(x,y,A.type_wall)
		//Left arm
		for(var/x = A.coresize, x > A.coresize-L_arm, x--) //Start at left edge of core, work towards lower X.
			A.spot_add(x,y,A.type_wall)


	//Diagonals
	// hao do

	GLOB.rm_controller.dbg("ZM(ga): Asteroid generation done.")
	return A

/datum/rogue/zonemaster/proc/place_asteroid(datum/rogue/asteroid/A,obj/asteroid_spawner/SP) as null
	ASSERT(SP && A)

	GLOB.rm_controller.dbg("ZM(pa): Placing at point [SP.x],[SP.y],[SP.z].")
	rel_set(SP, nameof(SP.myasteroid), A)

	//Bottom-left corner of our bounding box
	var/BLx = SP.x - (A.width/2)
	var/BLy = SP.y - (A.width/2)
	GLOB.rm_controller.dbg("ZM(pa): BLx is [BLx], BLy is [BLy].")

	GLOB.rm_controller.dbg("ZM(pa): The asteroid has [A.map.len] X-lists.")

	// The asteroid is planned as data (the final turf of each cell and what is created on it), then placed as one load.
	var/list/types /*: list(/turf = path) */ = list()
	var/list/things = list()
	for(var/Ix=1, Ix <= A.map.len, Ix++)
		var/list/curr_x /*: list(list(path)) */ = A.map[Ix]
		GLOB.rm_controller.dbg("ZM(pa): Now doing X:[Ix] which has [curr_x.len] Y-lists.")

		for(var/Iy=1, Iy <= curr_x.len, Iy++)
			var/list/curr_y = curr_x[Iy]
			GLOB.rm_controller.dbg("ZM(pa): Now doing Y:[Iy] which has [curr_y.len] items.")

			var/turf/spot = locate(BLx+Ix, BLy+Iy, SP.z)
			if(!isturf(spot))
				continue

			for(var/T in curr_y)
				if(ispath(T,/turf))
					GLOB.rm_controller.dbg("ZM(pa): Planning [T] over [spot.type] at [spot.x],[spot.y].")
					types[spot] = T
				else
					GLOB.rm_controller.dbg("ZM(pa): Planning [T] on [spot.x],[spot.y].")
					LAZYADD(things[spot], T)

	// Contents of a cell are only made where the cell is placed; a cell with contents but no turf of its own keeps its turf.
	for(var/turf/spot as anything in things)
		if(!types[spot])
			types[spot] = spot.type
	place_turfs(types, things = things, clear = FALSE, label = "rogueminer asteroid")
	for(var/turf/spot as anything in types)
		var/turf/placed = locate(spot.x, spot.y, spot.z)
		if(placed.type == /turf/simulated/mineral/vacuum)
			place_resources(placed)

/datum/rogue/zonemaster/proc/place_resources(turf/simulated/mineral/M) as null
	#define XENOARCH_SPAWN_CHANCE 0.3
	#define DIGSITESIZE_LOWER 4
	#define DIGSITESIZE_UPPER 12
	#define ARTIFACTSPAWNNUM_LOWER 1
	#define ARTIFACTSPAWNNUM_UPPER 1 //Replace with difficulty-based ones.

	if(!M.mineral() && prob(GLOB.rm_controller.diffstep_chances[GLOB.rm_controller.diffstep])) //Difficulty translates directly into ore chance
		GLOB.rm_controller.dbg("ZM(par): Adding mineral to [M.x],[M.y].")
		if(GLOB.rm_controller.diffstep >= 3)
			M.turf_resource_types |= TURF_HAS_RARE_ORE
			M.make_ore(TRUE)
		else
			M.turf_resource_types |= TURF_HAS_ORE
			M.make_ore()
		rel_add(src, nameof(mineral_rocks), M)
		//If above difficulty threshold make rare ore instead (M.turf_resource_types |= TURF_HAS_RARE_ORE)
	//Increase with difficulty etc

	if(!M.density)
		return

	if(isnull(M.geologic_data))
		rel_set(M, nameof(M.geologic_data), geosample_of(M))

	if(!prob(XENOARCH_SPAWN_CHANCE))
		return

	var/farEnough = 1
	for(var/turf/T as anything in xenoarch_digsite_spawning_turfs())
		if(T in exterior_range(5, M))
			farEnough = 0
			break
	if(!farEnough)
		return

	rel_add(SSxenoarch, nameof(/datum/system/xenoarch::digsite_spawning_turfs), M)

	var/digsite = get_random_digsite_type()
	var/target_digsite_size = rand(DIGSITESIZE_LOWER, DIGSITESIZE_UPPER)

	var/list/processed_turfs /*: list(/turf/simulated/mineral) */ = list()
	var/list/turfs_to_process /*: list(/turf|/turf/simulated/mineral|null) */ = list(M)

	var/list/viable_adjacent_turfs /*: list(/turf) */ = list()
	if(target_digsite_size > 1)
		for(var/turf/simulated/mineral/T in exterior_orange(2, M))
			if(!T.density)
				continue
			if(T.finds)
				continue
			if(T in processed_turfs)
				continue
			viable_adjacent_turfs.Add(T)

		target_digsite_size = min(target_digsite_size, viable_adjacent_turfs.len)

	for(var/i = 1 to target_digsite_size)
		turfs_to_process += pick_n_take(viable_adjacent_turfs)

	while(turfs_to_process.len)
		var/turf/simulated/mineral/archeo_turf = pop(turfs_to_process)
		GLOB.rm_controller.dbg("ZM(par): Adding archeo find to [M.x],[M.y].")
		processed_turfs.Add(archeo_turf)
		if(isnull(archeo_turf.finds))
			if(prob(50))
				rel_add(archeo_turf, nameof(archeo_turf.finds), new /datum/find(digsite, rand(10, 190)))
			else if(prob(75))
				rel_add(archeo_turf, nameof(archeo_turf.finds), new /datum/find(digsite, rand(10, 90)))
				rel_add(archeo_turf, nameof(archeo_turf.finds), new /datum/find(digsite, rand(110, 190)))
			else
				rel_add(archeo_turf, nameof(archeo_turf.finds), new /datum/find(digsite, rand(10, 50)))
				rel_add(archeo_turf, nameof(archeo_turf.finds), new /datum/find(digsite, rand(60, 140)))
				rel_add(archeo_turf, nameof(archeo_turf.finds), new /datum/find(digsite, rand(150, 190)))

			//sometimes a find will be close enough to the surface to show
			var/datum/find/F = archeo_turf.finds[1]
			if(F.excavation_required <= F.view_range)
				archeo_turf.set_archaeo_overlay("overlay_archaeo[rand(1,3)]")

		//have a chance for an artifact to spawn here, but not in plant digsites
		if(isnull(M.artifact_find) && digsite != DIGSITE_GARDEN)
			rel_add(SSxenoarch, nameof(/datum/system/xenoarch::artifact_spawning_turfs), archeo_turf)

	//create artifact machinery
	var/num_artifacts_spawn = rand(ARTIFACTSPAWNNUM_LOWER, ARTIFACTSPAWNNUM_UPPER)
	while(length(xenoarch_artifact_spawning_turfs()) > num_artifacts_spawn)
		rel_remove(SSxenoarch, nameof(/datum/system/xenoarch::artifact_spawning_turfs), pick(xenoarch_artifact_spawning_turfs()))

	var/list/artifact_turfs /*: list(/turf/simulated/mineral) */ = xenoarch_artifact_spawning_turfs()
	var/list/artifacts_spawnturf_temp /*: list(/turf/simulated/mineral) */ = length(artifact_turfs) ? artifact_turfs.Copy() : list()
	while(artifacts_spawnturf_temp.len > 0)
		var/turf/simulated/mineral/artifact_turf = pop(artifacts_spawnturf_temp)
		rel_set(artifact_turf, nameof(artifact_turf.artifact_find), new /datum/artifact_find())

	#undef XENOARCH_SPAWN_CHANCE
	#undef DIGSITESIZE_LOWER
	#undef DIGSITESIZE_UPPER
	#undef ARTIFACTSPAWNNUM_LOWER
	#undef ARTIFACTSPAWNNUM_UPPER //Replace with difficulty-based ones.

///////////////////////////////
///// Zone Population /////////
///////////////////////////////

//Overall 'prepare' proc (marks as ready)
/datum/rogue/zonemaster/proc/prepare_zone() as /area/asteroid/rogue
	GLOB.rm_controller.unmark_clean(src)
	GLOB.rm_controller.dbg("ZM(p): Preparing zone with difficulty level [GLOB.rm_controller.diffstep].")


	GLOB.rm_controller.dbg("ZM(p): Randomizing spawns.")
	randomize_spawns()
	GLOB.rm_controller.dbg("ZM(p): [length(rockspawns)] picked.")
	for(var/obj/asteroid_spawner/SP in rockspawns)
		GLOB.rm_controller.dbg("ZM(p): Creating asteroid for [SP.x],[SP.y],[SP.z].")
		var/datum/rogue/asteroid/A = generate_asteroid()
		GLOB.rm_controller.dbg("ZM(p): Placing asteroid.")
		place_asteroid(A,SP)

	for(var/obj/rogue_mobspawner/SP in mobspawns?.Copy())
		GLOB.rm_controller.dbg("ZM(p): Spawning mob at [SP.x],[SP.y],[SP.z].")
		//Make sure we can spawn a spacemob here
		if(!istype(get_turf(SP),/turf/space))
			GLOB.rm_controller.dbg("ZM(p): Turf blocking mob spawn at [SP.x],[SP.y],[SP.z].")
			rel_remove(src, nameof(mobspawns), SP)
			for(var/obj/rogue_mobspawner/NS in myarea().mob_spawns)
				if(NS in mobspawns)
					continue
				if(istype(get_turf(NS),/turf/space))
					SP = NS
					break
		if(SP)
			GLOB.rm_controller.dbg("ZM(p): Got a mob spawnpoint, so picking a type.")
			var/mobchoice = pickweight(GLOB.rm_controller.mobs["tier[GLOB.rm_controller.diffstep]"])
			GLOB.rm_controller.dbg("ZM(p): Picked [mobchoice] to spawn.")
			var/mob/living/newmob = new mobchoice(get_turf(SP))
			newmob.set_faction(FACTION_ASTEROID_BELT)
			rel_add(src, nameof(spawned_mobs), newmob)

	GLOB.rm_controller.dbg("ZM(p): Zone generation done.")
	log_world("RM(stats): PREP [myarea()] at [world.time] with [length(spawned_mobs)] mobs, [length(mineral_rocks)] minrocks, total of [length(rockspawns)] rockspawns, [length(mobspawns)] mobspawns.") //DEBUG code for playtest stats gathering.
	STAMP(src, prepared_at, CLOCK_WORLD)
	GLOB.rm_controller.mark_ready(src)
	return myarea()

//Randomize the landmarks that are enabled
/datum/rogue/zonemaster/proc/randomize_spawns(chance = 50 as num) as /area/asteroid/rogue
	GLOB.rm_controller.dbg("ZM(rs): Previously [length(rockspawns)] rockspawns.")
	rel_clear(src, nameof(rockspawns))
	GLOB.rm_controller.dbg("ZM(rs): Now [length(rockspawns)] rockspawns.")
	for(var/obj/asteroid_spawner/SP in myarea().asteroid_spawns)
		if(prob(chance))
			rel_add(src, nameof(rockspawns), SP)
	GLOB.rm_controller.dbg("ZM(rs): Picked [length(rockspawns)] new rockspawns with [chance]% chance.")

	GLOB.rm_controller.dbg("ZM(rs): Previously [length(mobspawns)] mobspawns.")
	rel_clear(src, nameof(mobspawns))
	GLOB.rm_controller.dbg("ZM(rs): Now [length(mobspawns)] mobspawns.")
	for(var/obj/rogue_mobspawner/SP in myarea().mob_spawns)
		if(prob(GLOB.rm_controller.diffstep_chances[GLOB.rm_controller.diffstep]))
			rel_add(src, nameof(mobspawns), SP)
			original_mobs++
	GLOB.rm_controller.dbg("ZM(rs): Picked [length(mobspawns)] new mobspawns with [chance]% chance.")
	return myarea()

///////////////////////////////
///// Zone Cleaning ///////////
///////////////////////////////
/datum/rogue/zonemaster/proc/score_zone(bonus = 10 as num) as num
	GLOB.rm_controller.dbg("ZM(sz): Scoring zone with area [myarea()].")
	scored = 1
	var/tally = bonus

	//Ore-bearing rocks that were mined
	for(var/turf/T in mineral_rocks)
		var/has_minerals = 0
		for(var/atom/contained_atom in contents_of(T))
			if(istype(contained_atom,/obj/effect/mineral))
				has_minerals++
				break
		if(has_minerals == 0)
			tally += RM_DIFF_VALUE_ORE

	rel_clear(src, nameof(mineral_rocks)) //For good measure, to prevent rescoring.

	for(var/I = 1, I <= length(spawned_mobs), I++)
		if(isnull(LAZYACCESS(spawned_mobs, I)))
			tally += RM_DIFF_VALUE_MOB //Mobs so annihilated they were deleted
			GLOB.rm_controller.dbg("ZM(sz): Scoring one mob annihilated.")
		if(istype(LAZYACCESS(spawned_mobs, I),/mob))
			var/mob/M = LAZYACCESS(spawned_mobs, I)
			if(M.stat != CONSCIOUS) //Knocked out or dead or anything other than normal
				tally += RM_DIFF_VALUE_MOB
				GLOB.rm_controller.dbg("ZM(sz): Scoring one mob dead.")

	rel_clear(src, nameof(spawned_mobs))
	original_mobs = 0

	GLOB.rm_controller.adjust_difficulty(tally)
	GLOB.rm_controller.dbg("ZM(sz): Finished scoring and adjusted by [tally].")
	log_world("RM(stats): SCORE [myarea()] for [tally].") //DEBUG code for playtest stats gathering.
	return tally

//Overall 'destroy' proc (marks as unready)
/datum/rogue/zonemaster/proc/clean_zone(delay = 1 as num) as /area/asteroid/rogue
	GLOB.rm_controller.dbg("ZM(cz): Cleaning zone with area [myarea()].")
	log_world("RM(stats): CLEAN start [myarea()] at [world.time] prepared at [prepared_at].") //DEBUG code for playtest stats gathering.
	GLOB.rm_controller.unmark_ready(src)

	//Cut these lists so qdel can dereference the things properly
	rel_clear(src, nameof(mineral_rocks))
	rel_clear(src, nameof(spawned_mobs))
	rel_clear(src, nameof(rockspawns))
	rel_clear(src, nameof(mobspawns))

	clean_pass(delay, 1)
	return myarea()

/// One cleaning pass: turfs to space at once, then the objects one per `delay`.
/// The second pass catches what the first uncovered ("a deletion so nice that I give it twice").
/datum/rogue/zonemaster/proc/clean_pass(delay as num, pass as num) as null
	var/static/list/ignored /*: list(path) */ = list(
	/obj/asteroid_spawner,
	/obj/rogue_mobspawner,
	/obj/effect/shuttle_landmark,
	/obj/effect/step_trigger/teleporter/roguemine_loop/north,
	/obj/effect/step_trigger/teleporter/roguemine_loop/south,
	/obj/effect/step_trigger/teleporter/roguemine_loop/east,
	/obj/effect/step_trigger/teleporter/roguemine_loop/west)

	var/list/doomed /*: list(/atom) */ = list()
	var/list/to_space /*: list(/turf = path) */ = list()
	for(var/atom/I in myarea().contents)
		if(I.type == /turf/space)
			continue
		if(isturf(I))
			to_space[I] = /turf/space
			continue
		else if(!atom_rules_of(I).simulated)
			continue
		else if(I.type in ignored)
			continue
		doomed += I
	if(length(to_space))
		place_turfs(to_space, clear = FALSE, label = "rogueminer zone clean", tell_universe = TRUE)
	clean_atom(doomed, 1, delay, pass)

/// Cleans doomed[index], then the next one `delay` later; after the last, the next pass (or the end).
/datum/rogue/zonemaster/proc/clean_atom(list/doomed /*: list(/atom) */, index as num, delay as num, pass as num) as null
	if(index <= length(doomed))
		var/atom/I = doomed[index]
		if(!QDELETED(I))
			spent(I)
	if(index < length(doomed))
		after(src, delay, PROC_REF(clean_atom), with = list(doomed, index + 1, delay, pass))
	else if(pass == 1)
		clean_second_pass()
	else
		clean_done()

/datum/rogue/zonemaster/proc/clean_second_pass() as null
	clean_pass(1, 2)

/datum/rogue/zonemaster/proc/clean_done() as /area/asteroid/rogue
	//Clean up vars
	scored = 0
	original_mobs = 0
	prepared_at = 0

	log_world("RM(stats): CLEAN done [myarea()] at [world.time].") //DEBUG code for playtest stats gathering.

	GLOB.rm_controller.dbg("ZM(cz): Finished cleaning up zone area [myarea()].")
	GLOB.rm_controller.mark_clean(src)
	return myarea()

///////////////////////////////
///// Mysterious Mystery //////
///////////////////////////////

//Throw a meteor at a player in the zone

/datum/rogue/zonemaster/proc/report_clean() as null
	GLOB.rm_controller.mark_clean(src)

/// Accessor for the myarea var.
/datum/rogue/zonemaster/proc/myarea() as /area/asteroid/rogue
	return myarea

/// Accessor for the myshuttle_landmark var.
/datum/rogue/zonemaster/proc/myshuttle_landmark() as /obj/effect/shuttle_landmark
	return myshuttle_landmark


CAPABILITIES(/datum/rogue/zonemaster)
	ref_many(nameof(rockspawns))
	ref_many(nameof(mobspawns))
	ref_many(nameof(mineral_rocks))
	ref_one(nameof(myshuttle_landmark))
	ref_many(nameof(spawned_mobs))
