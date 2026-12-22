// The worker gate of a station's lifecycle and the answer of a bulk retirement (code/content/expedition/api.dm
// level_accepts_workers(), set_level_workers(), region_retire_accepted(); expedition_controller.dm region_retire_answer()).
// The runtime's side (closed station keys, the declared slot table) is tested in runtime/crates/bworld; these use hand-made
// deck records on levels past the world's, as expedition_station_lifecycle.dm does.

/// From the moment a station enters closing its levels accept no worker tickets; once the levels are pooled, the next
/// occupant of the same level accepts them again.
/datum/unit_test/expedition_workers_close_with_station

/datum/unit_test/expedition_workers_close_with_station/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/list/real_pool = SSexpedition.free_z
	defer_cleanup(null, GLOBAL_PROC_REF(test_restore_expedition_pool), real_pool)
	SSexpedition.free_z = list()
	var/datum/expedition_station/station = SSexpedition.reserve_station(2)
	TEST_ASSERT_NOTNULL(station, "No station could be reserved")
	station.growing = FALSE
	var/base = world.maxz + 300
	var/list/levels = station.levels
	levels += base
	levels += base + 1
	for(var/z in levels)
		var/datum/expedition_site/deck = new(z, EXP_DIFF_LOW)
		deck.deck_levels = levels
		deck.status = EXP_STATUS_ACTIVE
		rel_add(SSexpedition, nameof(/datum/system/expedition::sites), deck, "[z]")
	var/datum/expedition_site/upper = SSexpedition.site_on_level(base + 1)
	upper.deck_number = 2
	TEST_ASSERT(!SSexpedition.level_accepts_workers(base), "A deck of a station still reserved accepts worker tickets")
	station.enter(EXP_STATION_BUILDING)
	station.enter(EXP_STATION_ACTIVE)
	TEST_ASSERT(SSexpedition.level_accepts_workers(base) && SSexpedition.level_accepts_workers(base + 1), "The decks of an active station refuse worker tickets")

	// Closing: refused at once on every deck, before the detachment and the wipe.
	station.enter(EXP_STATION_CLOSING, "unit test")
	TEST_ASSERT(!SSexpedition.level_accepts_workers(base) && !SSexpedition.level_accepts_workers(base + 1), "A closing station's decks accept worker tickets")
	station.enter(EXP_STATION_ACTIVE)
	TEST_ASSERT(SSexpedition.release_site(upper, "unit test"), "An active, empty station was not released")
	TEST_ASSERT(!SSexpedition.level_accepts_workers(base) && !SSexpedition.level_accepts_workers(base + 1), "A released station's decks accept worker tickets")
	var/waited = 0
	while(length(SSexpedition.stations) && waited < 30 SECONDS)
		sleep(1)
		waited++
	TEST_ASSERT(!length(SSexpedition.stations), "The released station was never reclaimed")
	TEST_ASSERT(!SSexpedition.level_accepts_workers(base), "A pooled level with no occupant accepts worker tickets")

	// The next occupant of the same level is unaffected by the closed station before it.
	var/datum/expedition_site/next = new(base, EXP_DIFF_LOW)
	next.status = EXP_STATUS_ACTIVE
	SSexpedition.free_z -= base
	rel_add(SSexpedition, nameof(/datum/system/expedition::sites), next, "[base]")
	TEST_ASSERT(SSexpedition.level_accepts_workers(base), "The level's next occupant refuses worker tickets")
	TEST_ASSERT(!SSexpedition.level_accepts_workers(base + 1), "The closed station's other level accepts worker tickets with no occupant")
	TEST_ASSERT(SSexpedition.release_site(next, "unit test"), "The next occupant was not released")
	waited = 0
	while(!(base in SSexpedition.free_z) && waited < 30 SECONDS)
		sleep(1)
		waited++
	TEST_ASSERT(base in SSexpedition.free_z, "The next occupant's level was never pooled")

/// The teardown job acts on the runtime's answer: while queued it waits; an acceptance frees the deck's slots once; a refusal
/// starts the ordinary wipe with nothing of the deck released before it.
/datum/unit_test/expedition_region_retire_answer

/datum/unit_test/expedition_region_retire_answer/Run()
	var/list/real_pool = SSexpedition.free_z
	defer_cleanup(null, GLOBAL_PROC_REF(test_restore_expedition_pool), real_pool)
	SSexpedition.free_z = list()
	var/base = world.maxz + 400
	var/datum/expedition_site/deck = new(base, EXP_DIFF_LOW)
	var/datum/expedition_teardown_job/job = own(new /datum/expedition_teardown_job(deck, "unit test")) // the test deletes it
	TEST_ASSERT(!job.region_retire_answer("queued"), "The job did not wait while the retirement is queued")
	TEST_ASSERT(!job.retire_accepted, "A queued retirement counted as accepted")
	TEST_ASSERT(!job.region_retire_answer("reclaiming Objects 0/10 bytes"), "The job did not wait while the retirement reclaims")
	TEST_ASSERT(job.retire_accepted, "A reclaiming retirement was not counted as accepted")
	TEST_ASSERT(!job.retired_in_bulk, "A retirement still reclaiming was reported done")

	var/datum/expedition_site/refused_deck = new(base + 1, EXP_DIFF_LOW)
	// A refused job wipes and finishes on its own (the level is past the world's: nothing to clear), pooling into the test's pool.
	var/datum/expedition_teardown_job/refused = new(refused_deck, "unit test")
	TEST_ASSERT(refused.region_retire_answer("refused: protected: unit test"), "A refusal did not start the ordinary wipe")
	TEST_ASSERT(!refused.retire_accepted && !refused.retired_in_bulk, "A refused retirement was counted as accepted")
	var/waited = 0
	while(!((base + 1) in SSexpedition.free_z) && waited < 10 SECONDS)
		sleep(1)
		waited++
	TEST_ASSERT((base + 1) in SSexpedition.free_z, "The ordinary wipe after a refusal never pooled the level")

/// A holder retired in bulk leaves no destroy transaction: DM gets only its slot and its shared_cache_uid. engine_forget_keys() with the
/// uid alone ends its capability runtime record and the data datums the record owns, as a destroy would; the slot path frees the slot.
/datum/unit_test/expedition_retired_holder_keys_are_forgotten

/datum/unit_test/expedition_retired_holder_keys_are_forgotten/Run()
	var/obj/cap_fixture/holder = allocate(/obj/cap_fixture, run_loc_floor_bottom_left)
	var/datum/capability/runtime_storage_fixture/capability = allocate(/datum/capability/runtime_storage_fixture)
	var/datum/runtime_storage_data/data = capability_instance_data(holder, capability)
	var/uid = holder.shared_cache_uid
	TEST_ASSERT(uid && GLOB.capability_runtime_records[uid], "The holder has a capability runtime record keyed by its uid")
	var/records = length(GLOB.capability_runtime_records)
	engine_forget_keys(0, uid)
	TEST_ASSERT_NULL(GLOB.capability_runtime_records?[uid], "Forgetting the uid alone drops the record")
	TEST_ASSERT_EQUAL(length(GLOB.capability_runtime_records), records - 1, "Exactly one record is dropped")
	TEST_ASSERT(QDELETED(data), "The record's capability data datum ends with it")
	engine_forget_keys(0, uid)
	TEST_ASSERT_EQUAL(length(GLOB.capability_runtime_records), records - 1, "Forgetting twice is nothing")
	// The slot path: a taken slot whose datum is gone is freed with its rows; a slot still naming a datum is left alone.
	var/datum/probe = allocate(/datum)
	var/id = slot_of(probe)
	TEST_ASSERT(!engine_forget_slot(id), "A slot that still names its datum is not freed")
	TEST_ASSERT(slot_taken(id), "It stays taken")

/// A reaction state is named only by its owner's `rx`: a holder retired in bulk leaves its state outside the level with its slot taken.
/// The runtime hands the states its retired datums named through `rx` out at acceptance, and rx_forget_retired() ends each as
/// rx_teardown() would: its lists drop and its slot is released.
/datum/unit_test/expedition_retired_reaction_state_ends

/datum/unit_test/expedition_retired_reaction_state_ends/Run()
	// An activation on the holder's state: a listener observing it (observe_notices(), the grant observe_cost_tests.dm measures).
	var/obj/item/fixture_observe_cost_listener/holder = allocate(/obj/item/fixture_observe_cost_listener, run_loc_floor_bottom_left)
	var/obj/item/fixture_observe_cost_listener/listener = allocate(/obj/item/fixture_observe_cost_listener, run_loc_floor_bottom_left)
	TEST_ASSERT(observe_notices(holder, listener, list(/datum/notice/moved = then(TYPE_PROC_REF(/obj/item/fixture_observe_cost_listener, on_moved)))), "The grant is made")
	var/datum/rx_state/S = holder.rx
	TEST_ASSERT(S && length(S.activations), "The holder has an activation on its state")
	var/slot = slot_of(S) // a state takes a slot with its first relation; take it here
	TEST_ASSERT(slot && slot_taken(slot), "The state holds a slot")
	// A retirement takes the holder without a teardown: nothing names the state through `rx` any more.
	holder.rx = null
	TEST_ASSERT_EQUAL(rx_forget_retired(S), 1, "The live activation dropped with it is counted")
	TEST_ASSERT(!S.handle_slot && !slot_taken(slot), "Its slot is released")
	TEST_ASSERT_NULL(S.activations, "Its activation list is dropped")

/// A retired atom's draw is dropped with its level: the runtime writes its bucket entry null, region_retire_accepted() drops the level's
/// buckets in one step (draw_forget_level()), filing again an atom that is still alive in one, and engine_forget_slot() drops the slot's
/// filing row (draw_unfile_slot()), which would otherwise keep the slot's next datum from ever being filed.
/datum/unit_test/expedition_retired_draws_are_dropped

/datum/unit_test/expedition_retired_draws_are_dropped/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/item/stack/rods/stays = allocate(/obj/item/stack/rods, T)
	var/obj/item/stack/rods/retired = allocate(/obj/item/stack/rods, T)
	refresh_flush()
	draw_flush()
	refresh_mark(stays, DEP_DRAW)
	refresh_mark(retired, DEP_DRAW)
	var/stays_slot = slot_of(stays)
	var/retired_slot = slot_of(retired)
	var/key = GLOB.draw_filed[stays_slot]
	TEST_ASSERT(!isnull(key) && GLOB.draw_filed[retired_slot] == key, "Both atoms are filed in the bucket of the chunk they stand in")
	// The retirement nulls the retired atom's entry; only its slot row is left.
	var/list/bucket /*: list(/atom) */ = GLOB.draw_buckets[key]
	bucket[bucket.Find(retired)] = null
	draw_unfile_slot(retired_slot, null)
	TEST_ASSERT_NULL(GLOB.draw_filed[retired_slot], "The retired slot's filing row is dropped")
	TEST_ASSERT(GLOB.draw_filed[stays_slot] == key, "Another atom's filing is left alone")
	var/dropped = draw_forget_level(T.z)
	TEST_ASSERT(dropped >= 2, "The level's entries are dropped in one step ([dropped])")
	TEST_ASSERT(GLOB.draw_filed[stays_slot] == key && (stays in GLOB.draw_buckets[key]), "An atom still alive on the level is filed again")
	TEST_ASSERT(!(null in GLOB.draw_buckets[key]), "The retired entry is gone with its bucket")
	draw_flush()
	TEST_ASSERT_NULL(GLOB.draw_filed[stays_slot], "The draw it owed is made")

/// A level being reset to space with nobody on it drops the filed draws of its turfs that are not space yet (draw_drop_level_turfs(), each
/// teardown slice of expedition_controller.dm): those turfs are replaced unseen. A space turf and an object on the level keep theirs, and so does
/// a floor on another level.
/datum/unit_test/expedition_teardown_drops_doomed_turf_draws

/datum/unit_test/expedition_teardown_drops_doomed_turf_draws/Run()
	var/z = world.increment_max_z()
	var/turf/doomed = locate(20, 20, z)
	doomed = doomed.ChangeTurf(/turf/simulated/floor/tiled, tell_universe = FALSE)
	var/turf/vacuum = locate(22, 20, z)
	TEST_ASSERT(istype(vacuum, /turf/space), "A new level is space")
	var/obj/item/stack/rods/thing = allocate(/obj/item/stack/rods, vacuum)
	var/turf/elsewhere = run_loc_floor_bottom_left
	refresh_flush()
	draw_flush()
	for(var/atom/A as anything in list(doomed, vacuum, thing, elsewhere))
		refresh_mark(A, DEP_DRAW)
		TEST_ASSERT(!isnull(GLOB.draw_filed[slot_of(A)]), "[A.type] is filed before the drop")
	var/dropped = draw_drop_level_turfs(z, /turf/space)
	TEST_ASSERT_EQUAL(dropped, 1, "Only the floor of the level being reset is dropped")
	TEST_ASSERT_NULL(GLOB.draw_filed[slot_of(doomed)], "The floor's filing row is gone")
	for(var/key in GLOB.draw_buckets)
		TEST_ASSERT(!(doomed in GLOB.draw_buckets[key]), "The floor is in no bucket")
	for(var/atom/A as anything in list(vacuum, thing, elsewhere))
		var/key = GLOB.draw_filed[slot_of(A)]
		TEST_ASSERT(!isnull(key) && (A in GLOB.draw_buckets[key]), "[A.type] keeps its filed draw")
	draw_flush()
	TEST_ASSERT_NULL(GLOB.draw_filed[slot_of(vacuum)], "The kept draws are made")
	var/turf/replaced = doomed.ChangeTurf(/turf/space, tell_universe = FALSE)
	TEST_ASSERT(istype(replaced, /turf/space), "The floor is replaced as the reset would")
