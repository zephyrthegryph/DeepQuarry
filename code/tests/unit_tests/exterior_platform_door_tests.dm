// The platform's room is reachable (doc/rewrite/proposals/continuous_space.md step 2, "the Salvage room has no door"): the workplace bake keeps
// the template's outer wall a wall, so the exterior route cuts a door when it loads the platform (cut_platform_door(),
// code/world/systems/mapping_exterior.dm). The room has no APC, so the door is an unpowered external airlock a crowbar forces.

/// The route loads the Salvage workplace as its platform and cuts one door, in the wall facing the anchor deck, onto the room's floor; a body
/// floating outside forces it as a crowbar does (no power and no bolts: pry_blocked() is null; a powered open is refused), pulls itself in
/// and stands in the room. The door closes behind it and the room holds its air while it is shut.
/datum/unit_test/exterior/platform_room_reachable/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/platform_room_reachable/proc/exercise() as null
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_platform)
	TEST_ASSERT_NOTNULL(R, "the route with a platform starts")
	if(!R)
		return
	var/width = R.platform_template?.width
	var/height = R.platform_template?.height
	TEST_ASSERT(width > 2 && height > 2, "the platform template has a size ([width]x[height])")
	// The platform is west of the deck (platform_x -40): its door is on its east side.
	var/list/doors /*: list(/obj/machinery/door/airlock/external) */ = list()
	for(var/cx in R.platform_x to R.platform_x + width - 1)
		for(var/cy in R.platform_y to R.platform_y + height - 1)
			var/turf/T = R.owner_turf(cx, cy)
			for(var/obj/machinery/door/airlock/external/door in T)
				doors += door
	TEST_ASSERT_EQUAL(length(doors), 1, "one door was cut in the platform's wall")
	if(length(doors) != 1)
		return
	var/obj/machinery/door/airlock/external/door = doors[1]
	var/turf/door_turf = get_turf(door)
	var/list/at /*: list(num) */ = R.canonical_of(door_turf)
	TEST_ASSERT_EQUAL(at[1], R.platform_x + width - 1, "the door is in the east wall, the side facing the deck")
	TEST_ASSERT(at[2] > R.platform_y && at[2] < R.platform_y + height - 1, "and not in a corner ([at[2]])")
	TEST_ASSERT_EQUAL(door.dir, EAST, "it faces out")
	TEST_ASSERT(istype(door_turf, /turf/simulated/floor), "the wall cell became floor under it ([door_turf.type])")
	var/turf/inside = R.owner_turf(at[1] - 1, at[2])
	var/turf/outside = R.owner_turf(at[1] + 1, at[2])
	TEST_ASSERT(istype(inside, /turf/simulated/floor), "the room's floor is inside the door ([inside?.type])")
	TEST_ASSERT(istype(outside, /turf/space), "open space is outside it ([outside?.type])")
	var/area/room = get_area(inside)
	TEST_ASSERT_EQUAL(room.name, "Salvage", "inside is the Salvage room")
	TEST_ASSERT(door.density, "the door starts shut")
	TEST_ASSERT(!door.power_systems_on(), "it is unpowered like the room (no APC)")
	TEST_ASSERT(!door.open(), "an ordinary open is refused without power")
	TEST_ASSERT_NULL(door.pry_blocked(null), "a crowbar can force it (no power, no bolts)")
	var/datum/gas_mixture/air = inside.return_air()
	var/moles_before = air ? air.total_moles() : 0
	TEST_ASSERT(moles_before > 0, "the shut room holds air ([moles_before] mol)")
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, outside)
	door.set_autoclose(FALSE)
	door.open(TRUE) // what pry_forced() does for a crowbar
	test_time(2 SECONDS)
	TEST_ASSERT(!door.density, "the forced door is open")
	TEST_ASSERT(step(body, WEST), "the body pulls itself into the doorway")
	TEST_ASSERT_EQUAL(get_turf(body), door_turf, "it is in the doorway")
	TEST_ASSERT(step(body, WEST), "and steps into the room")
	TEST_ASSERT_EQUAL(get_turf(body), inside, "it stands on the room's floor")
	TEST_ASSERT_EQUAL(get_area(body), room, "in the Salvage room")
	door.close(TRUE)
	test_time(2 SECONDS)
	TEST_ASSERT(door.density, "the door shuts behind it")
	log_test("EXTERIOR platform door at canonical [at[1]],[at[2]] ([door_turf.type]); room air before [moles_before] mol")
