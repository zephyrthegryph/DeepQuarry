// Turf handle caches and z-level release (code/engine/time/handles.dm, code/engine/refs/z_release.dm).
//
// The forward cache (position -> key text) is one table per z-level keyed by HANDLE_TURF_XY(x, y): the old single key, x + 512 * (y + 512 * z),
// rounded from z 64 (x 3 and 4 at y 1 both became 16,777,732) and wrapped past x 511 (513,1 met 1,2). These tests drive the key function
// directly at positions past the test map, on levels the test map does not have, and restore the tables they touched. A release is exercised on
// the test map's own level through its handle half (the generation bump and handle_turf_release_level()), never rel_drop_z(), which would clear
// the harness's own views; the generation is put back after.

/// Snapshot of the forward cache's counters, put back by handle_cache_test_restore().
/proc/handle_cache_test_snapshot() as /list /*returns: list(text = num)*/
	return list(
		"levels" = length(GLOB.handle_turf_texts),
		"cached" = GLOB.handle_turf_texts_cached,
		"uncached" = GLOB.handle_turf_key_uncached,
		"max_x" = GLOB.handle_turf_max_x,
		"max_y" = GLOB.handle_turf_max_y,
		"max_z" = GLOB.handle_turf_max_z
	)

/// Drops the fake levels' tables a test made (levels past the snapshot's count) and puts the counters back.
/proc/handle_cache_test_restore(list/snapshot /*: list(text = num) */) as null
	var/list/levels = GLOB.handle_turf_texts
	if(length(levels) > snapshot["levels"])
		levels.len = snapshot["levels"]
	GLOB.handle_turf_texts_cached = snapshot["cached"]
	GLOB.handle_turf_key_uncached = snapshot["uncached"]
	GLOB.handle_turf_max_x = snapshot["max_x"]
	GLOB.handle_turf_max_y = snapshot["max_y"]
	GLOB.handle_turf_max_z = snapshot["max_z"]

/// The z 63/64 boundary: neighbouring positions on z 63 and z 64 get their own key texts, cached exactly under their own level.
/datum/unit_test/handle_turf_key_z_boundary/Run()
	var/list/snapshot = handle_cache_test_snapshot()
	var/fake_low = max(world.maxz + 1, 63) // levels the test map does not have: their tables are dropped after
	var/fake_high = fake_low + 1
	var/a_low = handle_turf_key_at(3, 1, fake_low)
	var/b_low = handle_turf_key_at(4, 1, fake_low)
	var/a_high = handle_turf_key_at(3, 1, fake_high)
	var/b_high = handle_turf_key_at(4, 1, fake_high)
	var/cached_after_four = GLOB.handle_turf_texts_cached
	var/a_high_again = handle_turf_key_at(3, 1, fake_high)
	var/cached_after_repeat = GLOB.handle_turf_texts_cached
	var/alist/high_table = GLOB.handle_turf_texts[fake_high]
	var/filed_a = high_table?[HANDLE_TURF_XY(3, 1)]
	var/filed_b = high_table?[HANDLE_TURF_XY(4, 1)]
	var/max_z = GLOB.handle_turf_max_z
	handle_cache_test_restore(snapshot)
	TEST_ASSERT(fake_high >= 64, "the boundary test reaches z 64 ([fake_high])")
	TEST_ASSERT(HANDLE_TURF_XY(3, 1) != HANDLE_TURF_XY(4, 1), "x 3 and 4 at y 1 have distinct cache keys")
	TEST_ASSERT_EQUAL(a_high, "[(3 * 31 + 1 * 7 + fake_high) % 997]t3:1:[fake_high]", "x 3 on z [fake_high] keys its own position")
	TEST_ASSERT_EQUAL(b_high, "[(4 * 31 + 1 * 7 + fake_high) % 997]t4:1:[fake_high]", "x 4 on z [fake_high] keys its own position")
	TEST_ASSERT(a_low != b_low && a_low != a_high && b_low != b_high, "no two of the four positions share a key text")
	TEST_ASSERT_EQUAL(filed_a, a_high, "the text is filed under its own level and position")
	TEST_ASSERT_EQUAL(filed_b, b_high, "the neighbour is filed beside it, not over it")
	TEST_ASSERT_EQUAL(a_high_again, a_high, "a second ask reads the same text")
	TEST_ASSERT_EQUAL(cached_after_repeat, cached_after_four, "a second ask is a cache hit (nothing new cached)")
	TEST_ASSERT(max_z >= fake_high, "the cache's range counter saw z [fake_high] ([max_z])")

/// The x/y 511/512 boundary and the span's edge: positions the 512 packing wrapped together get their own texts; past HANDLE_TURF_XY_SPAN the
/// text is still exact, made each time and counted, never filed.
/datum/unit_test/handle_turf_key_xy_boundary/Run()
	var/list/snapshot = handle_cache_test_snapshot()
	var/z = max(world.maxz + 1, 2)
	var/t511 = handle_turf_key_at(511, 1, z)
	var/t512 = handle_turf_key_at(512, 1, z)
	var/t513 = handle_turf_key_at(513, 1, z)
	var/t1_2 = handle_turf_key_at(1, 2, z)
	var/ty512 = handle_turf_key_at(1, 512, z)
	var/edge = handle_turf_key_at(HANDLE_TURF_XY_SPAN - 1, HANDLE_TURF_XY_SPAN - 1, z)
	var/alist/table = GLOB.handle_turf_texts[z]
	var/edge_filed = table?[HANDLE_TURF_XY(HANDLE_TURF_XY_SPAN - 1, HANDLE_TURF_XY_SPAN - 1)]
	var/uncached_before = GLOB.handle_turf_key_uncached
	var/cached_before = GLOB.handle_turf_texts_cached
	var/past = handle_turf_key_at(HANDLE_TURF_XY_SPAN, 1, z)
	var/past_again = handle_turf_key_at(HANDLE_TURF_XY_SPAN, 1, z)
	var/uncached_after = GLOB.handle_turf_key_uncached
	var/cached_after = GLOB.handle_turf_texts_cached
	var/past_filed = table?[HANDLE_TURF_XY(HANDLE_TURF_XY_SPAN, 1)]
	handle_cache_test_restore(snapshot)
	TEST_ASSERT(findtext(t511, "t511:1:[z]") && findtext(t512, "t512:1:[z]") && findtext(t513, "t513:1:[z]"), "x 511, 512 and 513 key their own positions ([t511], [t512], [t513])")
	TEST_ASSERT(findtext(t1_2, "t1:2:[z]") && t1_2 != t513, "x 513 y 1 and x 1 y 2 (one packed number under the old key) differ ([t513], [t1_2])")
	TEST_ASSERT(findtext(ty512, "t1:512:[z]"), "y 512 keys its own position ([ty512])")
	TEST_ASSERT(HANDLE_TURF_XY(HANDLE_TURF_XY_SPAN - 1, HANDLE_TURF_XY_SPAN - 1) < 16777216, "the largest cached key is exact in a 32-bit float")
	TEST_ASSERT_EQUAL(edge_filed, edge, "the span's last position is cached")
	TEST_ASSERT(findtext(past, "t[HANDLE_TURF_XY_SPAN]:1:[z]") && past_again == past, "past the span the text is still exact ([past])")
	TEST_ASSERT_EQUAL(uncached_after - uncached_before, 2, "each ask past the span is counted as uncached")
	TEST_ASSERT_EQUAL(cached_after, cached_before, "and nothing past the span is cached")
	TEST_ASSERT_NULL(past_filed, "past the span nothing is filed under a key another position could share")

/// A turf handle taken before its level's release never resolves after it, on the cached path or the parsed one; the handle taken after the
/// release names the turf. A release of a z outside the world is refused and changes nothing. Slot churn is counted.
/datum/unit_test/handle_turf_stale_after_release/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/z = T.z
	var/h = handle_of(T)
	var/resolved_before = handle_get(h) == T
	var/cached_before = !isnull(GLOB.handle_turf_pos[h])
	var/list/level_keys = z <= length(GLOB.handle_turf_pos_keys) ? GLOB.handle_turf_pos_keys[z] : null
	var/indexed_before = !isnull(level_keys) && (h in level_keys)
	// The release, handle half: the generation moves on, then the level's cached positions go.
	relation_z_generation_bump(z)
	var/stale_cached = handle_get(h) // the cached position is still filed: the generation check refuses it
	var/live_before_drop = GLOB.handle_turf_pos_live
	var/dropped = handle_turf_release_level(z)
	var/live_after_drop = GLOB.handle_turf_pos_live
	var/still_cached = !isnull(GLOB.handle_turf_pos[h])
	var/stale_parsed = handle_get(h) // parsed now: the generation check refuses it again, and nothing re-caches it
	var/recached = !isnull(GLOB.handle_turf_pos[h])
	var/h2 = handle_of(T)
	var/fresh = handle_get(h2)
	GLOB.z_generations[z]-- // the test map's level was not really released
	var/resolved_after_restore = handle_get(h) == T
	// A z outside the world: refused, counted, no generation made for it.
	var/refused_before = set_global("z_release_refused", GLOB.z_release_refused) // the counter is put back at teardown
	var/gens_before = length(GLOB.z_generations)
	var/out_of_world = relation_drop_z(world.maxz + 1)
	var/refused_after = GLOB.z_release_refused
	var/gens_after = length(GLOB.z_generations)
	// Slot churn: taking a new datum's slot is counted as made or reused.
	var/taken_before = slot_made_total + slot_reused_total
	var/datum/slot_probe/probe = new
	slot_of(probe)
	var/taken_after = slot_made_total + slot_reused_total
	qdel(probe)
	TEST_ASSERT(resolved_before, "a turf handle resolves on a live level")
	TEST_ASSERT(cached_before && indexed_before, "its position is cached and indexed under its level")
	TEST_ASSERT_NULL(stale_cached, "after the release the old handle does not resolve from its cached position")
	TEST_ASSERT(dropped >= 1 && !still_cached, "the release dropped the level's cached positions ([dropped])")
	TEST_ASSERT_EQUAL(live_before_drop - live_after_drop, dropped, "the live count follows the drop")
	TEST_ASSERT_NULL(stale_parsed, "the old handle does not resolve when parsed either")
	TEST_ASSERT(!recached, "a released level's plain handle is never cached again")
	TEST_ASSERT(h2 != h && findtext(h2, "#"), "a handle taken after the release carries the generation ([h2])")
	TEST_ASSERT_EQUAL(fresh, T, "and names the level's turf now")
	TEST_ASSERT(resolved_after_restore, "with the generation put back the old handle resolves again")
	TEST_ASSERT_EQUAL(out_of_world, 0, "a release of a z outside the world clears nothing")
	TEST_ASSERT_EQUAL(refused_after - refused_before, 1, "and is counted as refused")
	TEST_ASSERT_EQUAL(gens_after, gens_before, "and makes no generation for it")
	TEST_ASSERT_EQUAL(taken_after - taken_before, 1, "taking a slot is counted")

/// The indexed release drops exactly the cached handles the old full-level walk dropped: every turf of the level whose key text is cached and
/// whose handle position is cached. (Any other indexed handle is a non-canonical text of a turf on the same level, which the walk leaked.)
/datum/unit_test/handle_turf_release_indexed/Run()
	var/turf/bottom_left = run_loc_floor_bottom_left
	var/turf/top_right = run_loc_floor_top_right
	var/z = bottom_left.z
	var/list/taken = list()
	for(var/turf/T as anything in block(bottom_left, top_right))
		var/h = handle_of(T)
		if(handle_get(h) == T)
			taken += h
	// The old walk: every turf of the level, its key text from the forward cache, dropped when its position was cached.
	var/list/expected = list()
	var/alist/texts = z <= length(GLOB.handle_turf_texts) ? GLOB.handle_turf_texts[z] : null
	for(var/turf/T as anything in block(locate(1, 1, z), locate(world.maxx, world.maxy, z)))
		var/key = texts?[HANDLE_TURF_XY(T.x, T.y)]
		if(key && !isnull(GLOB.handle_turf_pos[key]))
			expected += key
	var/list/level_keys = z <= length(GLOB.handle_turf_pos_keys) ? GLOB.handle_turf_pos_keys[z] : null
	var/list/indexed = level_keys ? level_keys.Copy() : list()
	var/list/missing = expected - indexed
	var/list/foreign = list()
	for(var/key in indexed - expected)
		var/turf/other = handle_turf_locate(key)
		if(!isturf(other) || other.z != z)
			foreign += key
	var/live_before = GLOB.handle_turf_pos_live
	var/dropped = handle_turf_release_level(z) // no generation bump: the handles stay valid and are cached again on their next read
	var/live_after = GLOB.handle_turf_pos_live
	var/list/left = list()
	for(var/key in indexed)
		if(!isnull(GLOB.handle_turf_pos[key]))
			left += key
	var/resolve_again = TRUE
	for(var/h in taken)
		if(!handle_get(h))
			resolve_again = FALSE
	TEST_ASSERT(length(taken) >= 1, "the test block's turf handles resolve")
	TEST_ASSERT(length(expected) >= length(taken), "the old walk finds every handle taken ([length(expected)] of [length(taken)])")
	TEST_ASSERT(!length(missing), "the index holds every handle the old walk dropped: missing [json_encode(missing)]")
	TEST_ASSERT(!length(foreign), "the index holds nothing of another level: [json_encode(foreign)]")
	TEST_ASSERT_EQUAL(dropped, length(indexed), "the release visits exactly the indexed handles")
	TEST_ASSERT_EQUAL(live_before - live_after, dropped, "the live count follows the drop")
	TEST_ASSERT(!length(left), "every indexed handle's position is dropped: [json_encode(left)]")
	TEST_ASSERT(resolve_again, "with no generation change the handles still resolve")
