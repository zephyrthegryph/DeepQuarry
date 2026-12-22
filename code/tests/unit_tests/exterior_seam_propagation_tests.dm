// Propagation across a page seam (doc/rewrite/proposals/continuous_space.md step 4): light, explosions, EMP and radiation reach past a seam
// exactly as they reach across ordinary floor, through the one seam set the grid holds (the route's seam connection, vg_set_seam_links()) and
// the sight walk's seam window (verdigris propagate::window). Each scene runs wholly inside a page and again straddling a seam (the deck's
// edge, and two pages) with the placements of exterior_topology_tests.dm, and the records compare line for line under the translation. And
// the route's seam connection yields a hull face another connection holds (a docked ship) and takes it back once that one is gone.

/// The live turf `u` cells west and `v` south of canonical origin ox, oy (west_cell()) on a route, leased first.
/datum/unit_test/exterior/proc/west_scene_cell(datum/exterior_route/R, ox as num, oy as num, u as num, v as num) as /turf
	return west_cell(R, ox, oy, u, v)

/// Leases the pages of every cell within `r` of canonical ox, oy (the scene's square).
/datum/unit_test/exterior/proc/lease_scene(datum/exterior_route/R, ox as num, oy as num, r as num) as null
	lease_box(R, ox - r, oy - r, ox + r, oy + r)

/// A light source off a route: its reach is keyed by offsets ("dx,dy"), its key has three sections, and it crosses no seam (the flag-off form).
/datum/unit_test/exterior_light_off_route_is_planar

/datum/unit_test/exterior_light_off_route_is_planar/Run()
	var/obj/structure/fixture_glow_batch_probe/lamp = allocate(/obj/structure/fixture_glow_batch_probe, run_loc_floor_bottom_left)
	set_glow(lamp, list(4, 1, "#ffffff"), TRUE)
	SSlighting.light_step(0, TRUE)
	var/datum/light_source/S = lamp.light
	TEST_ASSERT_NOTNULL(S?.glow_reach_key, "the lamp glows")
	TEST_ASSERT(!S.glow_seam, "no seam: a planar reach")
	TEST_ASSERT_EQUAL(length(splittext(S.glow_reach_key, "|")), 3, "a planar key has three sections ([S.glow_reach_key])")
	TEST_ASSERT(S.glow_reach["0,0"], "keyed by offset")
	TEST_ASSERT_EQUAL(length(S.glow_chunk_box), 5, "indexed on its own level only")

/// A lamp beside a seam lights the cells past it at the falloff of their offset, a wall on either side of the seam blocks it, moving the lamp
/// away and deleting it clear the far side; and across the deck's edge, the page leaving clears the deck lamp's far side and the page coming
/// back restores it.
/datum/unit_test/exterior/light_across_seam/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/list/records /*: list(list(text)) */ = list()
	for(var/list/at /*: list(num) */ as anything in seam_placements())
		records += list(light_scene(R, at[1], at[2]))
	var/list/inside /*: list(text) */ = records[1]
	log_world("EXTERIOR LIGHT: mid-page record: [jointext(inside, " | ")]")
	TEST_ASSERT(records_match(inside, records[2], "light across the deck's edge"), "light across the deck's edge matches mid-page")
	TEST_ASSERT(records_match(inside, records[3], "light across two pages"), "light across two pages matches mid-page")
	// The page leaving and coming back (the deck's edge).
	var/ox = 2
	var/oy = 60
	lease_scene(R, ox, oy, 8)
	var/obj/structure/fixture_glow_batch_probe/lamp = allocate(/obj/structure/fixture_glow_batch_probe, west_scene_cell(R, ox, oy, 0, 0))
	set_glow(lamp, list(4, 1, "#ffffff"), TRUE)
	SSlighting.light_step(0, TRUE)
	var/datum/light_source/S = lamp.light
	TEST_ASSERT(S?.glow_seam, "the deck lamp at the edge reaches across the seam")
	var/turf/far = west_scene_cell(R, ox, oy, 2, 0)
	var/lit = client_light_level(far)
	TEST_ASSERT(lit > 0, "the page cell two west is lit ([lit])")
	var/datum/exterior_page/P = R.page_at(R.page_coord(ox - 1), R.page_coord(oy), 1)
	TEST_ASSERT_NOTNULL(P, "the page west of the deck")
	TEST_ASSERT(R.release_page(P, TRUE, "test"), "the page is released")
	SSlighting.light_step(0, TRUE)
	S = lamp.light
	for(var/turf/T as anything in (S.glow_seam ? S.glow_reach : list()))
		TEST_ASSERT_EQUAL(T.z, anchor, "with the page gone the lamp reaches nothing past the deck ([T.x],[T.y],[T.z])")
	TEST_ASSERT_EQUAL(client_light_level(far), 0, "the released page's cell keeps no light")
	lease_scene(R, ox, oy, 8)
	SSlighting.light_step(0, TRUE)
	far = west_scene_cell(R, ox, oy, 2, 0)
	TEST_ASSERT_EQUAL(client_light_level(far), lit, "the page back, its cell is lit as before")
	qdel(lamp)
	SSlighting.light_step(0, TRUE)

/// One light run heading west from ox, oy: the light level along the row and the next one with the lamp at u 0, with a wall at u 1 and at u 2
/// (the near and the far side of the deck's edge, which is between u 0 and u 1), with the lamp moved to u -6, and after it is deleted.
/datum/unit_test/exterior/light_across_seam/proc/light_scene(datum/exterior_route/R, ox as num, oy as num) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	lease_scene(R, ox, oy, 8)
	var/obj/structure/fixture_glow_batch_probe/lamp = allocate(/obj/structure/fixture_glow_batch_probe, west_scene_cell(R, ox, oy, 0, 0))
	set_glow(lamp, list(4, 1, "#ffffff"), TRUE)
	SSlighting.light_step(0, TRUE)
	record += light_row(R, ox, oy, "open")
	for(var/u in list(1, 2))
		var/obj/structure/sight_test_blocker/B = allocate(/obj/structure/sight_test_blocker, west_scene_cell(R, ox, oy, u, 0))
		SSlighting.light_step(0, TRUE)
		record += light_row(R, ox, oy, "wall at [u]")
		qdel(B)
		SSlighting.light_step(0, TRUE)
	record += light_row(R, ox, oy, "reopened")
	lamp.forceMove(west_scene_cell(R, ox, oy, -6, 0))
	SSlighting.light_step(0, TRUE)
	record += light_row(R, ox, oy, "moved away")
	qdel(lamp)
	SSlighting.light_step(0, TRUE)
	record += light_row(R, ox, oy, "deleted")

/// The light level (client_light_level()) of cells u -2..5 of rows v 0 and 1, rounded.
/datum/unit_test/exterior/light_across_seam/proc/light_row(datum/exterior_route/R, ox as num, oy as num, what as text) as text
	var/list/levels /*: list(text) */ = list()
	for(var/v in 0 to 1)
		for(var/u in -2 to 5)
			levels += "[round(client_light_level(west_scene_cell(R, ox, oy, u, v)), 0.0001)]"
	return "[what]: [jointext(levels, " ")]"

/// Records the strongest blast that reaches it (it takes the blast instead of its packet, so the probe stands for the next run).
/obj/structure/fixture_seam_blast_probe
	name = "seam blast probe"
	max_integrity = 100
	var/heard = 0 as num

CAPABILITIES(/obj/structure/fixture_seam_blast_probe)
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(probe_blast))))

/// The blast's severity (1 the strongest), kept when it is the strongest yet.
/obj/structure/fixture_seam_blast_probe/proc/probe_blast(datum/act/hit/explosion/A) as num
	var/strength = A.packet.severity
	if(!heard || strength < heard)
		heard = strength
	return OP_OK

/// An explosion beside a seam reaches the cells past it with the severities it gives across ordinary floor, and a wall past the seam or before
/// it shields the same cells: the probes' severities over the square match mid-page under the translation.
/datum/unit_test/exterior/blast_across_seam/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/list/records /*: list(list(text)) */ = list()
	for(var/list/at /*: list(num) */ as anything in seam_placements())
		records += list(blast_scene(R, at[1], at[2]))
	TEST_ASSERT_EQUAL(length(records), 3, "three scenes ran")
	var/list/inside /*: list(text) */ = records[1]
	log_world("EXTERIOR BLAST: mid-page record: [jointext(inside, " | ")]")
	var/heard = length(inside) ? replacetext(replacetext(inside[1], "wall none: ", ""), "0", "") : ""
	TEST_ASSERT(length(inside) == 3 && length(heard) >= 9, "the blast reached its probes ([length(inside)] record(s), [length(heard)] probe(s) hit)")
	TEST_ASSERT(records_match(inside, records[2], "a blast across the deck's edge"), "a blast across the deck's edge matches mid-page")
	TEST_ASSERT(records_match(inside, records[3], "a blast across two pages"), "a blast across two pages matches mid-page")

/// One blast run heading west from ox, oy: probes on the square of radius 6, the blast at u 0 (devastation 2, heavy 3, light 5), then again
/// with a wall at u 1 (past the deck's edge) and at u 0's east side (u -1).
/datum/unit_test/exterior/blast_across_seam/proc/blast_scene(datum/exterior_route/R, ox as num, oy as num) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	lease_scene(R, ox, oy, 9)
	for(var/wall_at in list(null, 1, -1))
		var/turf/walled
		var/old_type
		if(!isnull(wall_at))
			walled = west_scene_cell(R, ox, oy, wall_at, 0)
			old_type = walled.type
			walled.ChangeTurf(/turf/simulated/wall/r_wall)
		var/list/probes /*: list(/obj/structure/fixture_seam_blast_probe) */ = list()
		for(var/v in -6 to 6)
			for(var/u in -6 to 6)
				var/turf/T = west_scene_cell(R, ox, oy, u, v)
				if(T == walled)
					probes += null
					continue
				probes += allocate(/obj/structure/fixture_seam_blast_probe, T)
		explosion(west_scene_cell(R, ox, oy, 0, 0), 2, 3, 5, 0, FALSE, 0)
		// The epoch resolves on the explosion system's own step, which waits a tick for its topology commit: tick the kernel until it sleeps.
		for(var/i in 1 to 80)
			if(!SSexplosions.has_work())
				break
			test_ticks(1)
		TEST_ASSERT(!SSexplosions.has_work(), "the blast resolved")
		var/list/heard /*: list(text) */ = list()
		for(var/obj/structure/fixture_seam_blast_probe/probe as anything in probes)
			heard += probe ? "[probe.heard]" : "#"
			if(probe && !QDELETED(probe))
				qdel(probe)
		record += "wall [isnull(wall_at) ? "none" : wall_at]: [jointext(heard, "")]"
		if(walled)
			walled.ChangeTurf(old_type)
	// The blast's visuals may leave smoke (opaque, ten seconds) on the scene; a later scene on the same deck cells would see through it.
	var/cleared = 0
	for(var/v in -9 to 9)
		for(var/u in -9 to 9)
			var/turf/T = west_scene_cell(R, ox, oy, u, v)
			if(!T)
				continue
			for(var/obj/effect/effect/smoke/S in T)
				qdel(S)
				cleared++
	if(cleared)
		log_world("EXTERIOR BLAST: [cleared] smoke cloud(s) the blasts at [ox],[oy] left cleared")

/// An EMP beside a seam reaches the cells past it at the band of their offset (Chebyshev, as across floor): every cell of the square, past the
/// seam on its own level, at the severity mid-page gives the same offset.
/datum/unit_test/exterior/emp_across_seam/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/list/records /*: list(list(text)) */ = list()
	for(var/list/at /*: list(num) */ as anything in seam_placements())
		var/ox = at[1]
		var/oy = at[2]
		lease_scene(R, ox, oy, 6)
		var/turf/epicenter = west_scene_cell(R, ox, oy, 0, 0)
		var/list/flat /*: list(/turf|num) */ = native_emp_falloff_cells(epicenter, list(1, 2, 3, 4))
		TEST_ASSERT_EQUAL(length(flat), 2 * 81, "[ox],[oy]: the whole 9 x 9 square, none cut off at a seam ([length(flat) / 2] cells)")
		var/list/ce /*: list(num) */ = R.canonical_of(epicenter)
		var/list/by_offset /*: list(text = num) */ = list()
		for(var/i in 1 to length(flat) step 2)
			var/turf/T = flat[i]
			var/list/d /*: list(num) */ = R.cell_delta(ce, R.canonical_of(T))
			by_offset["[d[1]],[d[2]]"] = flat[i + 1]
		var/list/record /*: list(text) */ = list()
		for(var/dy in -4 to 4)
			for(var/dx in -4 to 4)
				record += "[dx],[dy]=[isnull(by_offset["[dx],[dy]"]) ? "none" : by_offset["[dx],[dy]"]]"
		records += list(record)
	var/list/inside /*: list(text) */ = records[1]
	TEST_ASSERT(records_match(inside, records[2], "an EMP across the deck's edge"), "an EMP across the deck's edge matches mid-page")
	TEST_ASSERT(records_match(inside, records[3], "an EMP across two pages"), "an EMP across two pages matches mid-page")

/// A radiation pulse beside a seam reaches targets past it with the shielding it has across floor: a wall past the seam and one before it
/// cut the same targets, transmission for transmission (the pulse's trace, SSradiation.trace()).
/datum/unit_test/exterior/radiation_across_seam/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/list/records /*: list(list(text)) */ = list()
	for(var/list/at /*: list(num) */ as anything in seam_placements())
		records += list(radiation_scene(R, at[1], at[2]))
	var/list/inside /*: list(text) */ = records[1]
	log_world("EXTERIOR RADIATION: mid-page record: [jointext(inside, " | ")]")
	TEST_ASSERT(records_match(inside, records[2], "radiation across the deck's edge"), "radiation across the deck's edge matches mid-page")
	TEST_ASSERT(records_match(inside, records[3], "radiation across two pages"), "radiation across two pages matches mid-page")

/// One radiation run heading west from ox, oy: a source at u 0, targets at u -4..6 of rows v 0 and 1, traced open, with a wall at u 2 (past
/// the deck's edge) and with one at u -2 (before it).
/datum/unit_test/exterior/radiation_across_seam/proc/radiation_scene(datum/exterior_route/R, ox as num, oy as num) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	lease_scene(R, ox, oy, 8)
	var/obj/item/source = allocate(/obj/item/stack/material/steel, west_scene_cell(R, ox, oy, 0, 0))
	var/list/targets /*: list(/mob/living) */ = list()
	for(var/v in 0 to 1)
		for(var/u in -4 to 6)
			if(u == 0 && v == 0)
				continue
			targets += rad_mouse(west_scene_cell(R, ox, oy, u, v))
	for(var/wall_at in list(null, 2, -2))
		var/turf/walled
		var/old_type
		if(!isnull(wall_at))
			walled = west_scene_cell(R, ox, oy, wall_at, 0)
			old_type = walled.type
			walled.ChangeTurf(/turf/simulated/wall)
		var/datum/radiation_pulse_information/info = new
		info.max_range = 6
		info.threshold = 0
		info.chance = 100
		info.strength = 100
		SSradiation.trace(source, info)
		var/list/seen /*: list(text) */ = list()
		for(var/mob/living/M as anything in targets)
			var/index = info.targets.Find(M)
			seen += index ? "[round(text2num("[info.transmissions[index]]"), 0.0001)]" : "unseen"
		record += "wall [isnull(wall_at) ? "none" : wall_at]: [jointext(seen, " ")]"
		if(walled)
			walled.ChangeTurf(old_type)

/// A hull face a ship holds is left to it by the route's seam connection, which publishes the rest; when the ship's connection is gone the
/// residency sweep publishes again and takes the face back.
/datum/unit_test/exterior/seam_yields_contested_faces/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/ship = 77
	defer_cleanup(src, PROC_REF(undock), ship)
	// A "ship" docked at the deck's west face of row 60 (its peer anywhere: a cell of the deck far east).
	var/list/docked /*: list(num) */ = vg_set_seam_links(ship, list(2, 60, anchor, WEST, 60, 60, anchor, EAST))
	TEST_ASSERT(docked[1] > 0, "the ship docks ([docked[1]])")
	lease_box(R, 1, 60, 1, 60)
	TEST_ASSERT_EQUAL(R.seam_yielded, 1, "the route leaves the ship's face to it")
	TEST_ASSERT(R.seam_faces >= 22, "and publishes the rest ([R.seam_faces] faces)")
	var/joined = R.seam_faces
	var/list/again /*: list(num) */ = vg_set_seam_links(ship, list(2, 60, anchor, WEST, 60, 60, anchor, EAST))
	TEST_ASSERT(again[1] > 0 && length(again) == 1, "the ship's own republish is whole: the route took none of its faces")
	R.residency_sweep(null)
	TEST_ASSERT_EQUAL(R.seam_yielded, 1, "while the ship is there the face stays its")
	undock(ship)
	R.residency_sweep(null)
	TEST_ASSERT_EQUAL(R.seam_yielded, 0, "the ship gone, the sweep took the face back")
	TEST_ASSERT_EQUAL(R.seam_faces, joined + 1, "one face more is joined")

/datum/unit_test/exterior/seam_yields_contested_faces/proc/undock(ship as num) as null
	vg_set_seam_links(ship, list())

/// A teleport aimed beside a seam scatters over the canonical square (get_teleport_turfs()): the page cells past the deck's edge are in it, the
/// backing perimeter the seam displaced is not, and it holds as many cells as mid-page. An ethereal jaunt crosses the seam onto the page.
/datum/unit_test/exterior/teleport_and_jaunt_across_seam/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_scene(R, 2, 60, 4)
	lease_scene(R, -30, 13, 4)
	var/turf/edge = R.owner_turf(2, 60)
	var/list/near /*: list(/turf) */ = get_teleport_turfs(edge, 2)
	var/list/inside /*: list(/turf) */ = get_teleport_turfs(R.owner_turf(-30, 13), 2)
	TEST_ASSERT_EQUAL(length(near), length(inside), "the square beside the seam holds as many cells as mid-page ([length(near)] / [length(inside)])")
	TEST_ASSERT(R.owner_turf(0, 60) in near, "a page cell two west of the deck's edge is a landing")
	TEST_ASSERT(!(get_step(edge, WEST) in near), "the backing perimeter the seam displaced is not")
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, edge)
	var/obj/effect/dummy/spell_jaunt/holder = allocate(/obj/effect/dummy/spell_jaunt, edge)
	holder.relaymove(body, WEST)
	TEST_ASSERT_EQUAL(holder.loc, R.owner_turf(1, 60), "the jaunt crossed onto the page's cell")

/// Up and down between two pages of a two-deck route: deck 2's page leases on another backing level than its partner below (preferred_slot()),
/// the air links the two levels at the slots' shift (SSmapping.route_z_links(), SSair.push_z_links()), open space on deck 2's page shows the
/// floor of deck 1's page (exterior_below()) while GetBelow() still reads only the deck links, plasma crosses down through it, and the page below
/// leaving blanks the open space (unknown, not a floor) and unlinks the air until it comes back.
/datum/unit_test/exterior/vertical_across_pages/Run()
	var/datum/exterior_route/R = begin_route(deck_count = 2)
	TEST_ASSERT_NOTNULL(R, "a two-deck route starts")
	lease_box(R, -3, 59, -1, 61, 1)
	lease_box(R, -3, 59, -1, 61, 2)
	var/turf/low_raw = R.owner_turf(-2, 60, 1)
	var/turf/high_raw = R.owner_turf(-2, 60, 2)
	TEST_ASSERT(low_raw && high_raw, "both decks' pages are resident")
	TEST_ASSERT(low_raw.z != high_raw.z, "deck 2's page is on another backing level than deck 1's (z[low_raw.z], z[high_raw.z])")
	var/list/links /*: list(num) */ = SSmapping.route_z_links()
	log_world("EXTERIOR VERTICAL: deck 1 page cell [low_raw.x],[low_raw.y],[low_raw.z], deck 2 page cell [high_raw.x],[high_raw.y],[high_raw.z], route links [json_encode(links)]")
	TEST_ASSERT_EQUAL(length(links), 4, "one level pair is linked for the air")
	TEST_ASSERT_EQUAL(links[1], low_raw.z, "from deck 1's page level")
	TEST_ASSERT_EQUAL(links[2], high_raw.z, "up to deck 2's")
	TEST_ASSERT_EQUAL(low_raw.x + links[3], high_raw.x, "at the slots' shift (x)")
	TEST_ASSERT_EQUAL(low_raw.y + links[4], high_raw.y, "at the slots' shift (y)")
	TEST_ASSERT_NULL(GetBelow(high_raw), "GetBelow() reads only the deck links")
	TEST_ASSERT_EQUAL(exterior_below(high_raw), low_raw, "exterior_below() is deck 1's canonical cell")

	// A column: a floor under open space, each ringed by walls.
	var/list/changed /*: list(/turf) */ = list()
	var/turf/open/low = low_raw.ChangeTurf(/turf/simulated/floor)
	var/turf/open/high = high_raw.ChangeTurf(/turf/simulated/open)
	changed += low
	changed += high
	for(var/direction in GLOB.cardinal)
		for(var/deck in 1 to 2)
			var/list/d /*: list(num) */ = list((direction & EAST) ? 1 : ((direction & WEST) ? -1 : 0), (direction & NORTH) ? 1 : ((direction & SOUTH) ? -1 : 0))
			var/turf/ring = R.owner_turf(-2 + d[1], 60 + d[2], deck)
			changed += ring.ChangeTurf(/turf/simulated/wall)
	TEST_ASSERT((low in high.vis_contents), "open space on deck 2's page shows deck 1's floor ([json_encode(high.vis_contents)])")

	// Gas: plasma put into the open turf reaches the floor below it.
	low.air_update_turf(TRUE, FALSE)
	high.air_update_turf(TRUE, FALSE)
	TEST_ASSERT(vg_atmos_turfs_share(high, low), "vertical atmos adjacency follows the route link (rust upper=[json_encode(vg_atmos_cell_info(high))] lower=[json_encode(vg_atmos_cell_info(low))])")
	for(var/datum/gas/g as anything in high.turf_air().get_gases())
		high.turf_air().set_moles(g, 0)
	for(var/datum/gas/g as anything in low.turf_air().get_gases())
		low.turf_air().set_moles(g, 0)
	heat_set(low.turf_air(), T20C, HEAT_SOURCE_OTHER)
	var/datum/gas_mixture/donor = new(70)
	donor.adjust_gas(/datum/gas/plasma, 100)
	heat_set(donor, T20C, HEAT_SOURCE_OTHER)
	high.assume_air(donor)
	high.air_update_turf(TRUE, FALSE)
	var/frames = 0
	while(frames < 20 && low.turf_air().get_moles(/datum/gas/plasma) <= 1)
		SSair.run_gas_frames(1)
		frames++
	TEST_ASSERT(low.turf_air().get_moles(/datum/gas/plasma) > 1, "plasma reached deck 1's floor through the route link after [frames] frame(s)")

	// The page below leaves: the open space shows nothing and waits (it stays open), and the air link goes; it comes back and both return.
	var/datum/exterior_page/P = R.page_on(low)
	TEST_ASSERT_NOTNULL(P, "deck 1's page")
	TEST_ASSERT(R.release_page(P, TRUE, "test"), "deck 1's page is released")
	TEST_ASSERT(!length(high.vis_contents), "with the page below gone the open space shows nothing")
	TEST_ASSERT(exterior_below_waits(high), "what is below is unknown, not nothing")
	TEST_ASSERT(istype(high, /turf/simulated/open), "and the turf stays open")
	TEST_ASSERT_EQUAL(length(SSmapping.route_z_links()), 0, "the air link went with it")
	lease_box(R, -3, 59, -1, 61, 1)
	var/turf/back = R.owner_turf(-2, 60, 1)
	TEST_ASSERT_NOTNULL(back, "deck 1's page is back")
	TEST_ASSERT((back in high.vis_contents), "the open space shows the page below again")
	TEST_ASSERT_EQUAL(length(SSmapping.route_z_links()), 4, "and the air link is back")
	for(var/turf/T as anything in changed)
		if(T && T.z == high.z)
			T.ChangeTurf(/turf/space)

/// The variant with both decks' pages on one backing level (the route's budget is one level, so deck 2's page takes the level its partner holds,
/// preferred_slot()'s avoided level): the air's table cannot link a level to itself, so SSmapping.route_z_links() stays empty and the route
/// publishes its cells' vertical seam links instead (add_vertical_seam_links(): each cell of deck 1's page UP to its cell of deck 2's page,
/// counted in seam_vertical_faces). Open space shows the floor below; plasma crosses down through the open floor and nowhere else (the column's
/// cells share air only with each other: no planar neighbour, nothing in the neighbouring slot); a body climbs up and falls back onto the right
/// cells; the page below leaving removes the links and the air, its return restores them.
/datum/unit_test/exterior/vertical_across_pages/one_backing_level
	var/area/old_area

/datum/unit_test/exterior/vertical_across_pages/one_backing_level/Run()
	var/datum/exterior_route/R = begin_route(deck_count = 2)
	TEST_ASSERT_NOTNULL(R, "a two-deck route starts")
	R.backing_budget = 1 // every page on one backing level
	lease_box(R, -3, 59, -1, 61, 1)
	lease_box(R, -3, 59, -1, 61, 2)
	var/turf/low_raw = R.owner_turf(-2, 60, 1)
	var/turf/high_raw = R.owner_turf(-2, 60, 2)
	TEST_ASSERT(low_raw && high_raw, "both decks' pages are resident")
	TEST_ASSERT_EQUAL(low_raw.z, high_raw.z, "both decks' pages are on one backing level")
	var/datum/exterior_page/low_page = R.page_on(low_raw)
	var/datum/exterior_page/high_page = R.page_on(high_raw)
	TEST_ASSERT(low_page && high_page && low_page.lease.slot != high_page.lease.slot, "in two slots of it")
	log_world("EXTERIOR VERTICAL ONE LEVEL: deck 1 page cell [low_raw.x],[low_raw.y],[low_raw.z] slot [low_page.lease.slot], deck 2 page cell [high_raw.x],[high_raw.y],[high_raw.z] slot [high_page.lease.slot], route links [json_encode(SSmapping.route_z_links())], vertical seam faces [R.seam_vertical_faces], planar [R.seam_faces], open [R.seam_open_faces]")
	TEST_ASSERT_EQUAL(length(SSmapping.route_z_links()), 0, "a level is never linked to itself for the air")
	TEST_ASSERT(R.seam_vertical_faces >= R.page_size * R.page_size, "the seams join every cell of deck 1's page to deck 2's ([R.seam_vertical_faces] vertical faces)")
	TEST_ASSERT_EQUAL(R.seam_vertical_faces % (R.page_size * R.page_size), 0, "whole pages only")
	TEST_ASSERT_NULL(GetBelow(high_raw), "GetBelow() reads only the deck links")
	TEST_ASSERT_EQUAL(exterior_below(high_raw), low_raw, "exterior_below() is deck 1's canonical cell")

	// A column: a floor under open space, each ringed by walls.
	var/list/changed /*: list(/turf) */ = list()
	var/turf/open/low = low_raw.ChangeTurf(/turf/simulated/floor)
	var/turf/open/high = high_raw.ChangeTurf(/turf/simulated/open)
	changed += low
	changed += high
	for(var/direction in GLOB.cardinal)
		for(var/deck in 1 to 2)
			var/list/d /*: list(num) */ = list((direction & EAST) ? 1 : ((direction & WEST) ? -1 : 0), (direction & NORTH) ? 1 : ((direction & SOUTH) ? -1 : 0))
			var/turf/ring = R.owner_turf(-2 + d[1], 60 + d[2], deck)
			changed += ring.ChangeTurf(/turf/simulated/wall)
	defer_cleanup(src, PROC_REF(put_back), changed)
	TEST_ASSERT((low in high.vis_contents), "open space on deck 2's page shows deck 1's floor ([json_encode(high.vis_contents)])")

	// Gas: plasma put into the open turf reaches the floor below it, and the column's cells share air only with each other.
	low.air_update_turf(TRUE, FALSE)
	high.air_update_turf(TRUE, FALSE)
	TEST_ASSERT(vg_atmos_turfs_share(high, low), "vertical atmos adjacency follows the vertical seam link (rust upper=[json_encode(vg_atmos_cell_info(high))] lower=[json_encode(vg_atmos_cell_info(low))])")
	TEST_ASSERT_EQUAL(vg_atmos_open_dirs(low), UP, "deck 1's floor shares air only upward (no leak into the slot beside or the level's own cells)")
	TEST_ASSERT_EQUAL(vg_atmos_open_dirs(high), DOWN, "deck 2's open turf shares air only downward")
	for(var/datum/gas/g as anything in high.turf_air().get_gases())
		high.turf_air().set_moles(g, 0)
	for(var/datum/gas/g as anything in low.turf_air().get_gases())
		low.turf_air().set_moles(g, 0)
	heat_set(low.turf_air(), T20C, HEAT_SOURCE_OTHER)
	var/datum/gas_mixture/donor = new(70)
	donor.adjust_gas(/datum/gas/plasma, 100)
	heat_set(donor, T20C, HEAT_SOURCE_OTHER)
	high.assume_air(donor)
	high.air_update_turf(TRUE, FALSE)
	var/frames = 0
	while(frames < 20 && low.turf_air().get_moles(/datum/gas/plasma) <= 1)
		SSair.run_gas_frames(1)
		frames++
	TEST_ASSERT(low.turf_air().get_moles(/datum/gas/plasma) > 1, "plasma reached deck 1's floor through the vertical seam link after [frames] frame(s)")
	var/total = low.turf_air().get_moles(/datum/gas/plasma) + high.turf_air().get_moles(/datum/gas/plasma)
	TEST_ASSERT(abs(total - 100) < 0.5, "the column holds its plasma ([total] of 100 mol): nothing leaked into the neighbouring slot")

	// A climb (no gravity: the walls are the handhold) and a fall (with gravity), each onto the canonical cell of the other deck.
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, low)
	TEST_ASSERT(body.zMove(UP), "the body climbs up")
	TEST_ASSERT_EQUAL(get_turf(body), high, "onto deck 2's cell over the floor, in the other slot of the same level")
	old_area = get_area(low)
	var/area/grounded = get_area(run_loc_floor_bottom_left)
	TEST_ASSERT(grounded.get_gravity(), "the test floor's area has gravity")
	ChangeArea(low, grounded)
	ChangeArea(high, grounded)
	body.fall()
	TEST_ASSERT_EQUAL(get_turf(body), low, "the body falls through the open turf onto deck 1's floor")
	qdel(body)

	// The page below leaves: the vertical links and the air go; it comes back and both return.
	TEST_ASSERT(R.release_page(low_page, TRUE, "test"), "deck 1's page is released")
	TEST_ASSERT_EQUAL(R.seam_vertical_faces, 0, "no vertical seam link with the page below gone")
	TEST_ASSERT(!length(high.vis_contents), "the open space shows nothing")
	lease_box(R, -3, 59, -1, 61, 1)
	var/turf/back = R.owner_turf(-2, 60, 1)
	TEST_ASSERT_NOTNULL(back, "deck 1's page is back")
	TEST_ASSERT_EQUAL(back.z, high.z, "on the same backing level")
	TEST_ASSERT(R.seam_vertical_faces >= R.page_size * R.page_size, "the vertical seam links are back ([R.seam_vertical_faces])")
	TEST_ASSERT((back in high.vis_contents), "the open space shows the page below again")
	TEST_ASSERT_EQUAL(length(SSmapping.route_z_links()), 0, "still no level-wide link")

/// Puts the column's turfs back to space and their area back (deferred cleanup).
/datum/unit_test/exterior/vertical_across_pages/one_backing_level/proc/put_back(list/changed /*: list(/turf) */) as null
	for(var/turf/T as anything in changed)
		if(!T)
			continue
		if(old_area && get_area(T) != old_area)
			ChangeArea(T, old_area)
		if(!istype(T, /turf/space))
			T.ChangeTurf(/turf/space)

/// The corner gradients of floor lit beside a seam blend across it as across floor: each tile's four corners (lighting_smooth_vertex()) and the
/// levels its underlay is drawn at match mid-page under the translation, on both sides of the deck's edge and of two pages. The corner layer reads
/// a tile's neighbours through the route's seam connection (verdigris corners.rs); with only the backing neighbours, a tile at the seam averaged
/// its corners with nothing past it (the slot's ring and the deck's perimeter have no sample).
/datum/unit_test/exterior/corner_gradient_across_seam/Run()
	smoothing_keep_screens(src)
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/area/lit = new /area/shadekin()
	TEST_ASSERT(lit.dynamic_lighting, "the scene's area is dynamically lit")
	var/list/records /*: list(list(text)) */ = list()
	for(var/list/at /*: list(num) */ as anything in seam_placements())
		records += list(gradient_scene(R, at[1], at[2], lit))
	var/list/inside /*: list(text) */ = records[1]
	log_world("EXTERIOR GRADIENT: mid-page record: [jointext(inside, " | ")]")
	TEST_ASSERT(length(inside) == 4 && !findtext(inside[1], "null"), "the mid-page tiles are lit and drawn ([inside[1]])")
	TEST_ASSERT(records_match(inside, records[2], "corner gradients across the deck's edge"), "corner gradients across the deck's edge match mid-page")
	TEST_ASSERT(records_match(inside, records[3], "corner gradients across two pages"), "corner gradients across two pages match mid-page")

/// One gradient run heading west from ox, oy: floor in a lit area over u -3..4, v -1..1, a lamp at u -1 (one east of the seam), the corner layer
/// drained; the record is, for u -1..2 of row v 0, the four corners (west-south, west-north, east-south, east-north in the scene's frame) and the
/// drawn levels. The scene is put back as it was.
/datum/unit_test/exterior/corner_gradient_across_seam/proc/gradient_scene(datum/exterior_route/R, ox as num, oy as num, area/lit) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	lease_scene(R, ox, oy, 8)
	var/list/restore /*: list(list(/turf|path|/area)) */ = list()
	for(var/v in -1 to 1)
		for(var/u in -3 to 4)
			var/turf/T = west_scene_cell(R, ox, oy, u, v)
			restore += list(list(T, T.type, get_area(T)))
			T = T.ChangeTurf(/turf/simulated/floor)
			ChangeArea(T, lit)
	var/obj/structure/fixture_glow_batch_probe/lamp = allocate(/obj/structure/fixture_glow_batch_probe, west_scene_cell(R, ox, oy, -1, 0))
	set_glow(lamp, list(4, 1, "#ffffff"), TRUE)
	smoothing_drain()
	for(var/u in -1 to 2)
		var/turf/T = west_scene_cell(R, ox, oy, u, 0)
		var/list/corners /*: list(text) */ = list()
		// The scene runs west: its west is the map's WEST (a page is a translation), its south the map's SOUTH.
		for(var/list/c /*: list(num) */ as anything in list(list(-1, -1), list(-1, 1), list(1, -1), list(1, 1)))
			var/list/rgb /*: list(num) */ = lighting_smooth_vertex(T, c[1], c[2])
			corners += rgb ? "[round(rgb[1], 0.0001)]" : "null"
		var/list/state /*: list(num) */ = lighting_smooth_state_of(T)
		record += "u [u]: [jointext(corners, " ")] drawn [state[2] || "none"]"
	qdel(lamp)
	smoothing_drain()
	for(var/list/row /*: list(/turf|path|/area) */ as anything in restore)
		var/turf/T = row[1]
		var/area/A = row[3]
		ChangeArea(T, A)
		T.ChangeTurf(row[2])
	smoothing_drain()

/// A page with no resident page beside it (continuous_space.md step 4): its edges are published unpaired, so a lamp, an EMP and a radiation
/// pulse at its edge stop there as at any page that is not resident, instead of reaching through the slot's ring into the next slot of the
/// backing level (another page's cells, or storage); a floor at the edge still vents to vacuum, as it did into its ring.
/datum/unit_test/exterior/unpaired_page_edge_stops_propagation/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -30, 13, -30, 13) // page -2 alone: page -1 between it and the deck is not leased
	var/datum/exterior_page/P = R.page_at(R.page_coord(-30), R.page_coord(13), 1)
	TEST_ASSERT_NOTNULL(P?.lease, "the lone page is resident")
	TEST_ASSERT_EQUAL(R.seam_faces, 0, "nothing is beside it: no pair")
	TEST_ASSERT_EQUAL(R.seam_open_faces, 4 * R.page_size, "every edge cell of its four sides is published unpaired")
	var/datum/backing_level/level = SSmapping.backing_level_of(P.lease.z)
	var/col = (P.lease.slot - 1) % level.cols
	var/dir = col > 0 ? WEST : EAST // the side with another slot past the ring
	var/turf/edge = locate(dir == WEST ? P.lease.x + 1 : P.lease.x + R.page_size, P.lease.y + round(R.page_size / 2), P.lease.z)
	var/turf/ring = get_step(edge, dir)
	var/turf/beyond = get_step(get_step(ring, dir), dir) // past the next slot's ring: that slot's edge cell
	TEST_ASSERT_EQUAL(R.page_on(edge), P, "the edge cell is the page's")
	TEST_ASSERT(!R.page_on(beyond), "the cell past the ring is not the page's (z[beyond.z] [beyond.x],[beyond.y])")
	log_world("EXTERIOR UNPAIRED: page [P.key] at z[P.lease.z] slot [P.lease.slot] (column [col]); edge [edge.x],[edge.y], ring [ring.x],[ring.y], beyond [beyond.x],[beyond.y], facing [dir2text(dir)]")

	// Light: the reach crosses no ring.
	var/obj/structure/fixture_glow_batch_probe/lamp = allocate(/obj/structure/fixture_glow_batch_probe, edge)
	set_glow(lamp, list(4, 1, "#ffffff"), TRUE)
	SSlighting.light_step(0, TRUE)
	var/datum/light_source/S = lamp.light
	TEST_ASSERT_NOTNULL(S?.glow_reach_key, "the lamp glows")
	TEST_ASSERT(S.glow_seam, "beside an unpaired edge the reach is a seam window (keyed by turf)")
	var/outside = 0
	for(var/turf/T as anything in S.glow_reach)
		if(R.page_on(T) != P)
			outside++
	TEST_ASSERT_EQUAL(outside, 0, "every cell the lamp reaches is the page's own")
	TEST_ASSERT(client_light_level(get_step(edge, turn(dir, 180))) > 0, "the page cell inward of the lamp is lit")
	TEST_ASSERT_EQUAL(client_light_level(ring), 0, "the ring is not lit")
	TEST_ASSERT_EQUAL(client_light_level(beyond), 0, "the next slot is not lit")
	qdel(lamp)
	SSlighting.light_step(0, TRUE)

	// EMP: the square stops at the edge.
	var/list/flat /*: list(/turf|num) */ = native_emp_falloff_cells(edge, list(1, 2, 3, 4))
	var/emp_outside = 0
	for(var/i in 1 to length(flat) step 2)
		var/turf/T = flat[i]
		if(R.page_on(T) != P)
			emp_outside++
	TEST_ASSERT_EQUAL(emp_outside, 0, "no EMP cell is past the edge ([emp_outside] of [length(flat) / 2])")
	TEST_ASSERT_EQUAL(length(flat), 2 * 5 * 9, "the square's page half: five columns of nine")

	// Radiation: a target past the ring is not reached, one inside the page is.
	var/obj/item/source = allocate(/obj/item/stack/material/steel, edge)
	var/mob/living/far = rad_mouse(beyond)
	var/mob/living/near = rad_mouse(get_step(get_step(edge, turn(dir, 180)), turn(dir, 180)))
	var/datum/radiation_pulse_information/info = new
	info.max_range = 6
	info.threshold = 0
	info.chance = 100
	info.strength = 100
	SSradiation.trace(source, info)
	// trace() lists every target on the source's level; the rays (the seam window) say what reaches each: an offset past the unpaired edge is
	// unresolved, and stops the pulse (0) or lies outside the window (-1); with no window the next slot's storage was open floor to them.
	var/near_at = info.targets.Find(near)
	var/far_at = info.targets.Find(far)
	var/near_t = near_at ? text2num("[info.transmissions[near_at]]") : 0
	var/far_t = far_at ? text2num("[info.transmissions[far_at]]") : 0
	log_world("EXTERIOR UNPAIRED: radiation transmission inside the page [near_t], in the next slot [far_at ? far_t : "not a target"]")
	TEST_ASSERT(near_t > 0, "the pulse reaches a target inside the page ([near_t])")
	TEST_ASSERT(far_t <= 0, "and nothing of it reaches one in the next slot ([far_t])")

	// Gas: a floor at the edge, walled on its three other sides, still vents to vacuum through the unpaired face.
	qdel(near)
	qdel(far)
	qdel(source)
	var/list/walled /*: list(/turf) */ = list()
	for(var/side in list(turn(dir, 180), turn(dir, 90), turn(dir, -90)))
		var/turf/W = get_step(edge, side)
		walled += W.ChangeTurf(/turf/simulated/wall)
	var/turf/simulated/floor/F = edge.ChangeTurf(/turf/simulated/floor)
	F.air_update_turf(TRUE, FALSE)
	var/datum/gas_mixture/donor = new(CELL_VOLUME)
	donor.adjust_gas(/datum/gas/plasma, 50)
	heat_set(donor, T20C, HEAT_SOURCE_OTHER)
	F.assume_air(donor)
	F.air_update_turf(TRUE, FALSE)
	var/start = F.turf_air().get_moles(/datum/gas/plasma)
	for(var/i in 1 to 40)
		SSair.run_gas_frames(1)
	var/left = F.turf_air().get_moles(/datum/gas/plasma)
	TEST_ASSERT(start > 1 && left < start / 2, "the edge floor vents through its unpaired face ([start] -> [left] mol of plasma)")
	F.ChangeTurf(/turf/space)
	for(var/turf/W as anything in walled)
		W.ChangeTurf(/turf/space)
