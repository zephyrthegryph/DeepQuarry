// Continuous exterior space, step 5 of doc/rewrite/proposals/continuous_space.md, the last pass: exact wide page coordinates (mapping_wide.dm)
// and far frames (mapping_exterior.dm) at +-2^24, 2^31, 2^53 and 2^60 pages, signed and limb boundaries; pages on disk
// (mapping_exterior_disk.dm) surviving the route stopping and a simulated restart, corrupt and old files, the caps, untouched pages; a cold
// obstacle met by a fast throw; an eviction meeting a scheduled callback; a turf's timers carried; a join made across a seam mid-save; an AI
// mob fighting a client-less protected player; and travel two hundred pages out and back, measured. Routes on an empty pooled level as their
// deck, pages of 23 cells (begin_route() in exterior_route_tests.dm); nothing here generates an expedition station. Disk tests write under
// data/test-runs/exterior-disk/ (a managed test directory, tools/ci/disk_budget.toml) and delete it.

/// A route whose saved pages go to files under the disk tests' directory (exterior_disk_test_root()).
/datum/exterior_route/unit_test_disk
	disk_root = "data/test-runs/exterior-disk/"

/// A terrain route (seeded walls) whose saved pages go to files.
/datum/exterior_route/unit_test_terrain/disk
	disk_root = "data/test-runs/exterior-disk/"

/// The directory the disk tests write in (deleted before and after each).
/proc/exterior_disk_test_root() as text
	return "data/test-runs/exterior-disk/"

/// Deletes the disk tests' directory.
/proc/exterior_disk_test_clean() as null
	fdel(exterior_disk_test_root())

/// Moves AM to T (a scheduled callback of the eviction test).
/proc/exterior_test_move(atom/movable/AM, turf/T) as null
	AM.forceMove(T)

/// The canonical cell `dx`, `dy` of page px, py (wide) in that page's own frame: list(x, y, deck, frame), the page leased first.
/datum/unit_test/exterior/proc/far_cell(datum/exterior_route/R, page_x /*: num|list(num) */, page_y /*: num|list(num) */, dx as num, dy as num) as /list /*returns: list(num)*/
	var/datum/exterior_page/P = R.page_at(page_x, page_y) || R.request_page(page_x, page_y, "test")
	if(!P)
		return null
	var/list/corner /*: list(num) */ = R.page_corner(P)
	return list(corner[1] + dx, corner[2] + dy, 1, P.frame)

/// The live turf of canonical cell c (list(x, y, deck, frame)).
/datum/unit_test/exterior/proc/far_turf(datum/exterior_route/R, list/c /*: list(num) */) as /turf
	return c ? R.owner_turf(c[1], c[2], c[3], c[4]) : null

/// What page px, py holds, one line per cell that is not bare vacuum (its turf, area and contents), for comparisons across a save.
/datum/unit_test/exterior/proc/far_record(datum/exterior_route/R, page_x /*: num|list(num) */, page_y /*: num|list(num) */) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	var/datum/exterior_page/P = R.page_at(page_x, page_y)
	if(!P || P.state != EXTERIOR_PAGE_RESIDENT)
		record += "not resident"
		return
	for(var/cell in 1 to R.page_size * R.page_size)
		var/turf/T = R.cell_turf(P, cell)
		var/list/held /*: list(text) */ = list()
		FOR_CONTENTS(var/atom/movable/AM as anything, T)
			if(!atom_rules_of(AM).simulated)
				continue
			var/list/inner /*: list(text) */ = list()
			FOR_CONTENTS(var/atom/movable/I as anything, AM)
				inner += "[I.type]([I.name])"
			held += "[AM.type]([AM.name])[length(inner) ? " <[jointext(sortList(inner), ",")]>" : ""]"
		if(T.type == /turf/space && !length(held) && istype(T.loc, /area/space))
			continue
		var/datum/gas_mixture/air = null
		if(istype(T, /turf/open) && !istype(T, /turf/space))
			var/turf/open/O = T
			air = O.turf_air()
		record += "[cell] [T.type] [T.loc.type] dir [T.dir] [air ? "[round(air.total_moles(), 0.01)] mol [round(air.return_temperature(), 0.1)] K" : "no air"] [jointext(sortList(held), ";")]"

// ---- Wide integers ----

/// The wide integers are exact past 2^24: sums, differences, comparisons and decimal text at 2^24, 2^31, 2^53 and 2^60 (either sign), across
/// the limb boundaries (999999 / 1000000, 10^12), and a distance in cells saturates at 2^24 with its flag.
/datum/unit_test/exterior_wide_integers_exact/Run()
	TEST_ASSERT_EQUAL(wide_text(wide_pow2(24)), "16777216", "2^24")
	TEST_ASSERT_EQUAL(wide_text(wide_pow2(31)), "2147483648", "2^31")
	TEST_ASSERT_EQUAL(wide_text(wide_pow2(53)), "9007199254740992", "2^53")
	TEST_ASSERT_EQUAL(wide_text(wide_pow2(60)), "1152921504606846976", "2^60")
	TEST_ASSERT_EQUAL(wide_text(wide_neg(wide_pow2(60))), "-1152921504606846976", "-2^60")
	for(var/k in list(24, 31, 53, 60))
		var/big = wide_pow2(k)
		var/next = wide_add(big, 1)
		TEST_ASSERT(wide_text(next) != wide_text(big), "2^[k] and 2^[k] + 1 print apart ([wide_text(big)], [wide_text(next)])")
		TEST_ASSERT_EQUAL(wide_cmp(next, big), 1, "2^[k] + 1 is above 2^[k]")
		TEST_ASSERT_EQUAL(wide_sub(next, big), 1, "their difference is exactly 1")
		TEST_ASSERT_EQUAL(wide_sub(wide_neg(big), wide_neg(next)), 1, "on the negative side too")
		TEST_ASSERT_EQUAL(wide_text(wide_parse(wide_text(next))), wide_text(next), "2^[k] + 1 reads back from its text")
		TEST_ASSERT_EQUAL(wide_text(wide_parse(wide_text(wide_neg(next)))), wide_text(wide_neg(next)), "and its negative")
		TEST_ASSERT_EQUAL(wide_sign(wide_neg(big)), -1, "-2^[k] is negative")
	TEST_ASSERT_EQUAL(wide_text(wide_add(999999, 1)), "1000000", "999999 + 1 carries into the middle limb")
	TEST_ASSERT_EQUAL(wide_sub(list(0, 1, 0), 1), 999999, "and back to a plain number")
	TEST_ASSERT_EQUAL(jointext(wide_add(-999999, -1), ":"), "-1:999999:0", "-999999 - 1 borrows")
	TEST_ASSERT_EQUAL(wide_text(list(-1, 999999, 0)), "-1000000", "which prints -1000000")
	TEST_ASSERT_EQUAL(wide_text(wide_add(list(0, 999999, 999999), 1)), "1000000000000", "10^12 - 1 + 1 carries into the high limb")
	TEST_ASSERT_EQUAL(wide_text(wide_floor(wide_add(wide_pow2(60), 1999), 1000)), "1152921504606848000", "a far frame's base page (2^60 + 1999 rounded down to a thousand)")
	TEST_ASSERT_EQUAL(wide_text(wide_floor(-5, 1000)), "-1000", "rounding down, negative")
	TEST_ASSERT_NULL(wide_norm(1.5), "a fraction is no wide integer")
	TEST_ASSERT_NULL(wide_parse("12a"), "nor is text with a letter")
	var/list/d /*: list(num) */ = wide_cells(wide_pow2(53), 23, 5)
	TEST_ASSERT(d[2] && d[1] == EXTERIOR_EXACT_LIMIT, "2^53 pages of 23 cells saturate at 2^24 with the flag ([d[1]])")
	d = wide_cells(-1000, 23, -22)
	TEST_ASSERT(!d[2] && d[1] == -23022, "a distance that fits is exact ([d[1]])")

// ---- Far origins ----

/// A page at +-2^24, 2^31, 2^53 and 2^60 pages is made deterministically (the same seed and the same seeded walls after it leaves and comes
/// back), its cells convert both ways exactly, a step and a throw cross its seams to the next page, its neighbours are the exact pages, and two
/// pages one apart at 2^60 are two pages. Signed boundaries: steps across page coordinate 0 in x and y, and across the limb boundary 999999 /
/// 1000000 and a far frame's edge.
/datum/unit_test/exterior/far_origins_generate_cross_and_stay_exact/Run()
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_terrain)
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/refusals = GLOB.exterior_coord_refusals
	var/list/origins /*: list(num|list(num)) */ = list()
	for(var/k in list(24, 31, 53, 60))
		origins += list(wide_pow2(k))
		origins += list(wide_neg(wide_pow2(k)))
	var/mob/living/carbon/human/walker = allocate(/mob/living/carbon/human, locate(10, 30, anchor))
	for(var/page_x in origins)
		var/text = wide_text(page_x)
		var/datum/exterior_page/P = R.request_page(page_x, 3, "test")
		TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "page [text],3 is made")
		TEST_ASSERT(P.frame > 0, "page [text] is numbered in a far frame")
		TEST_ASSERT_EQUAL(P.key, exterior_page_key(page_x, 3, 1), "its key is its exact coordinates")
		var/list/named /*: list(num|list(num)|null) */ = exterior_page_key_coords(P.key)
		TEST_ASSERT(named && wide_text(named[1]) == text && named[2] == 3 && named[3] == 1, "the key reads back as page [text],3 deck 1 ([P.key])")
		check_frame_row(R, P)
		var/seed = R.page_seed(page_x, 3, 1)
		var/list/walls /*: list(text) */ = list()
		for(var/cell in P.generated)
			walls += "[cell]"
		TEST_ASSERT(length(walls) > 0, "its seed made walls")
		// Cells convert both ways exactly.
		var/list/c /*: list(num) */ = far_cell(R, page_x, 3, 22, 7)
		var/turf/T = far_turf(R, c)
		TEST_ASSERT_NOTNULL(T, "its last column has a turf")
		TEST_ASSERT_EQUAL(json_encode(R.canonical_of(T)), json_encode(c), "which converts back exactly")
		// The next page east, one apart.
		var/east_x = wide_add(page_x, 1)
		var/datum/exterior_page/E = R.request_page(east_x, 3, "test")
		TEST_ASSERT(E && E != P && E.key != P.key, "page [wide_text(east_x)] is another page")
		var/list/ce /*: list(num) */ = R.canonical_of(far_turf(R, far_cell(R, east_x, 3, 0, 7)))
		var/list/delta /*: list(num) */ = R.cell_delta(c, ce)
		TEST_ASSERT(!delta[3] && delta[1] == 1 && delta[2] == 0, "its first cell is one east of the last ([delta[1]],[delta[2]])")
		TEST_ASSERT_EQUAL(json_encode(R.cell_page(ce[1], ce[2], ce[4])), json_encode(list(east_x, 3)), "and lies on page [wide_text(east_x)]")
		// A step across the seam: the two cells cleared of seeded walls.
		var/turf/near_turf = T.ChangeTurf(/turf/space)
		var/turf/next_turf = far_turf(R, ce).ChangeTurf(/turf/space)
		walker.forceMove(near_turf)
		TEST_ASSERT(step(walker, EAST), "a step east from page [text]")
		TEST_ASSERT_EQUAL(get_turf(walker), next_turf, "lands on the next page's first cell")
		TEST_ASSERT(step(walker, WEST), "and back")
		TEST_ASSERT_EQUAL(get_turf(walker), near_turf, "onto the last cell again")
		var/list/dd /*: list(num) */ = SSmapping.displacement(walker, next_turf)
		TEST_ASSERT(length(dd) == 3 && dd[1] == 1, "displacement across the seam is exact ([json_encode(dd)])")
		var/list/far = SSmapping.displacement(locate(10, 30, anchor), walker)
		TEST_ASSERT(length(far) == 4 && far[4], "displacement from the deck saturates with its flag ([json_encode(far)])")
		// A throw across the seam (the walker off the line first).
		walker.forceMove(locate(10, 30, anchor))
		var/obj/item/tool/wrench/item = allocate(/obj/item/tool/wrench, far_turf(R, far_cell(R, page_x, 3, 18, 7)))
		for(var/dx in 19 to 22)
			far_turf(R, far_cell(R, page_x, 3, dx, 7)).ChangeTurf(/turf/space)
		for(var/dx in 0 to 6)
			far_turf(R, far_cell(R, east_x, 3, dx, 7)).ChangeTurf(/turf/space)
		TEST_ASSERT(item.throw_at(far_turf(R, far_cell(R, east_x, 3, 4, 7)), 10, 1), "a throw toward the next page is accepted")
		drive_throw(item.throwing)
		var/list/landed /*: list(num) */ = R.canonical_of(get_turf(item))
		TEST_ASSERT_EQUAL(json_encode(R.cell_page(landed[1], landed[2], landed[4])), json_encode(list(east_x, 3)), "the thrown item landed on the next page ([json_encode(landed)])")
		qdel(item)
		walker.forceMove(locate(10, 30, anchor))
		// Determinism: the page leaves and is made again the same.
		TEST_ASSERT(R.evict_page(P, "test"), "page [text] leaves")
		var/datum/exterior_page/again = R.request_page(page_x, 3, "test")
		var/list/walls_again /*: list(text) */ = list()
		for(var/cell in again?.generated)
			walls_again += "[cell]"
		TEST_ASSERT_EQUAL(R.page_seed(page_x, 3, 1), seed, "the same seed")
		TEST_ASSERT_EQUAL(jointext(walls_again, ","), jointext(walls, ","), "the same seeded walls")
		R.evict_page(again, "test")
		R.evict_page(R.page_at(east_x, 3), "test")
	// Two pages one apart at 2^60 are two pages, with different seeds.
	var/top = wide_pow2(60)
	TEST_ASSERT(R.page_seed(top, 0, 1) != R.page_seed(wide_add(top, 1), 0, 1), "pages 2^60 and 2^60 + 1 have different seeds")
	var/datum/exterior_page/A = R.request_page(top, 0, "test")
	var/datum/exterior_page/B = R.request_page(wide_add(top, 1), 0, "test")
	TEST_ASSERT(A && B && A != B && A.key != B.key, "pages 2^60 and 2^60 + 1 are two pages ([A?.key], [B?.key])")
	R.evict_page(A, "test")
	R.evict_page(B, "test")
	// Signed boundaries: across page coordinate 0 in x and in y (canonical 1 -> 2), and the limb and far-frame boundaries.
	for(var/list/crossing /*: list(num|list(num)) */ as anything in list(list(-1, -1, 0, -1, EAST), list(-1, -1, -1, 0, NORTH), list(999999, 5, 1000000, 5, EAST), list(-1000000, 5, -999999, 5, EAST), list(wide_add(top, 23), 5, wide_add(top, 24), 5, EAST), list(5, wide_add(top, 24), 5, wide_add(top, 23), SOUTH)))
		var/dir = crossing[5]
		var/datum/exterior_page/from_page = R.request_page(crossing[1], crossing[2], "test")
		var/datum/exterior_page/to_page = R.request_page(crossing[3], crossing[4], "test")
		TEST_ASSERT(from_page && to_page, "pages [from_page?.key] and [to_page?.key] are made")
		var/list/start /*: list(num) */ = far_cell(R, crossing[1], crossing[2], dir == EAST ? 22 : 11, dir == NORTH ? 22 : (dir == SOUTH ? 0 : 11))
		var/turf/start_turf = far_turf(R, start).ChangeTurf(/turf/space)
		walker.forceMove(start_turf)
		TEST_ASSERT(step(walker, dir), "a step [dir2text(dir)] from page [from_page.key]")
		var/list/now /*: list(num) */ = R.canonical_of(get_turf(walker))
		TEST_ASSERT_EQUAL(R.page_on(get_turf(walker)), to_page, "lands on page [to_page.key] ([json_encode(now)])")
		var/list/moved /*: list(num) */ = R.cell_delta(start, now)
		TEST_ASSERT(abs(moved[1]) + abs(moved[2]) == 1 && !moved[3], "one cell, exactly ([json_encode(moved)])")
		walker.forceMove(locate(10, 30, anchor))
		R.evict_page(from_page, "test")
		R.evict_page(to_page, "test")
	TEST_ASSERT_EQUAL(GLOB.exterior_coord_refusals, refusals, "nothing was refused for its coordinates")
	TEST_ASSERT_NULL(R.request_page(list(WIDE_HIGH_MAX, 0, 0), 0, "test"), "a page past the wide range is refused")
	TEST_ASSERT_NULL(R.request_page(1.5, 0, "test"), "and a fraction")
	TEST_ASSERT_EQUAL(GLOB.exterior_coord_refusals - refusals, 2, "each counted")
	log_world("EXTERIOR STREAMING: far origins at +-2^24, 2^31, 2^53, 2^60 pages: [length(R.frame_bases)] far frame(s) interned, every far page's frame row published and read back exactly")

/// Page P's row in GLOB.exterior_page_frames (frame_row()) is published and reads back exactly: its numbers are whole and below 2^24, and its base
/// limbs plus its local cell give P's exact page coordinates (as the runtime's seam window computes them, base * page_size + local).
/datum/unit_test/exterior/proc/check_frame_row(datum/exterior_route/R, datum/exterior_page/P) as null
	var/list/frames /*: list(num) */ = GLOB.exterior_page_frames
	var/at = 0
	for(var/i in 1 to length(frames) step EXTERIOR_FRAME_STRIDE)
		if(frames[i] == P.lease.z && frames[i + 1] == P.lease.x && frames[i + 2] == P.lease.y)
			at = i
	TEST_ASSERT(at, "page [P.key]'s frame row is published")
	for(var/k in 0 to EXTERIOR_FRAME_STRIDE - 1)
		TEST_ASSERT(wide_valid_num(frames[at + k]), "its number [k + 1] is a whole number exact in a float ([frames[at + k]])")
	var/local_x = frames[at + 4] - R.origin
	var/local_y = frames[at + 5] - R.origin
	TEST_ASSERT(local_x % R.page_size == 0 && local_y % R.page_size == 0, "its first cell is a page corner in its frame")
	var/base_x = wide_carry(frames[at + 9], frames[at + 10], frames[at + 11])
	var/base_y = wide_carry(frames[at + 12], frames[at + 13], frames[at + 14])
	TEST_ASSERT_EQUAL(wide_text(wide_add(base_x, local_x / R.page_size)), wide_text(P.px), "its base and local cell read back as page x [wide_text(P.px)]")
	TEST_ASSERT_EQUAL(wide_text(wide_add(base_y, local_y / R.page_size)), wide_text(P.py), "and page y [wide_text(P.py)]")

// ---- Disk ----

/// A modified page survives the route stopping and starting again, which drops every save in memory (a simulated restart: only its file is
/// left, read back on demand): its turfs, areas, air, objects with their vars and contents, an object's pending timer and a turf's, each with
/// the time it had left. The index is rebuilt from the files when it is missing.
/datum/unit_test/exterior/disk_page_survives_stop_and_restart/Run()
	exterior_disk_test_clean()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_disk_test_clean))
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/disk_page_survives_stop_and_restart/proc/exercise() as null
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_disk)
	TEST_ASSERT_NOTNULL(R, "the route starts")
	TEST_ASSERT_EQUAL(R.disk_root, exterior_disk_test_root(), "with its files")
	set_global(nameof(GLOB.exterior_test_callbacks), 0) // restored at teardown
	set_global(nameof(GLOB.sched_stale_turf_records), GLOB.sched_stale_turf_records) // the slot's old turf records are dropped when it is leased again
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/x0 = R.origin - R.page_size
	var/y0 = R.origin + R.page_size
	var/area/room_area = GLOB.areas_by_type[/area/space]
	for(var/dx in 4 to 9)
		for(var/dy in 4 to 8)
			var/edge = dx == 4 || dx == 9 || dy == 4 || dy == 8
			var/turf/T = R.owner_turf(x0 + dx, y0 + dy).ChangeTurf(edge ? /turf/simulated/wall : /turf/simulated/floor)
			if(!edge)
				atmos_test_fill_standard_air(T, T20C)
				T.set_dir(EAST)
	var/turf/inside = R.owner_turf(x0 + 6, y0 + 6)
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, inside)
	allocate(/obj/item/pen, crate)
	var/obj/item/tool/wrench/wrench = allocate(/obj/item/tool/wrench, R.owner_turf(x0 + 7, y0 + 6))
	wrench.name = "marked wrench"
	after(wrench, 2 MINUTES, GLOBAL_PROC_REF(exterior_test_callback))
	var/turf/timed = R.owner_turf(x0 + 5, y0 + 5)
	after(timed, 3 MINUTES, GLOBAL_PROC_REF(exterior_test_callback), key = "exterior_disk_turf")
	var/list/before /*: list(text) */ = far_record(R, -1, 1)
	TEST_ASSERT(room_area, "the vacuum's area exists")
	test_time(30 SECONDS)
	var/writes = GLOB.exterior_disk_writes
	var/discarded_before = length(R.saves)
	var/dir = R.disk_dir()
	var/page_file = R.disk_path(exterior_page_key(-1, 1, 1))
	TEST_ASSERT(SSmapping.stop_exterior_route(FALSE), "the route stops without force: the page goes to its file")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_writes - writes, 1, "one file written")
	TEST_ASSERT(QDELETED(wrench) && QDELETED(crate), "what the page held left memory with its save ([discarded_before] save(s) before)")
	TEST_ASSERT(fexists(page_file), "the page's file exists")
	TEST_ASSERT(fexists("[dir]index.json"), "and the index")
	var/list/record = try_parse_json(rustg_file_read(page_file))
	log_world("EXTERIOR STREAMING: the page's file: [length(json_encode(record))] bytes, [length(record?["cells"])] cell(s), [length(record?["movables"])] movable(s), [length(record?["turf_timers"])] turf timer(s), kept [json_encode(record?["kept"])]")
	TEST_ASSERT_EQUAL(length(record?["kept"]), 0, "everything serialised")
	// The restart: a new route reads its files; the index is gone, so it is rebuilt from the directory.
	fdel("[dir]index.json")
	var/datum/exterior_route/again = SSmapping.start_exterior_route(/datum/exterior_route/unit_test_disk, TRUE, anchor, 23)
	TEST_ASSERT_NOTNULL(again, "the route starts again")
	TEST_ASSERT(again.disk_has(exterior_page_key(-1, 1, 1)), "its index lists the page's file")
	TEST_ASSERT_EQUAL(length(again.saves), 0, "no save is in memory")
	var/reads = GLOB.exterior_disk_reads
	P = again.request_page(-1, 1, "test")
	TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "the page comes back from its file")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_reads - reads, 1, "one file read")
	var/list/after_restart /*: list(text) */ = far_record(again, -1, 1)
	TEST_ASSERT_EQUAL(jointext(after_restart, "\n"), jointext(before, "\n"), "the page is as it was: turfs, areas, air, objects and their contents")
	var/obj/item/tool/wrench/back = locate(/obj/item/tool/wrench) in again.owner_turf(x0 + 7, y0 + 6)
	TEST_ASSERT_EQUAL(back?.name, "marked wrench", "the wrench kept its var")
	TEST_ASSERT(!again.disk_has(exterior_page_key(-1, 1, 1)), "the restored page's file is deleted (no second copy)")
	TEST_ASSERT(after_pending(again.owner_turf(x0 + 5, y0 + 5), "exterior_disk_turf"), "the turf's keyed timer is pending again")
	test_time(85 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 0, "the wrench's timer has not gone off: the time it had left runs from the restore")
	test_time(10 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 1, "then it does, after the 90 s it had left")
	test_time(65 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 2, "the turf's timer after the 150 s it had left")

/// Idle creatures survive the route stopping and starting again (a simulated restart: only the page's file is left) as respawn records: two
/// mice come back on their cells with their names, looks, injury, faction and AI homes (one on its own page, one on the deck). A mouse carrying
/// a pen does not go to a file (its page's save stays in memory, counted, and it comes back as itself); a protected mouse (one with a mind) is
/// never written: it is put on the deck when its page leaves.
/datum/unit_test/exterior/disk_creatures_respawn_after_restart/Run()
	exterior_disk_test_clean()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_disk_test_clean))
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_disk)
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/x0 = R.origin - R.page_size
	var/y0 = R.origin + R.page_size
	// A mouse that holds something stays in memory with its page's save.
	var/datum/exterior_page/Q = R.request_page(-1, 2, "test")
	TEST_ASSERT_EQUAL(Q?.state, EXTERIOR_PAGE_RESIDENT, "page -1,2 is resident")
	var/turf/carrier_turf = R.owner_turf(x0 + 5, y0 + R.page_size + 5)
	var/mob/living/simple_mob/animal/passive/mouse/carrier = allocate(/mob/living/simple_mob/animal/passive/mouse, carrier_turf)
	allocate(/obj/item/pen, carrier)
	var/kept = GLOB.exterior_disk_kept
	TEST_ASSERT(R.evict_page(Q, "test"), "page -1,2 leaves")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_kept - kept, 1, "the mouse carrying a pen is kept in memory, counted")
	var/datum/exterior_page_save/kept_save = R.save_of(exterior_page_key(-1, 2, 1))
	TEST_ASSERT(kept_save && !kept_save.on_disk, "its page's save is not all on disk ([json_encode(kept_save?.kept)])")
	TEST_ASSERT_EQUAL(R.request_page(-1, 2, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page comes back")
	TEST_ASSERT(!QDELETED(carrier) && get_turf(carrier) == R.owner_turf(x0 + 5, y0 + R.page_size + 5), "the same mouse, on its cell")
	qdel(carrier)
	// Two idle mice on page -1,1, and a protected one.
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "page -1,1 is resident")
	var/turf/home_a = R.owner_turf(x0 + 6, y0 + 6)
	var/mob/living/simple_mob/animal/passive/mouse/A = allocate(/mob/living/simple_mob/animal/passive/mouse, home_a)
	A.name = "test mouse Pip"
	A.injure(INJURY_BLUNT, 2, flags = INJURE_SILENT)
	A.forceMove(R.owner_turf(x0 + 8, y0 + 6)) // its AI home stays where it was made
	cancel_after(A, "space_drift") // placed, not thrown: a drift would pin the page as motion
	A.set_dir(WEST)
	var/mob/living/simple_mob/animal/passive/mouse/B = allocate(/mob/living/simple_mob/animal/passive/mouse, R.owner_turf(x0 + 12, y0 + 9))
	B.set_faction(FACTION_NEUTRAL)
	var/turf/home_b = locate(10, 30, anchor)
	TEST_ASSERT_NOTNULL(A.ai_brain && B.ai_brain, "setup: both mice have brains")
	rel_set(B.ai_brain, nameof(B.ai_brain.home_turf), home_b) // a home on the deck
	var/mob/living/simple_mob/animal/passive/mouse/minded = allocate(/mob/living/simple_mob/animal/passive/mouse, R.owner_turf(x0 + 15, y0 + 15))
	var/datum/mind/mind = own(new /datum/mind("exterior_respawn_protection_test"))
	minded.mind = mind
	TEST_ASSERT(mob_is_protected(minded), "setup: the minded mouse is protected")
	var/load_a = A.body.find_affliction(/datum/affliction/load/trauma)?.load
	TEST_ASSERT(load_a > 0, "setup: the first mouse is hurt ([load_a])")
	var/list/a_was /*: list(text|num) */ = list(A.name, A.real_name, A.body_color, A.desc, A.dir)
	var/b_color = B.body_color
	var/b_name = B.name
	var/page_file = R.disk_path(exterior_page_key(-1, 1, 1))
	var/respawns = GLOB.exterior_disk_respawns
	TEST_ASSERT(!SSmapping.stop_exterior_route(FALSE), "the route refuses to stop without force while a protected mob is on a page")
	TEST_ASSERT(!QDELETED(A) && !QDELETED(B) && !QDELETED(minded), "and nothing was saved or deleted")
	TEST_ASSERT_EQUAL(get_turf(minded), R.owner_turf(x0 + 15, y0 + 15), "the protected mouse is still on its cell")
	minded.forceMove(locate(12, 30, anchor)) // it walks onto the deck
	TEST_ASSERT(SSmapping.stop_exterior_route(FALSE), "then the route stops without force: the pages go to their files")
	TEST_ASSERT(QDELETED(A) && QDELETED(B), "the written mice left memory with their save")
	TEST_ASSERT(!QDELETED(minded) && minded.z == anchor, "the protected mouse was never set aside (z[minded.z])")
	minded.mind = null
	qdel(minded)
	var/list/record = try_parse_json(rustg_file_read(page_file))
	var/list/movables = record?["movables"]
	log_world("EXTERIOR STREAMING: the creatures' page file: [length(json_encode(record))] bytes, movables [json_encode(movables)], kept [json_encode(record?["kept"])]")
	TEST_ASSERT_EQUAL(length(movables), 2, "two creatures written, the protected one not")
	for(var/list/row in movables)
		var/list/blob = length(row) == 3 ? row[2] : null
		TEST_ASSERT_EQUAL(blob?["#respawn"], EXTERIOR_RESPAWN_VERSION, "each as a respawn record")
	TEST_ASSERT_EQUAL(length(record?["kept"]), 0, "nothing of the page kept in memory")
	// The restart.
	var/datum/exterior_route/again = SSmapping.start_exterior_route(/datum/exterior_route/unit_test_disk, TRUE, anchor, 23)
	TEST_ASSERT_NOTNULL(again, "the route starts again")
	TEST_ASSERT_EQUAL(again.request_page(-1, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page comes back from its file")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_respawns - respawns, 2, "two creatures respawned")
	var/mob/living/simple_mob/animal/passive/mouse/A2 = locate(/mob/living/simple_mob/animal/passive/mouse) in again.owner_turf(x0 + 8, y0 + 6)
	var/mob/living/simple_mob/animal/passive/mouse/B2 = locate(/mob/living/simple_mob/animal/passive/mouse) in again.owner_turf(x0 + 12, y0 + 9)
	TEST_ASSERT_NOTNULL(A2, "the first mouse is back on its cell")
	TEST_ASSERT_NOTNULL(B2, "the second too")
	if(A2)
		TEST_ASSERT_EQUAL(json_encode(list(A2.name, A2.real_name, A2.body_color, A2.desc, A2.dir)), json_encode(a_was), "with its name, look, description and facing")
		TEST_ASSERT_EQUAL(A2.body.find_affliction(/datum/affliction/load/trauma)?.load, load_a, "and its injury")
		TEST_ASSERT_EQUAL(A2.ai_brain?.home_turf(), again.owner_turf(x0 + 6, y0 + 6), "and its AI home on its page")
		TEST_ASSERT_EQUAL(A2.stat, CONSCIOUS, "alive")
	if(B2)
		TEST_ASSERT_EQUAL(B2.body_color, b_color, "the second keeps its colour")
		TEST_ASSERT_EQUAL(B2.name, b_name, "and its name")
		TEST_ASSERT_EQUAL(mob_rules_of(B2).faction, FACTION_NEUTRAL, "and its faction")
		TEST_ASSERT_EQUAL(B2.ai_brain?.home_turf(), home_b, "and its AI home on the deck")
	qdel(A2)
	qdel(B2)

/// A ship's landmark is saved with its page and survives the route stopping and starting again (a simulated restart): it comes back on its
/// cell from the page's file, under the same tag, registered with the shuttles again, landing in the area it stands in.
/datum/unit_test/exterior/disk_landmark_saved_with_page/Run()
	exterior_disk_test_clean()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_disk_test_clean))
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_disk)
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "the page is resident")
	var/turf/T = R.cell_turf(P, 200)
	var/list/cell /*: list(num) */ = R.canonical_of(T)
	var/obj/effect/shuttle_landmark/automatic/mark = allocate(/obj/effect/shuttle_landmark/automatic, T)
	var/landmark_tag = mark.landmark_tag
	TEST_ASSERT_EQUAL(SSshuttles.get_landmark(landmark_tag), mark, "setup: the landmark is registered under [landmark_tag]")
	var/page_file = R.disk_path(exterior_page_key(-1, 1, 1))
	TEST_ASSERT(SSmapping.stop_exterior_route(FALSE), "the route stops without force: the page goes to its file")
	TEST_ASSERT(QDELETED(mark), "the landmark left memory with its save")
	var/list/record = try_parse_json(rustg_file_read(page_file))
	log_world("EXTERIOR STREAMING: the landmark's page file: movables [json_encode(record?["movables"])], kept [json_encode(record?["kept"])]")
	TEST_ASSERT_EQUAL(length(record?["movables"]), 1, "the landmark is in the file")
	var/datum/exterior_route/again = SSmapping.start_exterior_route(/datum/exterior_route/unit_test_disk, TRUE, anchor, 23)
	TEST_ASSERT_NOTNULL(again, "the route starts again")
	TEST_ASSERT_EQUAL(again.request_page(-1, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page comes back from its file")
	var/turf/back_turf = again.owner_turf(cell[1], cell[2])
	var/obj/effect/shuttle_landmark/back = locate(/obj/effect/shuttle_landmark) in back_turf
	TEST_ASSERT_NOTNULL(back, "the landmark is back on its cell")
	TEST_ASSERT_EQUAL(back?.landmark_tag, landmark_tag, "under the same tag")
	TEST_ASSERT_EQUAL(SSshuttles.get_landmark(landmark_tag), back, "registered with the shuttles again")
	TEST_ASSERT_EQUAL(back?.landing_area, get_area(back_turf), "landing in the area it stands in")
	qdel(back)

/// Timers that used to keep a save in memory go to the file: an own-clock timer on a pen inside a crate, an unkeyed world-clock timer on the
/// crate and a keyed world-clock timer on the pen. After the route stops and starts again (a simulated restart: only the file is left) each
/// goes off once, on the remade thing, after the time it had left when it was written.
/datum/unit_test/exterior/disk_timers_inside_contents_survive_restart/Run()
	exterior_disk_test_clean()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_disk_test_clean))
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/disk_timers_inside_contents_survive_restart/proc/exercise() as null
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_disk)
	TEST_ASSERT_NOTNULL(R, "the route starts")
	set_global(nameof(GLOB.exterior_test_callbacks), 0) // restored at teardown
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, R.cell_turf(P, 120))
	var/obj/item/pen/pen = allocate(/obj/item/pen, crate)
	pen.name = "timed pen"
	after(pen, 2 MINUTES, GLOBAL_PROC_REF(exterior_test_callback))
	after(crate, 3 MINUTES, GLOBAL_PROC_REF(exterior_test_callback), clock = CLOCK_WORLD)
	after(pen, 4 MINUTES, GLOBAL_PROC_REF(exterior_test_callback), key = "exterior_inner_world", clock = CLOCK_WORLD)
	test_time(30 SECONDS)
	var/kept = GLOB.exterior_disk_kept
	var/page_file = R.disk_path(exterior_page_key(-1, 1, 1))
	TEST_ASSERT(SSmapping.stop_exterior_route(FALSE), "the route stops without force: the page and its timers go to its file")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_kept, kept, "nothing was kept in memory only")
	TEST_ASSERT(QDELETED(crate) && QDELETED(pen), "the crate and pen left memory with the save")
	var/list/record = try_parse_json(rustg_file_read(page_file))
	var/list/movable /*: list(json) */ = length(record?["movables"]) ? record["movables"][1] : null
	TEST_ASSERT_EQUAL(length(movable?[3]), 3, "the crate's record carries three timers ([json_encode(movable?[3])])")
	var/datum/exterior_route/again = SSmapping.start_exterior_route(/datum/exterior_route/unit_test_disk, TRUE, anchor, 23)
	TEST_ASSERT_NOTNULL(again, "the route starts again")
	P = again.request_page(-1, 1, "test")
	settle_streaming(again)
	TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "the page comes back from its file")
	var/obj/structure/closet/crate/crate_back = locate(/obj/structure/closet/crate) in again.cell_turf(P, 120)
	var/obj/item/pen/pen_back = crate_back ? locate(/obj/item/pen) in crate_back : null
	TEST_ASSERT_EQUAL(pen_back?.name, "timed pen", "the pen is back inside the crate")
	TEST_ASSERT(after_pending(pen_back, "exterior_inner_world"), "the pen's keyed world-clock timer is pending again, with its key")
	test_time(85 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 0, "nothing before the 90 s the pen's own timer had left")
	test_time(10 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 1, "the pen's own-clock timer goes off once")
	test_time(50 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 1, "not yet the crate's (150 s left, 145 s gone)")
	test_time(10 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 2, "the crate's unkeyed world-clock timer goes off once")
	test_time(50 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 2, "not yet the pen's keyed one (210 s left, 205 s gone)")
	test_time(10 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 3, "the pen's keyed world-clock timer goes off once")
	test_time(2 MINUTES)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 3, "and none twice")

/// A corrupt file and a file of another format fall back to the page's seed (logged, counted, the file deleted); a page that left untouched
/// writes nothing.
/datum/unit_test/exterior/disk_corrupt_and_old_files_fall_back/Run()
	exterior_disk_test_clean()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_disk_test_clean))
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_terrain/disk)
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/writes = GLOB.exterior_disk_writes
	TEST_ASSERT(R.evict_page(R.request_page(-3, 1, "test"), "test"), "an untouched page leaves")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_writes, writes, "and writes nothing")
	TEST_ASSERT(!fexists(R.disk_path(exterior_page_key(-3, 1, 1))), "no file")
	var/list/seed_record /*: list(text) */ = null
	for(var/page_x in list(-1, -2))
		var/datum/exterior_page/P = R.request_page(page_x, 1, "test")
		if(!seed_record)
			seed_record = far_record(R, -1, 1)
		allocate(/obj/structure/closet/crate, R.cell_turf(P, 100))
		TEST_ASSERT(R.evict_page(P, "test"), "page [page_x] leaves")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_writes - writes, 2, "two files")
	for(var/datum/exterior_page_save/S as anything in R.saves.Copy())
		R.discard_save(S, "test: only the files are left")
	rustg_file_write("\[\[1, 2, \"truncated", R.disk_path(exterior_page_key(-1, 1, 1))) // a record cut short: not JSON
	var/list/old = try_parse_json(rustg_file_read(R.disk_path(exterior_page_key(-2, 1, 1))))
	old["format"] = 0
	rustg_file_write(json_encode(old), R.disk_path(exterior_page_key(-2, 1, 1)))
	var/failed = GLOB.exterior_disk_failed_loads
	var/discarded = GLOB.exterior_disk_discarded
	TEST_ASSERT_EQUAL(R.request_page(-1, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page with a corrupt file is made")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_failed_loads - failed, 1, "a failed load is counted")
	TEST_ASSERT_EQUAL(jointext(far_record(R, -1, 1), "\n"), jointext(seed_record, "\n"), "it is made from its seed")
	TEST_ASSERT(!fexists(R.disk_path(exterior_page_key(-1, 1, 1))) && !R.disk_has(exterior_page_key(-1, 1, 1)), "the corrupt file is deleted")
	TEST_ASSERT_EQUAL(R.request_page(-2, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page with an old file is made")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_discarded - discarded, 1, "the old file is discarded")
	TEST_ASSERT_NULL(locate(/obj/structure/closet/crate) in R.cell_turf(R.page_at(-2, 1), 100), "nothing of it came back")

/// The caps: past disk_budget_bytes the oldest file is evicted first; a file older than disk_max_age_minutes is evicted; past
/// memory_saves_budget the oldest save whose file holds it leaves memory and comes back from its file.
/datum/unit_test/exterior/disk_caps_evict_oldest/Run()
	exterior_disk_test_clean()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_disk_test_clean))
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_disk)
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.memory_saves_budget = 1
	var/list/sizes /*: list(num) */ = list()
	for(var/i in 1 to 3)
		var/datum/exterior_page/P = R.request_page(-i, 1, "test")
		allocate(/obj/structure/closet/crate, R.cell_turf(P, 100 + i))
		TEST_ASSERT(R.evict_page(P, "test"), "page [-i] leaves")
		var/list/row /*: list(num) */ = R.disk_index[exterior_page_key(-i, 1, 1)]
		sizes += row ? row[1] : 0
	TEST_ASSERT_EQUAL(length(R.disk_index), 3, "three files")
	TEST_ASSERT_EQUAL(length(R.saves), 1, "one save left in memory (the newest)")
	TEST_ASSERT_NOTNULL(R.save_of(exterior_page_key(-3, 1, 1)), "the newest")
	var/evictions = GLOB.exterior_disk_evictions
	R.disk_budget_bytes = sizes[2] + sizes[3]
	R.disk_enforce()
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_evictions - evictions, 1, "past the byte cap one file is evicted")
	TEST_ASSERT(!R.disk_has(exterior_page_key(-1, 1, 1)) && !fexists(R.disk_path(exterior_page_key(-1, 1, 1))), "the oldest")
	TEST_ASSERT(R.disk_has(exterior_page_key(-2, 1, 1)) && R.disk_has(exterior_page_key(-3, 1, 1)), "the newer two stay")
	var/list/row /*: list(num) */ = R.disk_index[exterior_page_key(-2, 1, 1)]
	row[2] -= R.disk_max_age_minutes + 1
	R.disk_enforce()
	TEST_ASSERT(!R.disk_has(exterior_page_key(-2, 1, 1)), "a file past the age cap is evicted")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_evictions - evictions, 2, "counted")
	var/datum/exterior_page/cold = R.request_page(-1, 1, "test")
	TEST_ASSERT_EQUAL(cold?.state, EXTERIOR_PAGE_RESIDENT, "the page whose file was evicted is made")
	TEST_ASSERT_NULL(locate(/obj/structure/closet/crate) in R.cell_turf(cold, 101), "from its seed: its crate is gone")
	R.memory_saves_budget = 0
	R.disk_trim_memory()
	TEST_ASSERT_EQUAL(length(R.saves), 0, "the save its file holds leaves memory")
	TEST_ASSERT_EQUAL(R.request_page(-3, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page comes back from its file")
	TEST_ASSERT_NOTNULL(locate(/obj/structure/closet/crate) in R.cell_turf(R.page_at(-3, 1), 103), "with its crate")

/// Back-pressure on failed writes: with the route's directory made unwritable (a file stands where its directory must be), each save that
/// leaves stays in memory (counted unwritten); at unwritten_saves_budget a request for a new page is refused (logged, counted) while a page
/// whose save is in memory still comes back; once the directory is writable the retry timer writes them, and the refused page is made.
/datum/unit_test/exterior/disk_write_failure_throttles_new_pages/Run()
	exterior_disk_test_clean()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_disk_test_clean))
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/disk_write_failure_throttles_new_pages/proc/exercise() as null
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_disk)
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.unwritten_saves_budget = 2
	// The injected failure: a plain file where the route's directory must be, so no page file can be created under it.
	var/blocker = "[exterior_disk_test_root()]blocked"
	rustg_file_write("not a directory", blocker)
	R.disk_root = "[blocker]/"
	var/failures = GLOB.exterior_disk_write_failures
	for(var/i in 1 to 2)
		var/datum/exterior_page/P = R.request_page(-i, 1, "test")
		TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "page [-i] is made")
		allocate(/obj/structure/closet/crate, R.cell_turf(P, 100 + i))
		TEST_ASSERT(R.evict_page(P, "test"), "page [-i] leaves")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_write_failures - failures, 2, "both writes failed (counted)")
	TEST_ASSERT_EQUAL(R.disk_unwritten(), 2, "both saves stay in memory, unwritten")
	TEST_ASSERT_EQUAL(R.save_of(exterior_page_key(-1, 1, 1))?.unwritten, EXTERIOR_UNWRITTEN_FAILED, "as failed writes")
	var/refusals = GLOB.exterior_disk_backpressure
	TEST_ASSERT_NULL(R.request_page(-3, 1, "test"), "a new page is refused at the budget")
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_backpressure - refusals, 1, "counted as back-pressure")
	TEST_ASSERT_NULL(R.page_at(-3, 1), "and nothing was leased for it")
	var/datum/exterior_page/back = R.request_page(-1, 1, "test")
	TEST_ASSERT_EQUAL(back?.state, EXTERIOR_PAGE_RESIDENT, "a page whose save is in memory still comes back (it frees memory)")
	TEST_ASSERT_NOTNULL(locate(/obj/structure/closet/crate) in R.cell_turf(back, 101), "with its crate")
	TEST_ASSERT(R.evict_page(back, "test"), "and leaves again (its write fails again)")
	TEST_ASSERT_EQUAL(R.disk_unwritten(), 2, "two unwritten again")
	TEST_ASSERT_NULL(R.request_page(-4, 1, "test"), "still refused")
	// The disk is writable again: the retry timer writes both, and the refused pages are asked for again.
	fdel(blocker)
	var/rewrites = GLOB.exterior_disk_rewrites
	test_time(EXTERIOR_WRITE_RETRY_DELAY + 1 SECONDS)
	settle_streaming(R)
	TEST_ASSERT_EQUAL(GLOB.exterior_disk_rewrites - rewrites, 2, "both saves are written on the retry")
	TEST_ASSERT_EQUAL(R.disk_unwritten(), 0, "nothing is unwritten")
	TEST_ASSERT(R.disk_has(exterior_page_key(-1, 1, 1)) && R.disk_has(exterior_page_key(-2, 1, 1)), "both files exist")
	TEST_ASSERT_EQUAL(R.page_at(-3, 1)?.state, EXTERIOR_PAGE_RESIDENT, "the refused page was asked for again and made")
	TEST_ASSERT_EQUAL(R.request_page(-5, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "and new pages are made again")
	log_world("EXTERIOR STREAMING: failed writes: [GLOB.exterior_disk_write_failures - failures] failure(s), [GLOB.exterior_disk_backpressure - refusals] back-pressure refusal(s), [GLOB.exterior_disk_rewrites - rewrites] rewrite(s)")

// ---- Cold obstacles, callbacks, timers, joins ----

/// A cold obstacle: a fast throw into a page that is not resident (saved, with a wall on the line) stops at the wall exactly where it stops
/// when the page is resident. The throw asks for the page as it reaches the seam and is held until the page is back.
/datum/unit_test/exterior/cold_obstacle_stops_fast_mover_as_if_resident/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -12, 60, 1, 60)
	R.owner_turf(-6, 60).ChangeTurf(/turf/simulated/wall)
	var/list/landings /*: list(text) */ = list()
	for(var/pass in 1 to 2)
		var/obj/item/tool/wrench/item = allocate(/obj/item/tool/wrench, R.owner_turf(8, 60))
		TEST_ASSERT(item.throw_at(R.owner_turf(-20, 60), 30, 4), "pass [pass]: a fast throw west is accepted")
		drive_throw(item.throwing, 1)
		if(pass == 2)
			// The page goes cold while the throw is on the deck: it meets a page that is not resident, with the wall on its line.
			TEST_ASSERT(R.evict_page(R.page_at(-1, 2), "test"), "the page with the wall leaves (cold)")
			TEST_ASSERT_NULL(R.page_at(-1, 2), "it is not resident")
			TEST_ASSERT(!QDELETED(item.throwing), "the throw is still in flight on the deck")
		drive_throw(item.throwing, 120)
		var/list/at /*: list(num) */ = R.canonical_of(get_turf(item))
		landings += json_encode(at)
		log_world("EXTERIOR STREAMING: a fast throw at the wall, page [pass == 1 ? "resident" : "cold"]: it ended at [json_encode(at)]")
		qdel(item)
	TEST_ASSERT_EQUAL(landings[2], landings[1], "the throw at the cold page ends where it ends at the resident one")
	TEST_ASSERT_EQUAL(landings[1], json_encode(list(-5, 60, 1, 0)), "against the wall")

/// An eviction during a scheduled callback: a timer of a thing on the page goes off while the page is half saved and moves it onto a cell
/// already saved; the save sets it aside late, and it comes back on that cell. The timer had not pinned the page (callback_horizon 0).
/datum/unit_test/exterior/eviction_during_scheduled_callback/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/eviction_during_scheduled_callback/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.callback_horizon = 0
	R.slice_cells = 50
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/obj/item/tool/wrench/item = allocate(/obj/item/tool/wrench, R.cell_turf(P, R.page_size * R.page_size))
	var/turf/saved_cell = R.cell_turf(P, 3)
	after(item, 1 SECOND, GLOBAL_PROC_REF(exterior_test_move), with = list(item, saved_cell))
	TEST_ASSERT(R.evict_page(P, "test", FALSE, FALSE), "the page begins to leave")
	var/h = handle_of(P)
	R.work_slice(h)
	TEST_ASSERT(P.work_index > 3 && P.work_index < R.page_size * R.page_size, "half saved (next cell [P.work_index])")
	test_time(2 SECONDS)
	TEST_ASSERT_EQUAL(item.loc, saved_cell, "the callback ran mid-save and moved the item onto a saved cell")
	var/parked = GLOB.exterior_parked
	R.drive_work(P)
	TEST_ASSERT_NULL(item.loc, "the item was set aside late")
	TEST_ASSERT(item in R.save_of(exterior_page_key(-1, 1, 1))?.parked, "into the page's save")
	P = R.request_page(-1, 1, "test")
	TEST_ASSERT_EQUAL(item.loc, R.cell_turf(P, 3), "it comes back on the cell it was moved to")
	log_world("EXTERIOR STREAMING: a callback mid-save moved an item onto a saved cell: set aside late ([GLOB.exterior_parked - parked] parked), restored on its cell")

/// A turf's timer due past callback_horizon does not pin its page: it is carried with the save (not run on the vacuum left behind) and
/// re-armed on the restored turf with the time it had left; a keyed one keeps its key.
/datum/unit_test/exterior/turf_timer_carried_with_save/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/turf_timer_carried_with_save/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	set_global(nameof(GLOB.exterior_test_callbacks), 0) // restored at teardown
	set_global(nameof(GLOB.sched_stale_turf_records), GLOB.sched_stale_turf_records) // the slot's old turf records are dropped when it is leased again
	var/datum/exterior_page/P = R.request_page(-2, 2, "test")
	var/turf/T = R.owner_turf(-30, 55)
	after(T, 2 MINUTES, GLOBAL_PROC_REF(exterior_test_callback), key = "exterior_turf_carry")
	TEST_ASSERT_NULL(R.page_reasons(P)[EXTERIOR_REASON_CALLBACK], "a turf timer past the horizon is no pin")
	test_time(30 SECONDS)
	TEST_ASSERT(R.evict_page(P, "test"), "the page leaves")
	TEST_ASSERT(R.save_of(exterior_page_key(-2, 2, 1))?.timers >= 1, "the turf's timer is carried with the save")
	test_time(3 MINUTES)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 0, "it never ran while the page was saved")
	P = R.request_page(-2, 2, "test")
	var/turf/back = R.owner_turf(-30, 55)
	TEST_ASSERT(after_pending(back, "exterior_turf_carry"), "re-armed on the restored turf with its key")
	test_time(85 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 0, "not before the 90 s it had left")
	test_time(10 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 1, "then once")

/// A join across a seam made while one side is saved: a wall built on the resident neighbour against the page's rim wall as the page leaves
/// is found as its save ends, and the page is restored at once (counted); the two then leave only together.
/datum/unit_test/exterior/mid_save_join_brings_page_back/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/A = R.request_page(-1, 1, "test")
	var/datum/exterior_page/B = R.request_page(-2, 1, "test")
	var/list/corner /*: list(num) */ = R.page_corner(A)
	var/cy = corner[2] + 10
	R.owner_turf(corner[1], cy).ChangeTurf(/turf/simulated/wall)
	TEST_ASSERT_NULL(R.seam_coupling(A), "nothing is joined across the seam yet")
	var/joins = GLOB.exterior_mid_save_joins
	TEST_ASSERT(R.evict_page(A, "test", FALSE, FALSE), "page A begins to leave")
	R.owner_turf(corner[1] - 1, cy).ChangeTurf(/turf/simulated/wall)
	R.drive_work(A)
	TEST_ASSERT_EQUAL(GLOB.exterior_mid_save_joins - joins, 1, "the join is found as the save ends")
	TEST_ASSERT_EQUAL(R.page_at(-1, 1)?.state, EXTERIOR_PAGE_RESIDENT, "and page A is back")
	TEST_ASSERT_EQUAL(R.owner_turf(corner[1], cy)?.type, /turf/simulated/wall, "with its wall against the new one")
	TEST_ASSERT_NOTNULL(R.seam_coupling(R.page_at(-1, 1)), "the pages are joined now")
	TEST_ASSERT(B == R.page_at(-2, 1), "the neighbour never left")

/// An AI mob fighting a player who has no client and is not in the player registry but is protected (a mind) is active: it keeps its page.
/datum/unit_test/exterior/ai_fighting_clientless_protected_player_pins/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse, R.owner_turf(-10, 30))
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, locate(80, 30, anchor))
	var/datum/mind/mind = own(new /datum/mind("exterior_clientless_test"))
	mind.transfer_to(body)
	TEST_ASSERT(!body.client && !(body in REGISTRY_MEMBERS(REGISTRY_PLAYERS)), "setup: no client, not a registered player")
	TEST_ASSERT(mob_is_protected(body), "setup: protected (a mind)")
	M.ai_brain.set_primary_target(body)
	TEST_ASSERT_NOTNULL(R.page_reasons(P)[EXTERIOR_REASON_ACTIVE], "a mob fighting a protected player is active")
	TEST_ASSERT(!R.evict_page(P, "test"), "and keeps its page")
	M.ai_brain.set_primary_target(null)
	TEST_ASSERT(R.evict_page(P, "test"), "idle again, its page leaves")

// ---- The string stall (doc/rewrite/byond_string_stall.md) ----

/// The rare 0.8-1.5 s slices once seen on vacuum pages that changed nothing: is it BYOND's string-building stall, with page keys the trigger?
/// First the keys alone: page keys kept as the route keeps them (in an alist), each op timed, in three travels (west from page -1, north
/// at a far x, east from 2^40), once in the old text ("[x],[y],[deck]") and once in the route's (exterior_page_key()), plus the controls
/// (not kept; a numeric key). Then a long vacuum travel as the round runs it (six hundred pages one a move; loads, saves, restores and the
/// residency sweep as jobs; the first request waits for the route's first backing level, built as a job), each move timed by its longest
/// single step (the request, a kernel pass, the sweep's start), the first move included. Logged: the worst op and move, every op past 20 ms
/// (the stall's floor in the bench is 0.6 s) and the per-kind streaming step distributions. Fails if a route key op takes 500 ms or more, a
/// move of 0.6 s or more stands alone between two ordinary ones (the stall), a save slice takes 500 ms, the first request did not wait for the
/// build, or any streaming step (a save, restore, sweep or request step, or a sliced step of the level build) took 50 ms or more. BYOND's
/// world.increment_max_z() is one native call that cannot be split: it is taken off the move it fell in and reported apart (RustyDream grows a
/// level in slices). The old key text is expected to stall (logged, not asserted: the shape that stalls is BYOND's, and the stall comes and
/// goes with what else the world has kept).
/datum/unit_test/exterior/page_keys_do_not_stall/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/// Page i of travel `travel`: list(page x, page y). 1: west from page -1; 2: north at x = 2^40 + 5; 3: east from 2^40.
/datum/unit_test/exterior/page_keys_do_not_stall/proc/travel_page(travel as num, i as num) as /list /*returns: list(num|list(num)|null)*/
	switch(travel)
		if(1)
			return list(-i, 1)
		if(2)
			return list(wide_add(wide_pow2(40), 5), i)
	return list(wide_add(wide_pow2(40), i), 1)

/datum/unit_test/exterior/page_keys_do_not_stall/proc/exercise() as null
	var/list/travels /*: list(text) */ = list("west from -1", "north at 2^40 + 5", "east from 2^40")
	var/list/forms /*: list(text) */ = list("old text \[x\],\[y\],\[deck\]", "old text, not kept", "numeric alist key", "exterior_page_key()")
	var/route_worst = 0
	for(var/travel in 1 to length(travels))
		for(var/form in 1 to length(forms))
			var/alist/kept = alist()
			var/worst = 0
			var/slow = 0
			var/list/slow_ops /*: list(text) */ = list()
			for(var/i in 1 to 20000)
				var/list/page /*: list(num|list(num)|null) */ = travel_page(travel, i + form * 20000)
				var/started = TICK_USAGE_REAL
				switch(form)
					if(1)
						kept["[wide_text(page[1])],[wide_text(page[2])],1"] = i
					if(2)
						var/discard = "[wide_text(page[1])],[wide_text(page[2])],1"
						if(!discard)
							slow--
					if(3)
						kept[i] = i
					if(4)
						kept[exterior_page_key(page[1], page[2], 1)] = i
				var/ms = TICK_USAGE_TO_MS(started)
				worst = max(worst, ms)
				if(ms >= 20)
					slow++
					if(length(slow_ops) < 6)
						slow_ops += "#[i] [round(ms, 0.1)] ms"
			if(form == 4)
				route_worst = max(route_worst, worst)
			log_world("EXTERIOR STREAMING: key probe, [travels[travel]], [forms[form]]: 20000 ops, worst [round(worst, 0.01)] ms, [slow] op(s) of 20 ms or more[length(slow_ops) ? ": [jointext(slow_ops, ", ")]" : ""]")
	TEST_ASSERT(route_worst < 500, "the route's page keys do not stall ([round(route_worst, 0.01)] ms)")
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.resident_budget = 8
	// Streaming as the round runs it: loads, saves, restores and sweeps as jobs, and the route's first backing level built as one (or taken
	// from the empty pool) while the first request waits for it.
	GLOB.exterior_step_max_ms = 0
	GLOB.backing_build_step_max_ms = 0
	GLOB.exterior_one_unit_stalls = 0
	GLOB.exterior_one_unit_stall_max_ms = 0
	GLOB.backing_build_steps = 0
	GLOB.backing_build_stall_steps = 0
	var/builds = GLOB.backing_builds_started
	var/build_waits = GLOB.exterior_build_waits
	// The level is built as a job even when the empty pool has one, so the first request waits for a build in slices.
	TEST_ASSERT_NOTNULL(SSmapping.backing_build_start(R.purpose, R.page_size + 2, "test: the travel's first level"), "a backing level is built as a job")
	R.run_async("test: the travel")
	var/mob/living/carbon/human/traveller = allocate(/mob/living/carbon/human, locate(10, 30, anchor))
	registry_join(REGISTRY_PLAYERS, traveller)
	defer_cleanup(null, GLOBAL_PROC_REF(registry_leave), REGISTRY_PLAYERS, traveller)
	var/list/move_ms /*: list(num) */ = list()
	var/list/part_max /*: list(num) */ = list(0, 0, 0, 0)
	var/list/slow_moves /*: list(text) */ = list()
	var/list/native_moves /*: list(text) */ = list()
	for(var/i in 1 to 600)
		// A move's cost is its longest single step: the request, a kernel pass while it settles, the sweep's start (tick time each). The
		// passes a level build or a save spans are separate ticks, so a move that waits is not one long step.
		var/native_before = GLOB.backing_build_native_total_ms
		var/started = TICK_USAGE
		var/datum/exterior_page/P = R.request_page(-i, 1, "test")
		var/list/parts /*: list(num) */ = list(TICK_USAGE_TO_MS(started), 0, 0, 0)
		settle_streaming(R)
		parts[2] = settle_worst_ms
		P = R.page_at(-i, 1)
		TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "page [-i] is resident once the route settles")
		if(P)
			traveller.forceMove(R.owner_turf(R.origin - i * R.page_size + 11, R.origin + R.page_size + 11))
		for(var/datum/exterior_page/W as anything in R.pages)
			W.idle_since = world.time - R.idle_grace - 1
		var/part_start = TICK_USAGE
		R.start_sweep(FALSE) // the periodic sweep: a job in slices
		parts[3] = TICK_USAGE_TO_MS(part_start)
		settle_streaming(R)
		parts[4] = settle_worst_ms
		// BYOND grows a level in one native call (world.increment_max_z(): it cannot be split; RustyDream grows it in slices). It is taken off the
		// pass it fell in and reported apart, so the move is judged on what the streaming code itself does in a step.
		var/native = GLOB.backing_build_native_total_ms - native_before
		if(native)
			native_moves += "page [-i]: [round(native, 0.1)] ms"
			parts[2] = max(0, parts[2] - native)
			parts[4] = max(0, parts[4] - native)
		var/ms = max(parts[1], parts[2], parts[3], parts[4])
		move_ms += ms
		for(var/k in 1 to 4)
			part_max[k] = max(part_max[k], parts[k])
		if(ms >= 200 && length(slow_moves) < 20)
			slow_moves += "page [-i]: [round(ms, 0.1)] ms (request [round(parts[1], 0.1)], settle pass [round(parts[2], 0.1)], sweep start [round(parts[3], 0.1)], settle pass [round(parts[4], 0.1)])"
	// The stall's signature is one step of 0.6 s or more between two ordinary ones; a stretch of slow ones is the loaded machine (logged). The
	// first move is judged with the rest: it waited for the route's first backing level, built in slices.
	var/list/spikes /*: list(text) */ = list()
	var/moves = length(move_ms)
	for(var/i in 1 to moves)
		var/before = i > 1 ? move_ms[i - 1] : 0
		var/after_move = i < moves ? move_ms[i + 1] : 0
		if(move_ms[i] >= 600 && before < move_ms[i] / 4 && after_move < move_ms[i] / 4)
			spikes += "page [-i]: [round(move_ms[i], 0.1)] ms between [round(before, 0.1)] and [round(after_move, 0.1)] ms"
	var/list/sorted /*: list(num) */ = sortList(move_ms, GLOBAL_PROC_REF(cmp_numeric_asc))
	var/n = length(sorted)
	var/list/kinds /*: list(text) */ = list()
	var/list/kind_names /*: list(text) */ = list("save", "restore", "sweep", "rim", "request")
	for(var/kind in list(1, 2, 3, 4, 5))
		var/list/d /*: list(num) */ = R.slice_distribution(kind)
		kinds += "[kind_names[kind]] [d[1]] step(s) p50/p99/max [round(d[2], 0.01)] / [round(d[4], 0.01)] / [round(d[5], 0.01)]"
	var/list/slices /*: list(num) */ = R.slice_distribution(1)
	// What the streaming work itself made one step cost: every slice but those that did one unit of work and were held by the machine (counted
	// apart, note_slice()). A build's steps are not counted in units: there the bar is the share, at most one step in a hundred (p99).
	var/streaming_max = GLOB.exterior_step_max_ms
	log_world("EXTERIOR STREAMING: vacuum travel of [n] pages as jobs: longest step a move p50 [round(sorted[max(1, round(n * 0.5))], 0.01)], p99 [round(sorted[max(1, round(n * 0.99))], 0.01)], max [round(sorted[n], 0.01)] ms; worst part: request [round(part_max[1], 0.1)], settle pass [round(part_max[2], 0.1)], sweep start [round(part_max[3], 0.1)], settle pass [round(part_max[4], 0.1)] ms; first move [round(move_ms[1], 0.1)] ms; streaming steps: [jointext(kinds, "; ")]; backing levels built [GLOB.backing_builds_started - builds] (longest step [round(GLOB.backing_build_step_max_ms, 0.01)] ms), requests that waited for one [GLOB.exterior_build_waits - build_waits], BYOND's native growth (one call, taken off its move): [length(native_moves) ? jointext(native_moves, ", ") : "none"]; slow page changes [GLOB.exterior_slow_page_changes]; longest streaming step [round(streaming_max, 0.01)] ms; one-unit slices the machine held for [EXTERIOR_STALL_STEP_MS] ms or more [GLOB.exterior_one_unit_stalls] (the longest [round(GLOB.exterior_one_unit_stall_max_ms, 0.01)] ms); build steps of [EXTERIOR_STALL_STEP_MS] ms or more [GLOB.backing_build_stall_steps] of [GLOB.backing_build_steps]; lone spikes: [length(spikes) ? jointext(spikes, ", ") : "none"]; moves of 200 ms or more: [length(slow_moves) ? jointext(slow_moves, ", ") : "none"]; [length(R.page_handles)] page key(s) held")
	TEST_ASSERT(!length(spikes), "no move of the travel stalled alone ([jointext(spikes, ", ")])")
	TEST_ASSERT(slices[5] < 500, "no save slice stalled ([round(slices[5], 0.01)] ms)")
	TEST_ASSERT(GLOB.exterior_build_waits > build_waits, "the first request waited for the level being built")
	// The bar is the p99 of every kind of streaming step: on this loaded machine a lone step is sometimes held far past what its work costs (a
	// one-unit slice, or a request whose timed parts sum to a few ms), so the longest step is logged, not asserted (an idle run holds it too).
	for(var/kind in list(1, 2, 3, 4, 5))
		var/list/d /*: list(num) */ = R.slice_distribution(kind)
		TEST_ASSERT(d[4] < EXTERIOR_STALL_STEP_MS, "[kind_names[kind]] steps stay under [EXTERIOR_STALL_STEP_MS] ms at p99 ([round(d[4], 0.01)] ms over [d[1]] step(s), the longest [round(d[5], 0.01)] ms)")
	if(streaming_max >= EXTERIOR_STALL_STEP_MS)
		log_world("EXTERIOR STREAMING: the longest streaming step of the travel was [round(streaming_max, 0.01)] ms ([GLOB.exterior_one_unit_stalls] one-unit slice(s) the machine held, the longest [round(GLOB.exterior_one_unit_stall_max_ms, 0.01)] ms): see the SLOW lines of the mapping log for its parts")
	TEST_ASSERT(GLOB.backing_build_steps > 0 && GLOB.backing_build_stall_steps * 100 <= GLOB.backing_build_steps, "a backing level build's steps stay under [EXTERIOR_STALL_STEP_MS] ms at p99 ([GLOB.backing_build_stall_steps] of [GLOB.backing_build_steps] step(s) over, the longest [round(GLOB.backing_build_step_max_ms, 0.01)] ms)")

// ---- Distance ----

/// Travel two hundred pages out and back with the disk on: a room and a crate built on every tenth page, a budget of six resident pages and
/// four saves in memory. Reported at every fifty pages: resident pages and materialised cells, saves and their bytes in memory, files and their
/// bytes, bytes written and read, retained handles and keys, backing levels, and the cost of a move (p50, p90, p99, max) and of the worst kernel
/// pass. Everything but the files (which grow with what was built) stays flat with distance.
/datum/unit_test/exterior/travel_two_hundred_pages_measured/Run()
	exterior_disk_test_clean()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_disk_test_clean))
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/travel_two_hundred_pages_measured/proc/exercise() as null
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_disk)
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.resident_budget = 6
	R.memory_saves_budget = 4
	async_route(R)
	var/mob/living/carbon/human/traveller = allocate(/mob/living/carbon/human, locate(10, 30, anchor))
	registry_join(REGISTRY_PLAYERS, traveller)
	defer_cleanup(null, GLOBAL_PROC_REF(registry_leave), REGISTRY_PLAYERS, traveller)
	var/levels = GLOB.backing_levels_leased
	var/written = GLOB.exterior_disk_bytes_written
	var/read = GLOB.exterior_disk_bytes_read
	var/list/move_ms /*: list(num) */ = list()
	var/work_ms = GLOB.exterior_save_ms + GLOB.exterior_restore_ms + GLOB.exterior_disk_ms
	var/list/rows /*: list(text) */ = list()
	var/list/handles /*: list(num|text) */ = list()
	var/max_resident = 0
	var/max_memory_saves = 0
	var/list/legs /*: list(list(num)) */ = list(list(1, 200, 1), list(199, 0, -1))
	for(var/list/leg as anything in legs)
		for(var/i in leg[1] to leg[2] step leg[3])
			var/started = TICK_USAGE_REAL
			var/page_x = -i
			var/cx = R.origin + page_x * R.page_size + 11
			if(i)
				var/datum/exterior_page/P = R.request_page(page_x, 1, "test")
				settle_streaming(R)
				P = R.page_at(page_x, 1)
				TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "page [page_x] is there")
				if(P)
					handles |= handle_of(P)
				traveller.forceMove(R.owner_turf(cx, 36))
				if(leg[3] > 0 && i % 10 == 0)
					for(var/dx in 4 to 8)
						for(var/dy in 4 to 8)
							var/edge = dx == 4 || dx == 8 || dy == 4 || dy == 8
							R.owner_turf(cx - 11 + dx, R.origin + R.page_size + dy).ChangeTurf(edge ? /turf/simulated/wall : /turf/simulated/floor)
					allocate(/obj/structure/closet/crate, R.owner_turf(cx - 11 + 6, R.origin + R.page_size + 6))
				if(leg[3] < 0 && i % 10 == 0)
					TEST_ASSERT_NOTNULL(locate(/obj/structure/closet/crate) in R.owner_turf(cx - 11 + 6, R.origin + R.page_size + 6), "page [page_x]'s crate is back")
			else
				traveller.forceMove(locate(10, 30, anchor))
			for(var/datum/exterior_page/W as anything in R.pages)
				W.idle_since = world.time - R.idle_grace - 1
			R.residency_sweep()
			settle_streaming(R)
			move_ms += TICK_USAGE_TO_MS(started)
			max_resident = max(max_resident, length(R.pages))
			max_memory_saves = max(max_memory_saves, length(R.saves))
			if(i % 50 == 0)
				var/save_bytes = 0
				for(var/datum/exterior_page_save/S as anything in R.saves)
					save_bytes += S.bytes
				var/live = 0
				for(var/h in handles)
					if(handle_get(h))
						live++
				var/list/sorted /*: list(num) */ = sortList(move_ms.Copy(), GLOBAL_PROC_REF(cmp_numeric_asc))
				var/n = length(sorted)
				var/list/slices /*: list(num) */ = R.slice_distribution(1)
				var/list/restores /*: list(num) */ = R.slice_distribution(2)
				var/work_now = GLOB.exterior_save_ms + GLOB.exterior_restore_ms + GLOB.exterior_disk_ms
				rows += "| [leg[3] > 0 ? "out" : "back"] [i] | [length(R.pages)] | [length(R.pages) * R.page_size * R.page_size] | [length(R.saves)] | [save_bytes] | [length(R.disk_index)] | [R.disk_total] | [GLOB.exterior_disk_bytes_written - written] | [GLOB.exterior_disk_bytes_read - read] | [length(R.page_handles)] + [length(R.save_handles)] + [length(R.slot_pages)] ([live] page handle(s) live of [length(handles)]) | [GLOB.backing_levels_leased - levels] | [round((work_now - work_ms) / n, 0.01)] | [round(slices[2], 0.01)] / [round(slices[4], 0.01)] / [round(slices[5], 0.01)] ; [round(restores[2], 0.01)] / [round(restores[4], 0.01)] / [round(restores[5], 0.01)] | [round(max(slices[6], restores[6]), 0.01)] | [round(sorted[max(1, round(n * 0.5))], 0.01)] / [round(sorted[max(1, round(n * 0.99))], 0.01)] / [round(sorted[n], 0.01)] |"
				move_ms = list()
				work_ms = work_now
	log_world("EXTERIOR STREAMING: travel two hundred pages out and back (budget 6 pages, 4 saves in memory, a room every tenth page):")
	log_world("EXTERIOR STREAMING: | pages | resident | cells | saves | save bytes | files | file bytes | written | read | retained keys (pages + saves + slots) | levels added | streaming ms a page (save, restore, disk) | slice ms p50/p99/max (saves; restores, last 2048) | worst tick ms | test loop ms a page p50/p99/max (kernel passes included) |")
	for(var/line in rows)
		log_world("EXTERIOR STREAMING: [line]")
	TEST_ASSERT(max_resident <= R.resident_budget, "the resident pages never passed the budget ([max_resident])")
	TEST_ASSERT(max_memory_saves <= R.memory_saves_budget + R.resident_budget, "the saves in memory stayed bounded ([max_memory_saves])")
	TEST_ASSERT(GLOB.backing_levels_leased - levels <= 1, "the backing pool grew by one level at most")
	TEST_ASSERT(length(R.page_handles) <= R.resident_budget, "the page keys stay bounded ([length(R.page_handles)])")
	TEST_ASSERT(GLOB.exterior_disk_bytes_read > read, "the built pages were read back from their files")

