// The station lifecycle owner (code/content/expedition/expedition_station.dm) and the protection
// contract of a wipe. None of these builds a station: they use the level pool, hand-made site
// records on levels that do not exist, and a mob in a locker.

/// A whole contiguous run is reused; a fragmented pool offers none.
/datum/unit_test/expedition_level_run_reuses_whole_runs

/datum/unit_test/expedition_level_run_reuses_whole_runs/Run()
	var/list/run = expedition_level_run(list(21, 23, 24, 25, 27), 3)
	TEST_ASSERT(length(run) == 3 && run[1] == 23 && run[3] == 25, "A run of three was not found in a pool holding 23-25: [json_encode(run)]")
	TEST_ASSERT_NULL(expedition_level_run(list(21, 23, 25, 27), 2), "A fragmented pool offered a run of two")
	run = expedition_level_run(list(30, 29), 2)
	TEST_ASSERT(length(run) == 2 && run[1] == 29, "A run was not found when the pool is out of order: [json_encode(run)]")
	TEST_ASSERT_NULL(expedition_level_run(list(), 1), "An empty pool offered a level")
	// What a station takes: the run when there is one (a contiguous pool builds what it always built), else any levels in pool order.
	var/list/taken = expedition_station_levels(list(21, 23, 24, 25, 27), 3)
	TEST_ASSERT_EQUAL(json_encode(taken), json_encode(list(23, 24, 25)), "A pool holding a run did not give the run")
	taken = expedition_station_levels(list(27, 21, 25, 23), 3)
	TEST_ASSERT_EQUAL(json_encode(taken), json_encode(list(27, 21, 25)), "A fragmented pool did not give its first levels in pool order (deck order)")
	TEST_ASSERT_NULL(expedition_station_levels(list(21, 23), 3), "A pool of two gave three decks")
	TEST_ASSERT(!expedition_levels_contiguous(list(27, 21)) && expedition_levels_contiguous(list(21, 22, 23)), "The contiguity trace reads levels wrong")

/// One reservation holds a station's capacity and pooled levels, a fragmented pool gives the whole
/// station on levels that are not neighbours (continuous_space.md step 4: the deck links hold the
/// order), a run is still taken first, the cap gives fewer decks, a second growing stack is refused,
/// and an abort from the reserved state returns everything.
/datum/unit_test/expedition_station_reservation_is_returned

/datum/unit_test/expedition_station_reservation_is_returned/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/list/real_pool = SSexpedition.free_z
	defer_cleanup(null, GLOBAL_PROC_REF(test_restore_expedition_pool), real_pool)
	// Levels far past the world's: nothing here touches a turf.
	var/base = world.maxz + 100
	var/list/fragmented = list()
	for(var/i in 0 to EXP_MAX_SITE_ZLEVELS - 3)
		fragmented += base + i * 2
	fragmented += base + 50
	fragmented += base + 51
	SSexpedition.free_z = fragmented.Copy()
	var/datum/expedition_station/station = SSexpedition.reserve_station(3)
	TEST_ASSERT_NOTNULL(station, "A full, fragmented pool reserved nothing")
	TEST_ASSERT_EQUAL(station.count, 3, "A fragmented pool did not give the whole three-deck station")
	TEST_ASSERT_EQUAL(json_encode(station.pool), json_encode(list(base, base + 2, base + 4)), "The station did not take the pool's first levels in pool order")
	TEST_ASSERT_EQUAL(length(SSexpedition.free_z), EXP_MAX_SITE_ZLEVELS - 3, "Reserved levels stayed in the pool")
	TEST_ASSERT_EQUAL(SSexpedition.levels_in_use(), 3, "The reservation is not counted as levels in use")
	var/datum/expedition_station/second = SSexpedition.reserve_station(3, FALSE)
	TEST_ASSERT(second?.count == 3, "A second three-deck station that must not be reduced was refused on a fragmented pool")
	// Two levels left under the cap: a station that must not be reduced is refused, one that may is reduced.
	TEST_ASSERT_NULL(SSexpedition.reserve_station(3, FALSE), "A station that must not be reduced was reserved past the cap")
	var/datum/expedition_station/third = SSexpedition.reserve_station(3)
	TEST_ASSERT(third?.count == 2 && third.requested == 3, "The station at the cap was not reduced to two decks")
	TEST_ASSERT_EQUAL(json_encode(third.pool), json_encode(list(base + 50, base + 51)), "The reduced station did not take the run")
	for(var/datum/expedition_station/held as anything in list(station, second, third))
		TEST_ASSERT(SSexpedition.cancel_station(held, "unit test"), "A reserved station could not be cancelled")
		SSexpedition.abort_station(list("station" = held, "stages" = list(), "blocking" = list()))
	TEST_ASSERT(!length(SSexpedition.stations), "An aborted reservation left its station behind")
	TEST_ASSERT_EQUAL(length(SSexpedition.free_z), EXP_MAX_SITE_ZLEVELS, "An aborted reservation did not return its levels")
	TEST_ASSERT_EQUAL(SSexpedition.levels_in_use(), 0, "An aborted reservation still holds capacity")

	// A pool holding a run gives the run, whatever stands before it in pool order (as before).
	SSexpedition.free_z = list(base + 7, base + 3, base + 4, base + 5)
	var/datum/expedition_station/contiguous = SSexpedition.reserve_station(3)
	TEST_ASSERT_EQUAL(json_encode(contiguous?.pool), json_encode(list(base + 3, base + 4, base + 5)), "A pool holding a run did not give the run")
	SSexpedition.abort_station(list("station" = contiguous, "stages" = list(), "blocking" = list()), "unit test")

	// Two growing stacks would interleave their decks.
	SSexpedition.free_z = list()
	var/datum/expedition_station/growing = SSexpedition.reserve_station(2)
	TEST_ASSERT(growing?.growing, "An empty pool did not reserve a growing station")
	TEST_ASSERT(SSexpedition.stack_extending(), "A growing station is not reported")
	TEST_ASSERT_NULL(SSexpedition.reserve_station(1), "A second station was reserved while another grows the level stack")
	SSexpedition.abort_station(list("station" = growing, "stages" = list(), "blocking" = list()), "unit test")
	TEST_ASSERT(!SSexpedition.stack_extending() && !length(SSexpedition.stations), "An aborted growing station still blocks the stack")

/proc/test_restore_expedition_pool(list/pool) as null
	for(var/datum/expedition_station/station as anything in SSexpedition.stations?.Copy())
		SSexpedition.abort_station(list("station" = station, "stages" = list(), "blocking" = list()), "unit test cleanup")
	SSexpedition.free_z = pool

/// A player's body with no connection is protected wherever it is held: bulk removal skips it,
/// and the occupant search finds it inside a locker and inside a carried item.
/datum/unit_test/expedition_protects_disconnected_bodies

/datum/unit_test/expedition_protects_disconnected_bodies/Run()
	var/turf/T = get_step(run_loc_floor_bottom_left, NORTHEAST)
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT(!mob_is_protected(body), "A body with no client, key or mind is protected")
	TEST_ASSERT(!(body in SSexpedition.protected_mobs_on(list(T.z))), "An unprotected mob is listed as an occupant")
	var/datum/mind/mind = own(new /datum/mind("expedition_protection_test")) // the test deletes it
	body.mind = mind
	TEST_ASSERT(mob_is_protected(body), "A body whose player disconnected (mind, no client) is not protected")

	var/datum/destroy_batch/batch = new
	var/list/order = list()
	TEST_ASSERT(!batch_mark(batch, body, order, FALSE, TRUE), "A batched destroy marked a disconnected player's body")
	TEST_ASSERT(!length(order) && isnull(body.gc_destroyed), "A refused mark still doomed the body")

	var/obj/structure/closet/locker = allocate(/obj/structure/closet, T)
	body.forceMove(locker)
	TEST_ASSERT_EQUAL(body.loc, locker, "The disconnected body must be inside the locker")
	TEST_ASSERT_EQUAL(get_turf(body), T, "The locker must resolve to the evacuation level")
	TEST_ASSERT(body in SSexpedition.protected_mobs_on(list(T.z)), "A protected mob inside a locker was not found on its level")
	TEST_ASSERT_EQUAL(SSexpedition.evacuation_root(body), body, "A mob in a locker is not moved by itself")

	var/obj/item/storage/backpack/carrier = allocate(/obj/item/storage/backpack, T)
	body.forceMove(carrier)
	carrier.forceMove(locker)
	TEST_ASSERT(body in SSexpedition.protected_mobs_on(list(T.z)), "A protected mob inside an item inside a locker was not found")
	TEST_ASSERT_EQUAL(SSexpedition.evacuation_root(body), carrier, "A mob carried in an item is not moved with the item")
	body.forceMove(T)
	body.mind = null

/// A release closes and detaches every deck at one point, keeps the group out of the pool until
/// the last deck is cleared, and is refused for a station that is not active.
/datum/unit_test/expedition_release_retires_the_whole_station

/datum/unit_test/expedition_release_retires_the_whole_station/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/list/real_pool = SSexpedition.free_z
	defer_cleanup(null, GLOBAL_PROC_REF(test_restore_expedition_pool), real_pool)
	SSexpedition.free_z = list()
	// Hand-made deck records on levels past the world's: the wipe has no turf to clear.
	var/datum/expedition_station/station = SSexpedition.reserve_station(2)
	TEST_ASSERT_NOTNULL(station, "No station could be reserved")
	station.growing = FALSE
	var/base = world.maxz + 200
	var/list/levels = station.levels
	levels += base
	levels += base + 1
	var/datum/expedition_site/lower = new(base, EXP_DIFF_LOW)
	var/datum/expedition_site/upper = new(base + 1, EXP_DIFF_LOW)
	for(var/datum/expedition_site/deck in list(lower, upper))
		deck.deck_levels = levels
		deck.status = EXP_STATUS_ACTIVE
		rel_add(SSexpedition, nameof(/datum/system/expedition::sites), deck, "[deck.z_level]")
	upper.deck_number = 2

	TEST_ASSERT_EQUAL(SSexpedition.station_of_level(base + 1), station, "A deck's level does not lead to its station")
	TEST_ASSERT_EQUAL(SSexpedition.levels_in_use(), 2, "A two-deck station does not count as two levels")
	TEST_ASSERT(!SSexpedition.release_site(upper, "unit test"), "A station still building was released")
	TEST_ASSERT(SSexpedition.site_on_level(base) == lower, "A refused release removed a deck")
	station.enter(EXP_STATION_BUILDING)
	station.enter(EXP_STATION_ACTIVE)

	// Released through its upper deck: both decks go.
	TEST_ASSERT(SSexpedition.release_site(upper, "unit test"), "An active, empty station was not released")
	TEST_ASSERT(!SSexpedition.site_on_level(base) && !SSexpedition.site_on_level(base + 1), "A deck stayed in the level lookup after the release")
	TEST_ASSERT(!((base in SSexpedition.free_z) && !((base + 1) in SSexpedition.free_z)), "One deck's level was pooled without its sibling")
	var/waited = 0
	while(length(SSexpedition.stations) && waited < 30 SECONDS)
		sleep(1)
		waited++
	TEST_ASSERT(!length(SSexpedition.stations), "The released station was never reclaimed")
	TEST_ASSERT((base in SSexpedition.free_z) && ((base + 1) in SSexpedition.free_z), "The reclaimed station's levels are not in the pool: [json_encode(SSexpedition.free_z)]")
	TEST_ASSERT(!length(SSexpedition.teardown_z), "A reclaimed station left a level marked as being cleared")
	TEST_ASSERT_EQUAL(SSexpedition.levels_in_use(), 0, "A reclaimed station still holds capacity")
