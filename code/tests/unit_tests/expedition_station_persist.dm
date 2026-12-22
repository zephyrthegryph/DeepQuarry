// Saving and restoring a generated station's region (doc/rewrite/proposals/generated_station_regions.md, phase 7;
// release_site(save_as =), save_station(), restore_station() in code/content/expedition/api.dm) where the runtime's region
// machinery does not exist (BYOND, or RustyDream with persistence off): every save and restore is refused with a logged reason,
// changes nothing, and the release goes on as it would without a save. The runtime path is proven by the region evidence harness
// (code/tests/unit_tests/region_evidence_tests.dm, mode "persist").

/// The level's turfs that are not bare vacuum and everything on them (types and places), as one text: equal before and after means the
/// station was not touched.
/proc/test_station_fingerprint(z as num) as text
	var/list/lines /*: list(text) */ = list()
	for(var/turf/T as anything in block(locate(1, 1, z), locate(world.maxx, world.maxy, z)))
		var/list/held = contents_of(T)
		if(istype(T, /turf/space) && !length(held))
			continue
		lines += "[T.type] [T.x],[T.y] [T.loc?.type]"
		for(var/atom/movable/AM as anything in held)
			lines += "  [AM.type] [length(AM.contents)]"
	return jointext(lines, "\n")

/// A one-deck port: a save asked of the live station is refused and changes nothing; a release with a save and a flight inbound is refused
/// before anything is saved; forced, it goes ahead (the flight fails first), the save is refused and recorded, the protected body aboard is
/// evacuated and lives, and the levels are cleared and pooled as without a save. A restore is refused and reserves nothing.
/datum/unit_test/expedition_real_station_save_refused_outside_runtime
	timeout = 450

/datum/unit_test/expedition_real_station_save_refused_outside_runtime/Run()
	var/off /*: text|null */ = SSexpedition.region_persist_refusal()
	if(!off)
		log_test("Region persistence is on in this world: the refusal path is not this world's (the region evidence harness proves the runtime path).")
		return
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/datum/expedition_site/site = build_test_port(/datum/expedition_mission/port/fuel, EXP_DIFF_LOW, 4242)
	release_site_at_teardown(site, "save refused test")
	TEST_ASSERT_NOTNULL(site, "The station was not built")
	var/datum/expedition_station/station = SSexpedition.station_of_level(site.z_level)
	TEST_ASSERT_EQUAL(station?.state, EXP_STATION_ACTIVE, "The built station is not active")
	var/list/levels = station.levels.Copy()
	TEST_ASSERT_EQUAL(length(levels), 1, "The fixture expects one deck")
	var/z = levels[1]
	var/before /*: text */ = test_station_fingerprint(z)

	// A save of the live station: refused at once, with the reason, and nothing of the station changes.
	TEST_ASSERT_EQUAL(SSexpedition.region_save(levels, "ph7_unit"), 0, "A region save was queued outside the runtime")
	TEST_ASSERT_EQUAL(SSexpedition.region_persist_status("ph7_unit"), "off", "The save status is not off outside the runtime")
	TEST_ASSERT(!SSexpedition.save_station(station, "ph7_unit"), "save_station() asked for a save outside the runtime")
	TEST_ASSERT_EQUAL(station.save_result, "refused: [off]", "The refusal was not recorded with its reason")
	TEST_ASSERT_EQUAL(station.state, EXP_STATION_ACTIVE, "A refused save changed the station's state")
	TEST_ASSERT_EQUAL(SSexpedition.site_on_level(z), site, "A refused save unregistered the deck")
	TEST_ASSERT_EQUAL(test_station_fingerprint(z), before, "A refused save changed what stands on the station")
	station.save_as = null
	station.save_result = null

	// A flight inbound: the release is refused before any save is asked.
	var/datum/flight_destination/destination = SSflight.destination_by_id(site.flight_destination_id)
	TEST_ASSERT_NOTNULL(destination, "The built station has no flight destination")
	var/datum/flight_plan/inbound = new(null, null, destination)
	defer_cleanup(null, GLOBAL_PROC_REF(test_retire_descriptor), null, inbound)
	TEST_ASSERT(!SSexpedition.release_site(site, "unit test: inbound", FALSE, "ph7_unit"), "A release with a save went ahead with a flight inbound")
	TEST_ASSERT_NULL(station.save_result, "A save was asked while the release was refused")
	TEST_ASSERT_EQUAL(station.state, EXP_STATION_ACTIVE, "A refused release changed the station's state")

	// A disconnected body aboard, and a safe place to put it.
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, site.landing())
	body.mind = own(new /datum/mind("expedition_persist_test")) // the test deletes it
	var/turf/home = get_step(run_loc_floor_bottom_left, NORTHEAST)
	rel_set(site, nameof(site.payout_turf), home)
	// Forced: the inbound flight fails at the closure, the save is refused, the release goes ahead.
	TEST_ASSERT(SSexpedition.release_site(site, "unit test: save refused", TRUE, "ph7_unit"), "A forced release with a refused save did not go ahead")
	TEST_ASSERT_EQUAL(inbound.state, FLIGHT_PLAN_FAILED, "The inbound flight was not failed at the closure")
	TEST_ASSERT_EQUAL(station.save_as, "ph7_unit", "The station does not record the save asked of it")
	TEST_ASSERT_EQUAL(station.save_result, "refused: [off]", "The release's save was not refused with its reason")
	TEST_ASSERT(!QDELETED(body) && body.mind && get_turf(body) == home, "The protected body was not evacuated before the save was asked")
	TEST_ASSERT(await_station_reclaimed(station), "The released station was never reclaimed")
	TEST_ASSERT(test_levels_pooled(levels), "The released level did not return to the pool")
	TEST_ASSERT_EQUAL(test_level_leftovers(z), 0, "The released level was not cleared: [test_level_leftover_report(z)]")
	TEST_ASSERT(!QDELETED(body) && body.stat != DEAD, "The protected body did not survive the release")
	body.mind = null

	// A restore: refused, nothing reserved.
	var/list/pool = SSexpedition.free_z.Copy()
	var/in_use = SSexpedition.levels_in_use()
	TEST_ASSERT_NULL(SSexpedition.restore_station("ph7_unit"), "A restore was made outside the runtime")
	TEST_ASSERT_NULL(SSexpedition.restore_station("not a name!"), "A restore with a bad save name was made")
	TEST_ASSERT_NULL(SSexpedition.restore_station("ph7_unit", 2), "A two-deck restore was made outside the runtime")
	TEST_ASSERT_EQUAL(SSexpedition.levels_in_use(), in_use, "A refused restore holds capacity")
	TEST_ASSERT_EQUAL(json_encode(SSexpedition.free_z), json_encode(pool), "A refused restore changed the level pool")
	TEST_ASSERT(!length(SSexpedition.stations), "A refused restore left a station")
