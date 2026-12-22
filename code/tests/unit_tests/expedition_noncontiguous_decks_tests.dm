// A generated station whose decks are not neighbouring levels (continuous_space.md step 4: the contiguous allocation requirement removed).
// The pool hands the station its levels in any order; the decks' vertical order is held by the deck links (SSmapping.link_decks(), joined in
// link_station_decks() and parted on release), never by level numbers. One real two-deck port is built with its bottom deck on the higher
// level and its top deck on the lower one, a third level lying between them outside the station; then the same port is built on a
// contiguous pair and compared deck by deck. A real station's wipe takes minutes on a loaded machine, so the whole release to
// reclamation of a station on levels that are not neighbours is proven on hand-made decks of vacuum levels (the second test).

/// A two-deck port on levels that are not neighbours: (a) its ladder and freight shafts, a stair and open space join the right decks; (b)
/// climbing and falling arrive on the right deck, and gas crosses the link; (c) the release parts the links and their atmos traits at once,
/// the level between untouched; (d) the same seed on a contiguous pool builds the same decks, joined by the plain next-level link as before.
/datum/unit_test/expedition_station_on_noncontiguous_levels
	timeout = 590
	/// Levels taken from the map's empty pool for the test.
	var/list/taken //: list(num)

/datum/unit_test/expedition_station_on_noncontiguous_levels/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/list/real_pool = SSexpedition.free_z
	defer_cleanup(src, PROC_REF(give_back), real_pool)
	// Levels from the map's empty pool until two are neighbours (the contiguous build) and two others have a level between them.
	taken = list()
	var/list/pair /*: list(num)|null */
	var/high = 0
	var/low = 0
	for(var/i in 1 to 10)
		taken += using_map.get_empty_zlevel()
		for(var/z in taken)
			if(!((z + 1) in taken))
				continue
			var/list/rest /*: list(num) */ = taken - list(z, z + 1)
			if(length(rest) >= 2 && max(rest) - min(rest) >= 2)
				pair = list(z, z + 1)
				high = max(rest)
				low = min(rest)
				break
		if(pair)
			break
	TEST_ASSERT(high && low && pair, "The map's empty pool did not give the levels the test needs in 10: [json_encode(taken)]")
	var/between = 0
	for(var/z in taken)
		if(z > low && z < high)
			between = z
			break
	TEST_ASSERT(between, "None of the test's levels lies between z[low] and z[high]: [json_encode(taken)]")
	log_test("NONCONTIGUOUS STATION: deck 1 on z[high], deck 2 on z[low], z[between] between them; neighbours [json_encode(pair)]")

	// The bottom deck on the higher level: nothing may read the order from the numbers.
	SSexpedition.free_z = list(high, low)
	var/datum/expedition_site/site = build_test_port(/datum/expedition_mission/port/fuel, EXP_DIFF_MED, 7373)
	release_site_at_teardown(site, "noncontiguous decks test")
	TEST_ASSERT_NOTNULL(site, "The station was not built on levels that are not neighbours")
	var/datum/expedition_station/station = SSexpedition.station_of_level(site.z_level)
	var/list/levels = station.levels.Copy()
	TEST_ASSERT_EQUAL(json_encode(levels), json_encode(list(high, low)), "The station did not take the pool's levels in pool order")
	var/datum/expedition_site/upper = SSexpedition.site_on_level(low)
	TEST_ASSERT(site.z_level == high && site.deck_number == 1 && upper?.deck_number == 2, "The decks are not published in deck order")
	var/list/first_signatures /*: list(text) */ = list(test_station_deck_signature(site), test_station_deck_signature(upper))

	// The links: deck 2 is above deck 1 through a deck link, the level between is in no stack, and the frame counts decks by the links.
	TEST_ASSERT_EQUAL(SSmapping.deck_above(high), low, "deck_above() of the bottom deck is not the top deck")
	TEST_ASSERT_EQUAL(SSmapping.deck_below(low), high, "deck_below() of the top deck is not the bottom deck")
	TEST_ASSERT(isnull(SSmapping.deck_above(between)) && isnull(SSmapping.deck_below(between)), "The level between is linked")
	TEST_ASSERT_NOTNULL(SSmapping.deck_links?[high], "The decks are not joined by a deck link")
	var/datum/level_identity/top = SSmapping.level_identity(low)
	TEST_ASSERT(top?.deck == 2 && top.deck_count == 2 && top.frame_levels[1] == high, "The top deck's identity does not follow the link: [top ? "deck [top.deck] of [top.deck_count], [json_encode(top.frame_levels)]" : "none"]")
	TEST_ASSERT(AreConnectedZLevels(high, low) && !AreConnectedZLevels(high, between), "The connected levels do not follow the link")
	var/list/traits_low /*: list(num) */ = mapping_multiz_levels()[high]
	var/list/traits_high /*: list(num) */ = mapping_multiz_levels()[low]
	TEST_ASSERT(traits_low?[Z_LEVEL_UP] && traits_high?[Z_LEVEL_DOWN], "The atmos traits do not follow the link (z[high] [json_encode(traits_low)], z[low] [json_encode(traits_high)])")
	// The census: no vertical disagreement on the station's levels (helpers, atmos traits, connected levels, deck order) but BYOND's raw
	// step, which cannot follow a link (no caller steps vertically with it). Rows of other policies (the mission edge) are logged.
	var/list/vertical_policies /*: list(text) */ = list(SPATIAL_POLICY_VERTICAL, SPATIAL_POLICY_ATMOS_STALE, SPATIAL_POLICY_CONNECTED, SPATIAL_POLICY_SITE_DECKS)
	var/list/unexpected /*: list(text) */ = list()
	var/list/other_rows /*: list(text) */ = list()
	var/raw_rows = 0
	for(var/datum/spatial_disagreement/row as anything in SSmapping.spatial_census())
		if(!(row.z in levels))
			continue
		var/line = "z[row.z] [row.check]: [row.old_value] / [row.new_value] ([row.policy] x[row.count])"
		if(row.check == "get_step(UP)" || row.check == "get_step(DOWN)")
			raw_rows++
		else if(row.policy in vertical_policies)
			unexpected += line
		else
			other_rows += line
	log_test("NONCONTIGUOUS STATION: census raw-step rows [raw_rows]; vertical rows [json_encode(unexpected)]; other rows [json_encode(other_rows)]")
	TEST_ASSERT(!length(unexpected), "The census finds a vertical disagreement on the station's levels: [jointext(unexpected, "; ")]")

	// (a) The shafts: each deck's endpoint is joined to the one over it, and a rider climbs to the top deck and back.
	for(var/shaft in list("ladder", "freight"))
		var/list/pad /*: list(num) */ = site.station_spec.workplace_anchors[shaft]
		var/turf/T = site.station_materialization.world_turf(pad[1], pad[2])
		var/obj/structure/ladder/expedition/lower = locate_in_list(T, /obj/structure/ladder/expedition)
		TEST_ASSERT(lower?.target_up && lower.target_up.z == low && lower.target_up.target_down == lower, "The [shaft] is not joined to the top deck")
		TEST_ASSERT_EQUAL(GetAbove(T), get_turf(lower.target_up), "The [shaft] column is not over itself through the link")
		var/mob/living/carbon/human/rider = new(T)
		var/datum/act/op/A = new
		A.actor = rider
		A.args = list("target_ladder" = lower.target_up)
		var/obj/item/tool/wrench/load
		if(shaft == "freight")
			load = new(T)
			rider.start_pulling(load)
			TEST_ASSERT(rider.pulling_target() == load, "The rider could not pull the freight's cargo")
		lower.climb_done(A)
		TEST_ASSERT_EQUAL(rider.z, low, "The rider did not climb the [shaft] to the top deck")
		if(load)
			TEST_ASSERT_EQUAL(load.z, low, "The freight left its cargo on the bottom deck")
		A.args = list("target_ladder" = lower)
		lower.target_up.climb_done(A)
		TEST_ASSERT_EQUAL(rider.loc, T, "The rider did not climb the [shaft] back down to the bottom deck")
		spent(A)
		if(load)
			spent(load)
		spent(rider)

	// A clear patch of vacuum beside the station on both decks, for a stair and a column.
	var/turf/origin = test_clear_patch(high, low, 7, 3)
	TEST_ASSERT_NOTNULL(origin, "No clear patch of vacuum on both decks")
	var/x0 = origin.x
	var/y0 = origin.y

	// (a) A stair: its bottom and middle on deck 1, open space and its top on deck 2, over them through the link.
	var/turf/B1 = locate(x0, y0, high)
	var/turf/B2 = locate(x0 + 1, y0, high)
	B1 = B1.ChangeTurf(/turf/simulated/floor)
	B2 = B2.ChangeTurf(/turf/simulated/floor)
	var/turf/O = locate(x0, y0, low)
	O = O.ChangeTurf(/turf/simulated/open)
	var/turf/T2 = locate(x0 + 1, y0, low)
	T2 = T2.ChangeTurf(/turf/simulated/floor)
	TEST_ASSERT((B1 in O.vis_contents), "Open space on the top deck does not show the bottom deck under it")
	TEST_ASSERT(!(locate(x0, y0, between) in O.vis_contents), "Open space shows the level between")
	var/obj/structure/stairs/top/stair_top = new(T2)
	stair_top.set_dir(EAST)
	var/obj/structure/stairs/middle/stair_middle = new(B2)
	stair_middle.set_dir(EAST)
	var/obj/structure/stairs/bottom/stair_bottom = new(B1)
	stair_bottom.set_dir(EAST)
	TEST_ASSERT(stair_bottom.check_integrity(), "The stair does not join its pieces across the link")
	TEST_ASSERT_EQUAL(stair_bottom.top, stair_top, "The stair's bottom is not joined to its top on the deck above")
	var/obj/item/tool/wrench/carried = new(B1)
	stair_bottom.use_stairs_instant(carried)
	TEST_ASSERT_EQUAL(get_turf(carried), T2, "Going up the stair did not arrive on the top deck")

	// (b) A column: a floor under open space, each ringed by walls. Gas, a climb and a fall all go through the link.
	var/cx = x0 + 4
	var/turf/floor_at = locate(cx, y0, high)
	var/turf/simulated/floor/floor = floor_at.ChangeTurf(/turf/simulated/floor)
	var/turf/well_at = locate(cx, y0, low)
	var/turf/simulated/open/well = well_at.ChangeTurf(/turf/simulated/open)
	for(var/direction in GLOB.cardinal)
		var/turf/W = get_step(floor, direction)
		W.ChangeTurf(/turf/simulated/wall)
		W = get_step(well, direction)
		W.ChangeTurf(/turf/simulated/wall)
	TEST_ASSERT((floor in well.vis_contents), "The column's open space does not show the floor under it")
	floor.air_update_turf(TRUE, FALSE)
	well.air_update_turf(TRUE, FALSE)
	TEST_ASSERT(vg_atmos_turfs_share(well, floor), "Vertical atmos adjacency does not follow the station's link (upper=[json_encode(vg_atmos_cell_info(well))] lower=[json_encode(vg_atmos_cell_info(floor))])")
	for(var/datum/gas/g as anything in well.turf_air().get_gases())
		well.turf_air().set_moles(g, 0)
	for(var/datum/gas/g as anything in floor.turf_air().get_gases())
		floor.turf_air().set_moles(g, 0)
	heat_set(floor.turf_air(), T20C, HEAT_SOURCE_OTHER)
	var/datum/gas_mixture/donor = new(70)
	donor.adjust_gas(/datum/gas/plasma, 100)
	heat_set(donor, T20C, HEAT_SOURCE_OTHER)
	well.assume_air(donor)
	well.air_update_turf(TRUE, FALSE)
	var/frames = 0
	while(frames < 20 && floor.turf_air().get_moles(/datum/gas/plasma) <= 1)
		SSair.run_gas_frames(1)
		frames++
	TEST_ASSERT(floor.turf_air().get_moles(/datum/gas/plasma) > 1, "Plasma did not reach the bottom deck through the link after [frames] frame(s)")
	var/turf/between_cell = locate(cx, y0, between)
	var/datum/gas_mixture/between_air = between_cell.return_air()
	TEST_ASSERT(!between_air || between_air.get_moles(/datum/gas/plasma) < 0.01, "Gas reached the level between")
	var/mob/living/carbon/human/body = new(floor)
	TEST_ASSERT(body.zMove(UP), "The body could not climb up the column")
	TEST_ASSERT_EQUAL(get_turf(body), well, "Climbing up did not arrive on the top deck's cell over the floor")
	var/area/grounded = get_area(run_loc_floor_bottom_left)
	TEST_ASSERT(grounded.get_gravity(), "The test floor's area has no gravity")
	ChangeArea(floor, grounded)
	ChangeArea(well, grounded)
	body.fall()
	TEST_ASSERT_EQUAL(get_turf(body), floor, "The body did not fall through the open space onto the bottom deck")
	spent(body)
	spent(carried)

	// (c) The release parts the links and their atmos traits at once; the level between was never part of the reservation. (Its levels
	// are cleared and pooled by the teardown jobs while the test goes on: the second test waits for that on vacuum decks.)
	TEST_ASSERT(SSexpedition.release_site(upper, "unit test: noncontiguous decks"), "The station was not released")
	TEST_ASSERT(isnull(SSmapping.deck_above(high)) && isnull(SSmapping.deck_below(low)), "The decks are still linked after the release")
	TEST_ASSERT_NULL(SSmapping.deck_links?[high], "The deck link outlived the release")
	traits_low = mapping_multiz_levels()[high]
	traits_high = mapping_multiz_levels()[low]
	TEST_ASSERT(!traits_low?[Z_LEVEL_UP] && !traits_high?[Z_LEVEL_DOWN], "The atmos traits still join the released decks")
	TEST_ASSERT_EQUAL(station.state, EXP_STATION_DETACHED, "The released station is not detached")
	TEST_ASSERT(!SSexpedition.station_of_level(between), "The level between was taken into the station's reservation")

	// (d) A contiguous pool builds the same decks as before, joined by the plain next-level link (link_level_up()'s form).
	SSexpedition.free_z = pair.Copy()
	var/datum/expedition_site/again = build_test_port(/datum/expedition_mission/port/fuel, EXP_DIFF_MED, 7373)
	release_site_at_teardown(again, "contiguous decks test")
	TEST_ASSERT_NOTNULL(again, "The station was not built on a contiguous pool")
	var/datum/expedition_station/second = SSexpedition.station_of_level(again.z_level)
	TEST_ASSERT_EQUAL(json_encode(second.levels), json_encode(pair), "A contiguous pool did not give its run in order")
	TEST_ASSERT((pair[1] in mapping_z_links_up()) && isnull(SSmapping.deck_links?[pair[1]]), "The contiguous decks are not joined by the plain next-level link")
	var/datum/expedition_site/again_upper = SSexpedition.site_on_level(pair[2])
	var/list/second_signatures /*: list(text) */ = list(test_station_deck_signature(again), test_station_deck_signature(again_upper))
	log_test("NONCONTIGUOUS STATION: decks on z[high],z[low] [json_encode(first_signatures)]; on z[pair[1]],z[pair[2]] [json_encode(second_signatures)]")
	for(var/i in 1 to 2)
		TEST_ASSERT_EQUAL(second_signatures[i], first_signatures[i], "Deck [i] differs between the contiguous and the noncontiguous build")
	var/list/again_pad /*: list(num) */ = again.station_spec.workplace_anchors["ladder"]
	var/obj/structure/ladder/expedition/again_ladder = locate_in_list(again.station_materialization.world_turf(again_pad[1], again_pad[2]), /obj/structure/ladder/expedition)
	TEST_ASSERT(again_ladder?.target_up && again_ladder.target_up.z == pair[2], "The contiguous station's ladder does not reach its upper deck")
	TEST_ASSERT(SSexpedition.release_site(again, "unit test: contiguous decks"), "The contiguous station was not released")
	TEST_ASSERT(!(pair[1] in mapping_z_links_up()), "The contiguous decks are still linked after the release")

/// The real pool back; a level the stations pooled stays in the expedition pool, one never used goes back to the map's empty pool.
/datum/unit_test/expedition_station_on_noncontiguous_levels/proc/give_back(list/real_pool /*: list(num) */) as null
	var/list/stand_in = SSexpedition.free_z
	SSexpedition.free_z = real_pool
	for(var/z in taken)
		if(z in stand_in)
			SSexpedition.free_z |= z
		else if(!SSexpedition.station_of_level(z))
			using_map.cache_empty_zlevel(z)

/// A station of two hand-made decks on vacuum levels that are not neighbours, the bottom deck on the higher level: link_station_decks()
/// joins them through a deck link, release_site() parts it at one point, and reclamation pools both levels together once cleared, the
/// level between never in the reservation and never pooled.
/datum/unit_test/expedition_noncontiguous_release_pools_every_level
	/// Levels taken from the map's empty pool for the test.
	var/list/taken //: list(num)

/datum/unit_test/expedition_noncontiguous_release_pools_every_level/Run()
	var/list/real_pool = SSexpedition.free_z
	defer_cleanup(src, PROC_REF(give_back), real_pool)
	SSexpedition.free_z = list()
	taken = list(using_map.get_empty_zlevel(), using_map.get_empty_zlevel(), using_map.get_empty_zlevel())
	var/high = max(taken)
	var/low = min(taken)
	var/between = 0
	for(var/z in taken)
		if(z != high && z != low)
			between = z
	TEST_ASSERT(high - low >= 2 && between, "The test's levels have none between them: [json_encode(taken)]")
	var/datum/expedition_station/station = SSexpedition.reserve_station(2)
	TEST_ASSERT_NOTNULL(station, "No station could be reserved")
	// Hand-made: the levels are the station's, in deck order, as reserve_next_deck() records them.
	station.growing = FALSE
	var/list/levels = station.levels
	levels += high
	levels += low
	TEST_ASSERT(SSexpedition.link_station_decks(station), "The decks could not be joined")
	TEST_ASSERT(SSmapping.deck_above(high) == low && SSmapping.deck_below(low) == high, "The deck link does not put deck 2 over deck 1")
	TEST_ASSERT(isnull(SSmapping.deck_above(between)) && isnull(SSmapping.deck_below(between)), "The level between is linked")
	var/datum/expedition_site/bottom = new(high, EXP_DIFF_LOW)
	var/datum/expedition_site/top = new(low, EXP_DIFF_LOW)
	for(var/datum/expedition_site/deck in list(bottom, top))
		deck.deck_levels = levels
		deck.status = EXP_STATUS_ACTIVE
		rel_add(SSexpedition, nameof(/datum/system/expedition::sites), deck, "[deck.z_level]")
	top.deck_number = 2
	station.enter(EXP_STATION_BUILDING)
	station.enter(EXP_STATION_ACTIVE)

	TEST_ASSERT(SSexpedition.release_site(top, "unit test: noncontiguous vacuum decks"), "The station was not released")
	TEST_ASSERT(isnull(SSmapping.deck_above(high)) && isnull(SSmapping.deck_below(low)), "The decks are still linked after the release")
	TEST_ASSERT(!(high in SSexpedition.free_z) && !(low in SSexpedition.free_z), "A level was pooled before its deck was cleared")
	TEST_ASSERT(await_station_reclaimed(station), "The released station was never reclaimed")
	TEST_ASSERT(test_levels_pooled(levels), "The released levels did not return to the pool together: [json_encode(SSexpedition.free_z)]")
	TEST_ASSERT(!(between in SSexpedition.free_z), "The level between was pooled")
	for(var/level in levels)
		TEST_ASSERT_NULL(SSexpedition.station_of_level(level), "Level [level] still leads to the released station")
		TEST_ASSERT_EQUAL(test_level_leftovers(level), 0, "Level [level] was not cleared back to vacuum: [test_level_leftover_report(level)]")

/// The real pool back, and the test's levels back to the map's empty pool once no station holds them.
/datum/unit_test/expedition_noncontiguous_release_pools_every_level/proc/give_back(list/real_pool /*: list(num) */) as null
	for(var/datum/expedition_station/station as anything in SSexpedition.stations?.Copy())
		if(length(station.levels & taken))
			SSexpedition.abort_station(list("station" = station, "stages" = list(), "blocking" = list()), "unit test cleanup")
	SSexpedition.free_z = real_pool
	for(var/z in taken)
		if(!SSexpedition.station_of_level(z))
			using_map.cache_empty_zlevel(z)

/// The bottom-left turf on level `za` of a `w` x `h` patch (with a one-tile margin) that is vacuum on both `za` and `zb`, or null.
/proc/test_clear_patch(za as num, zb as num, w as num, h as num) as /turf
	for(var/y in 3 to world.maxy - h - 2)
		for(var/x in 3 to world.maxx - w - 2)
			var/clear = TRUE
			for(var/turf/T as anything in block(locate(x - 1, y - 1, za), locate(x + w, y + h, za)) + block(locate(x - 1, y - 1, zb), locate(x + w, y + h, zb)))
				if(!istype(T, /turf/space) || length(contents_of(T)))
					clear = FALSE
					break
			if(clear)
				return locate(x, y + 1, za)
	return null

/// A deck's layout, independent of its level: its plan, origin, counts and the turf types over its grid.
/proc/test_station_deck_signature(datum/expedition_site/deck) as text
	if(!deck)
		return "none"
	var/datum/generated_station_spec/spec = deck.station_spec
	var/datum/generated_station_materialization/built = deck.station_materialization
	var/z = deck.z_level
	var/alist/kinds = alist()
	var/x1 = clamp(built.origin_x + spec.grid_width - 1, 1, world.maxx)
	var/y1 = clamp(built.origin_y + spec.grid_height - 1, 1, world.maxy)
	for(var/turf/T as anything in block(locate(built.origin_x, built.origin_y, z), locate(x1, y1, z)))
		kinds[T.type] = (kinds[T.type] || 0) + 1
	var/list/parts /*: list(text) */ = list("deck [deck.deck_number] [spec.id] at [built.origin_x],[built.origin_y]", "floors [built.floor_count] walls [built.wall_count] corridors [built.corridor_count] doors [built.door_count] furnishings [length(built.furnishings)]")
	for(var/kind in kinds)
		parts += "[kind] [kinds[kind]]"
	return jointext(parts, "; ")
