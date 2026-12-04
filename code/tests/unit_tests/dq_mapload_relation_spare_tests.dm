/**
 * Relation writes an atom makes as part of its own construction are spared the per-write propagation and reconciled once
 * (code/engine/refs/table.dm, own_field_changed()):
 * - a machine joins its area's power in phase 0 (machine_power_join(), setup(early = TRUE)), before its stats exist: the stat layer's work for the
 *   write is spared and stat_holder_init() computes its draws on the area's demand, its has_power and its hop to the area once, from the joined area;
 * - a floor lays its flooring in its setup() rows: the write's publish is noted and construction_birth() publishes it once.
 * Each test checks the result against the unspared path: a live write on a born atom, or the same build with silent construction off.
 */
/datum/unit_test/dq_mapload_relation_spare
	abstract_type = /datum/unit_test/dq_mapload_relation_spare

/// The area's three demand stats and the machine's power reading, as text.
/datum/unit_test/dq_mapload_relation_spare/proc/power_state(obj/machinery/M, area/A)
	var/list/readers = A.rx?.stats?.hop_in?[nameof(M.power_area)]
	return "equip [stat_value(A, STAT_DEMAND_EQUIP)] light [stat_value(A, STAT_DEMAND_LIGHT)] environ [stat_value(A, STAT_DEMAND_ENVIRON)] has_power [!!stat_value(M, STAT_HAS_POWER)] hop [!!(M in readers)] joined [M.power_area == A]"

/// A machine made at run time joins its area before its stats exist (the spare), and ends with the stats a live join of the born machine gives.
/datum/unit_test/dq_mapload_relation_spare/machine_power_join_matches_live

/datum/unit_test/dq_mapload_relation_spare/machine_power_join_matches_live/Run()
	var/turf/T = test_floor()
	var/area/A = get_area(T)
	var/equip_before = stat_value(A, STAT_DEMAND_EQUIP)
	var/spared_before = GLOB.rel_writes_construction_spared
	var/obj/machinery/contraband_scanner/M = allocate(/obj/machinery/contraband_scanner, T)
	stat_drain_point()
	var/spared = GLOB.rel_writes_construction_spared - spared_before
	var/built = power_state(M, A)
	var/equip_built = stat_value(A, STAT_DEMAND_EQUIP)
	log_world("dq_mapload_relation_spare: built [built] (spared [spared] write\s)")
	TEST_ASSERT(spared >= 1, "the phase 0 join was spared the stat layer's per-write work")
	TEST_ASSERT_EQUAL(M.power_area, A, "the machine joined the area it stands in")
	TEST_ASSERT(M in A.power_machines, "and is among the area's power machines")
	TEST_ASSERT_EQUAL(equip_built - equip_before, M.power_demand(), "its idle draw reached the area's equipment demand once")
	// The unspared path: the born machine leaves and joins again through live writes.
	rel_set(M, nameof(M.power_area), null)
	stat_drain_point()
	TEST_ASSERT_EQUAL(stat_value(A, STAT_DEMAND_EQUIP), equip_before, "leaving takes its draw off the demand")
	rel_set(M, nameof(M.power_area), A)
	stat_drain_point()
	var/live = power_state(M, A)
	log_world("dq_mapload_relation_spare: live [live]")
	TEST_ASSERT_EQUAL(built, live, "the spared join ends where a live join does")

/// A floor laid in its setup() rows looks the same whether its flooring write was noted for its birth (silent construction) or published at once.
/datum/unit_test/dq_mapload_relation_spare/floor_lay_matches_loud

/// What a floor shows and holds: its flooring, its look and the overlays drawn on it.
/datum/unit_test/dq_mapload_relation_spare/floor_lay_matches_loud/proc/floor_state(turf/simulated/floor/F)
	var/list/states = list()
	for(var/overlay_entry in F.overlays) // appearances, not images
		var/image/overlay_image = overlay_entry
		states += "[overlay_image.icon_state]/[overlay_image.dir]"
	return "[F.flooring?.type]|[F.flooring_override]|[F.plating_exposed]|[F.icon]|[F.icon_state]|[F.name]|[F.edge_key_sent]|[jointext(states, ";")]"

/// Turns `T` into a carpet floor with silent construction on or off, settles its draws and returns what it shows.
/datum/unit_test/dq_mapload_relation_spare/floor_lay_matches_loud/proc/lay(turf/T, silent)
	set_global("silent_construction", silent)
	var/turf/simulated/floor/F = T.ChangeTurf(/turf/simulated/floor/carpet)
	set_global("silent_construction", TRUE)
	stat_drain_point()
	refresh_flush()
	return floor_state(F)

/datum/unit_test/dq_mapload_relation_spare/floor_lay_matches_loud/Run()
	var/turf/T = get_step(test_floor(), EAST)
	TEST_ASSERT(istype(T, /turf/simulated/floor), "the tile east of the test floor is a floor")
	var/original = T.type
	var/noted_before = GLOB.rel_writes_construction_noted
	var/silent = lay(T, TRUE)
	var/noted = GLOB.rel_writes_construction_noted - noted_before
	T = locate(T.x, T.y, T.z)
	T.ChangeTurf(original)
	T = locate(T.x, T.y, T.z)
	var/loud = lay(T, FALSE)
	T = locate(T.x, T.y, T.z)
	T.ChangeTurf(original)
	refresh_flush()
	log_world("dq_mapload_relation_spare: floor silent [silent] / loud [loud] (noted [noted])")
	TEST_ASSERT(noted >= 1, "the flooring write was noted for the floor's birth")
	TEST_ASSERT(findtext(silent, "/datum/decl/flooring/carpet"), "the carpet was laid: [silent]")
	TEST_ASSERT_EQUAL(silent, loud, "the floor looks the same either way")
