// Gameplay near a page seam (doc/rewrite/proposals/continuous_space.md step 4, the content census): messages and speech, reach requirements,
// area effects (foam), AI sight and steps, the AI flow field, and turrets and cameras see across a seam of the continuous exterior as across
// ordinary floor, and the seam-aware helpers are the builtins exactly when no route is live. A route on an empty pooled level as its deck,
// pages of 23 cells (begin_route() in exterior_route_tests.dm); canonical x 2 is the deck's west column, x 1 and less the page west of it.

/// A dense, opaque block: stops sight, speech and foam on its cell (the "wall" of these scenes; it leaves the level's turfs alone).
/obj/structure/fixture_seam_barrier
	name = "seam test barrier"
	opacity = TRUE
	density = TRUE
	anchored = TRUE

/// A body that notes each spoken line delivered to it (hear_say() is reached before a clientless mob drops the line).
/mob/living/carbon/human/fixture_seam_ear
	var/list/heard_lines //: list(text)

/mob/living/carbon/human/fixture_seam_ear/hear_say(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb = "says" as text, italics = 0 as num, mob/speaker = null, sound/speech_sound, sound_vol as num)
	LAZYADD(heard_lines, multilingual_to_message(message_pieces))
	return ..()

/// TRUE when a chat line shown to `M` in this test holds `text`.
/datum/unit_test/proc/seam_chat_has(mob/M, text as text) as num
	for(var/line in test_chat_of(M))
		if(findtext(line, text))
			return TRUE
	return FALSE

/// TRUE when `M` heard a spoken line holding `text`.
/datum/unit_test/proc/seam_heard(mob/living/carbon/human/fixture_seam_ear/M, text as text) as num
	for(var/line in M.heard_lines)
		if(findtext(line, text))
			return TRUE
	return FALSE

/// Turns the canonical cells x1..x2 of row y into plain floor (air to speak in, ground to walk on); returns the turfs' former types to restore.
/datum/unit_test/exterior/proc/seam_floor_row(datum/exterior_route/R, x1 as num, x2 as num, y as num) as /list /*returns: list(/turf = path)*/
	. = list()
	for(var/cx in x1 to x2)
		var/turf/T = R.owner_turf(cx, y)
		TEST_ASSERT_NOTNULL(T, "canonical [cx],[y] is resident")
		var/was = T.type
		T = T.ChangeTurf(/turf/simulated/floor)
		.[T] = was

/// Puts back what seam_floor_row() changed.
/datum/unit_test/exterior/proc/seam_unfloor(list/floors /*: list(/turf = path) */) as null
	for(var/turf/T as anything in floors)
		T.ChangeTurf(floors[T])

// ---- 1. Messages and speech ----

/// A visible message and a spoken line from the deck reach a body on the page past the seam, and not one behind a barrier there: the recipients
/// come from the seam-aware view (dview(), exterior_viewers()) and the speech range from the canonical distance.
/datum/unit_test/exterior/seam_message_and_speech/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -8, 22, 10, 36)
	var/list/floors /*: list(/turf = path) */ = seam_floor_row(R, 3, 3, 30)
	var/mob/living/carbon/human/speaker = allocate(/mob/living/carbon/human, R.owner_turf(3, 30))
	var/mob/living/carbon/human/fixture_seam_ear/open_ear = allocate(/mob/living/carbon/human/fixture_seam_ear, R.owner_turf(-1, 30))
	var/mob/living/carbon/human/fixture_seam_ear/walled_ear = allocate(/mob/living/carbon/human/fixture_seam_ear, R.owner_turf(-1, 27))
	for(var/cy in 25 to 29)
		allocate(/obj/structure/fixture_seam_barrier, R.owner_turf(0, cy))
	TEST_ASSERT(open_ear.z != speaker.z, "the listener stands on the page, another level")
	TEST_ASSERT(open_ear in exterior_viewers(world.view, speaker), "exterior_viewers() names the body past the seam")
	TEST_ASSERT(!(walled_ear in exterior_viewers(world.view, speaker)), "and not the one behind the barrier")
	TEST_ASSERT(!(walled_ear in viewers(world.view, speaker)) && !(open_ear in viewers(world.view, speaker)), "the builtin sees nothing past the seam")
	test_chat_clear()
	speaker.visible_message("seam wave from the deck")
	TEST_ASSERT(seam_chat_has(open_ear, "seam wave from the deck"), "the visible message reaches the body past the seam")
	TEST_ASSERT(!seam_chat_has(walled_ear, "seam wave from the deck"), "and not the one behind the barrier")
	// Air to speak in on the speaker's cell (a floor next to vacuum may start thin): speech range is contact only below SOUND_MINIMUM_PRESSURE.
	var/turf/speaker_turf = get_turf(speaker)
	var/datum/gas_mixture/air = speaker_turf.return_air()
	if(air && air.return_pressure() < ONE_ATMOSPHERE * 0.5)
		air.adjust_gas(GAS_O2, MOLES_O2STANDARD)
		air.adjust_gas(GAS_N2, MOLES_N2STANDARD)
	var/pressure = air ? air.return_pressure() : 0
	log_world("EXTERIOR SPEECH: speaker cell pressure [pressure] kPa")
	TEST_ASSERT(pressure >= SOUND_MINIMUM_PRESSURE, "the speaker's cell carries sound ([pressure] kPa)")
	speaker.say("seam hello across")
	log_world("EXTERIOR SPEECH: open ear heard [json_encode(open_ear.heard_lines)], walled ear [json_encode(walled_ear.heard_lines)], speaker shown [json_encode(test_chat_of(speaker))]")
	TEST_ASSERT(seam_heard(open_ear, "seam hello across"), "the spoken line reaches the body past the seam")
	TEST_ASSERT(!seam_heard(walled_ear, "seam hello across"), "and not the one behind the barrier")
	test_chat_clear()
	qdel(speaker)
	seam_unfloor(floors)

/// No live route: the seam-aware recipient and area helpers return exactly the builtins' lists, in the same order.
/datum/unit_test/exterior_seam_helpers_off_route

/datum/unit_test/exterior_seam_helpers_off_route/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	var/turf/T = locate(run_loc_floor_bottom_left.x + 2, run_loc_floor_bottom_left.y + 2, run_loc_floor_bottom_left.z)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	allocate(/mob/living/carbon/human, locate(T.x + 1, T.y + 1, T.z))
	allocate(/obj/item/pen, locate(T.x + 2, T.y, T.z))
	TEST_ASSERT(seam_same(exterior_viewers(world.view, H), viewers(world.view, H)), "exterior_viewers() is viewers()")
	TEST_ASSERT(seam_same(exterior_hearers(world.view, H), hearers(world.view, H)), "exterior_hearers() is hearers()")
	TEST_ASSERT(seam_same(exterior_seen(3, H), view(3, H)), "exterior_seen() is view()")
	TEST_ASSERT(seam_same(exterior_range(2, T), range(2, T)), "exterior_range() is range()")
	TEST_ASSERT(seam_same(exterior_orange(2, T), orange(2, T)), "exterior_orange() is orange()")
	TEST_ASSERT(seam_same(mob_chunks_around_seams(T, world.view), mob_chunks_around(T, world.view)), "mob_chunks_around_seams() is mob_chunks_around()")
	TEST_ASSERT(seam_same(circlerangeturfs(T, 3), seam_circle(T, 3)), "circlerangeturfs() keeps its planar shape")

/// Two lists hold the same entries in the same order.
/datum/unit_test/exterior_seam_helpers_off_route/proc/seam_same(list/a, list/b) as num
	if(length(a) != length(b))
		TEST_FAIL("lengths differ: [length(a)] and [length(b)]")
		return FALSE
	for(var/i in 1 to length(a))
		if(a[i] != b[i])
			TEST_FAIL("entry [i] differs: [a[i]] and [b[i]]")
			return FALSE
	return TRUE

/// The planar circle circlerangeturfs() gave before the seam change: range() culled by the euclidean distance.
/datum/unit_test/exterior_seam_helpers_off_route/proc/seam_circle(turf/center, radius as num) as /list /*returns: list(/turf)*/
	. = list()
	var/rsq = radius * (radius + 0.5)
	for(var/turf/T in range(radius, center))
		var/dx = T.x - center.x
		var/dy = T.y - center.y
		if(dx * dx + dy * dy <= rsq)
			. += T

// ---- 2. Reach ----

/// A hand reaches the neighbour past the seam through the op reach gate (REACH_ADJACENT and REACH_RANGE(1)) and in_range(), and is refused two
/// cells away; reach_distance() counts canonical cells.
/datum/unit_test/exterior/seam_reach_requirement/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -6, 26, 6, 34)
	var/mob/living/carbon/human/actor = allocate(/mob/living/carbon/human, R.owner_turf(2, 30))
	var/obj/item/pen/near = allocate(/obj/item/pen, R.owner_turf(1, 30))
	var/obj/item/pen/far = allocate(/obj/item/pen, R.owner_turf(0, 30))
	var/obj/item/pen/diagonal = allocate(/obj/item/pen, R.owner_turf(1, 31))
	TEST_ASSERT(near.z != actor.z, "the neighbour stands on the page")
	TEST_ASSERT_EQUAL(reach_distance(actor, near), 1, "one canonical cell")
	TEST_ASSERT_EQUAL(reach_distance(actor, far), 2, "two canonical cells")
	TEST_ASSERT_NULL(reach_gate_answer(actor, near, null, REACH_ADJACENT, 0, AUTH_PHYSICAL, null, null), "REACH_ADJACENT admits the neighbour past the seam")
	TEST_ASSERT_NULL(reach_gate_answer(actor, diagonal, null, REACH_ADJACENT, 0, AUTH_PHYSICAL, null, null), "and the diagonal one")
	TEST_ASSERT_EQUAL(reach_gate_answer(actor, far, null, REACH_ADJACENT, 0, AUTH_PHYSICAL, null, null), /datum/msg/op/too_far, "and refuses two cells away")
	TEST_ASSERT_NULL(reach_gate_answer(actor, near, null, REACH_RANGE(1), 0, AUTH_PHYSICAL, null, null), "REACH_RANGE(1) admits the neighbour")
	TEST_ASSERT_EQUAL(reach_gate_answer(actor, far, null, REACH_RANGE(1), 0, AUTH_PHYSICAL, null, null), /datum/msg/op/too_far, "and refuses two cells away")
	TEST_ASSERT(in_range(near, actor), "in_range() holds across the seam")
	TEST_ASSERT(!in_range(far, actor), "and not two cells away")
	TEST_ASSERT_EQUAL(exterior_dist(actor, far), 2, "exterior_dist() is the canonical distance")
	TEST_ASSERT(get_dist(actor, far) != 2, "where get_dist() names the backing layout")

/// No live route: reach_distance() and in_range() answer as get_dist() does, and another level is out of reach.
/datum/unit_test/exterior_seam_reach_off_route

/datum/unit_test/exterior_seam_reach_off_route/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/actor = allocate(/mob/living/carbon/human, T)
	for(var/d in 0 to 3)
		var/obj/item/pen/P = allocate(/obj/item/pen, locate(T.x + d, T.y + (d % 2), T.z))
		TEST_ASSERT_EQUAL(reach_distance(actor, P), get_dist(actor, P), "reach_distance() is get_dist() at [d]")
		TEST_ASSERT_EQUAL(exterior_dist(actor, P), get_dist(actor, P), "exterior_dist() is get_dist() at [d]")
		TEST_ASSERT_EQUAL(!!in_range(P, actor), get_dist(actor, P) <= 1, "in_range() is get_dist() <= 1 at [d]")
	var/turf/other = locate(T.x, T.y, T.z == 1 ? 2 : 1)
	var/obj/item/pen/away = allocate(/obj/item/pen, other)
	TEST_ASSERT_NULL(reach_distance(actor, away), "another level is out of reach")

// ---- 3. Area effects (foam) ----

/// Foam spreading beside a seam covers the cells it covers mid-page, under the translation, a barrier on either side of the seam stopping it the
/// same way: each scene grows a foam of 3 from origin u 0 one step at a time in creation order and records the cells u -4..4, v -4..4.
/datum/unit_test/exterior/seam_foam_matches_mid_page/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/seam_foam_matches_mid_page/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/list/records /*: list(list(text)) */ = list()
	for(var/list/at /*: list(num) */ as anything in seam_placements())
		records += list(foam_scene(R, at[1], at[2]))
	var/list/inside /*: list(text) */ = records[1]
	log_world("EXTERIOR FOAM: mid-page record: [jointext(inside, " | ")]")
	TEST_ASSERT(records_match(inside, records[2], "foam across the deck's edge"), "foam across the deck's edge matches mid-page")
	TEST_ASSERT(records_match(inside, records[3], "foam across two pages"), "foam across two pages matches mid-page")

/// One foam scene: open, then a barrier at u 1 (past the deck's edge in the edge placement) and at u 2.
/datum/unit_test/exterior/seam_foam_matches_mid_page/proc/foam_scene(datum/exterior_route/R, ox as num, oy as num) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	lease_box(R, ox - 6, oy - 6, ox + 6, oy + 6)
	record += foam_grow(R, ox, oy, null, "open")
	for(var/u in list(1, 2))
		record += foam_grow(R, ox, oy, west_cell(R, ox, oy, u, 0), "barrier at [u]")

/// Grows one foam from origin (u 0) with a barrier at `block` (or none) and returns the covered cells as a text row; removes all it made.
/datum/unit_test/exterior/seam_foam_matches_mid_page/proc/foam_grow(datum/exterior_route/R, ox as num, oy as num, turf/block, what as text) as text
	var/obj/structure/fixture_seam_barrier/B = block ? allocate(/obj/structure/fixture_seam_barrier, block) : null
	var/obj/effect/effect/foam/first = new(west_cell(R, ox, oy, 0, 0), 0)
	first.amount = 3
	var/list/foams /*: list(/obj/effect/effect/foam) */ = list(first)
	var/head = 1
	while(head <= length(foams))
		var/obj/effect/effect/foam/F = foams[head++]
		F.foam_step()
		for(var/dir in GLOB.cardinal)
			var/turf/next = exterior_get_step(F, dir)
			var/obj/effect/effect/foam/N = next ? locate_on(next, /obj/effect/effect/foam) : null
			if(N && !(N in foams))
				foams += N
	var/list/cells /*: list(text) */ = list()
	for(var/v in -4 to 4)
		for(var/u in -4 to 4)
			var/turf/T = west_cell(R, ox, oy, u, v)
			if(T && locate_on(T, /obj/effect/effect/foam))
				cells += "[u],[v]"
	for(var/obj/effect/effect/foam/F as anything in foams)
		qdel(F)
	if(B)
		qdel(B)
	return "[what]: [length(foams)] foam: [jointext(cells, " ")]"

// ---- 4. AI ----

/// A hostile simple mob on the page sees a body on the deck past the seam (the pack's perception, traced as a seam sighting), its pack's flow
/// field reaches across the seam on the canonical grid, and it walks across the seam to the body. And the reverse: a mob on the deck walks to
/// a body on the page.
/datum/unit_test/exterior/seam_ai_acquires_and_reaches/Run()
	set_global(nameof(GLOB.ai_seam_sightings), GLOB.ai_seam_sightings)
	set_global(nameof(GLOB.ai_pack_perception_count), GLOB.ai_pack_perception_count)
	set_global(nameof(GLOB.ai_pack_los_checks), GLOB.ai_pack_los_checks)
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -10, 34, 12, 46)
	var/list/floors /*: list(/turf = path) */ = seam_floor_row(R, -4, 6, 40)
	// Page to deck.
	var/mob/living/simple_mob/S = allocate(/mob/living/simple_mob/combat_ai_tactics_subject, R.owner_turf(-2, 40))
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, R.owner_turf(4, 40))
	var/datum/ai_brain/B = S.ai_brain
	TEST_ASSERT(S.z != H.z, "the mob is on the page and the body on the deck")
	var/sightings = GLOB.ai_seam_sightings
	B.pack.perceive(TRUE)
	TEST_ASSERT(H in B.model.visible_hostiles, "the mob sees the body past the seam")
	TEST_ASSERT(GLOB.ai_seam_sightings > sightings, "as a seam sighting")
	// The flow field runs on the canonical grid: the mob's cell is 6 steps from the body's, and no seam cell is in it.
	var/list/field /*: list(/turf = num) */ = B.pack.flow_field_for(get_turf(H))
	TEST_ASSERT_EQUAL(field[get_turf(S)], 6, "the field counts canonical steps across the seam")
	TEST_ASSERT_NULL(field[locate(1, 40, anchor)], "the deck's seam cell is no place in the field")
	var/turf/next = B.pack.flow_step(B, get_turf(H))
	TEST_ASSERT_NOTNULL(next, "the field has a step for the mob")
	TEST_ASSERT_EQUAL(exterior_dist(next, H), 5, "one step nearer")
	TEST_ASSERT(seam_walk(B, S, H), "the mob walks across the seam to the body")
	TEST_ASSERT_EQUAL(S.z, anchor, "onto the deck")
	qdel(S)
	qdel(H)
	// Deck to page.
	var/mob/living/simple_mob/S2 = allocate(/mob/living/simple_mob/combat_ai_tactics_subject, R.owner_turf(4, 40))
	var/mob/living/carbon/human/H2 = allocate(/mob/living/carbon/human, R.owner_turf(-2, 40))
	var/datum/ai_brain/B2 = S2.ai_brain
	B2.traced = TRUE
	var/datum/mob_chunk/far_chunk = mob_chunk(MOB_CHUNK_NUMERIC_KEY(H2.z, MOB_CHUNK_COORD(H2.x), MOB_CHUNK_COORD(H2.y)))
	log_world("EXTERIOR AI SIGHT: deck mob vision [B2.vision_range], [exterior_dist(S2, H2)] cell(s) apart, seen [!!(H2 in exterior_seen(B2.vision_range, S2))], body's chunk covered [!!(far_chunk in mob_chunks_around_seams(get_turf(S2), B2.vision_range))], hostile [B2.disposition_to(H2) <= DISPOSITION_HOSTILE]")
	B2.pack.perceive(TRUE)
	TEST_ASSERT(H2 in B2.model.visible_hostiles, "the mob on the deck sees the body on the page")
	TEST_ASSERT(seam_walk(B2, S2, H2), "and walks across the seam to it")
	TEST_ASSERT(S2.z != anchor, "onto the page")
	qdel(S2)
	qdel(H2)
	seam_unfloor(floors)

/// Steps `B` (the brain of `walker`) toward `target` until it stands next to it (at most 40 tries, waiting a tick while a path request is out); TRUE when it got there. Each step is logged, and the brain traced.
/datum/unit_test/exterior/seam_ai_acquires_and_reaches/proc/seam_walk(datum/ai_brain/B, mob/living/walker, mob/target) as num
	B.traced = TRUE
	for(var/i in 1 to 40)
		if(exterior_dist(walker, target) <= 1)
			return TRUE
		var/turf/was = get_turf(walker)
		var/moved = B.smart_step_toward(target, 1)
		var/turf/now = get_turf(walker)
		log_world("EXTERIOR AI WALK: step [i]: z[was.z] [was.x],[was.y] -> z[now.z] [now.x],[now.y], returned [moved], [exterior_dist(walker, target)] cell(s) left, failed steps [B.failed_steps], path pending [B.path_pending]")
		// Once on the target's level the brain asks the path system (a request answered a few ticks later, combat_ai_path_is_a_request).
		if(!moved && B.path_pending)
			wait_ticks(1)
	return exterior_dist(walker, target) <= 1

/// The pack flow field's build cost with no live route (the planar walk the seam change leaves as it was): the least mean ms over 5 batches of
/// 20 builds on the open test floor, reported for the before/after comparison. And the field equals a plain breadth-first walk.
/datum/unit_test/exterior_flow_field_cost_off_route

/datum/unit_test/exterior_flow_field_cost_off_route/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	var/mob/living/simple_mob/S = allocate(/mob/living/simple_mob/combat_ai_tactics_subject, ai_floor(0))
	var/datum/ai_pack/P = S.ai_brain.pack
	var/turf/goal = ai_floor(3, 2)
	var/best = INFINITY
	var/best_plain = INFINITY
	var/cells = 0
	for(var/batch in 1 to 5)
		var/t0 = TICK_USAGE_REAL
		for(var/i in 1 to 20)
			rel_clear(P, nameof(P.flow_fields))
			cells = length(P.flow_field_for(goal))
		var/mean = TICK_DELTA_TO_MS(TICK_USAGE_REAL - t0) / 20
		if(mean < best)
			best = mean
		// The same batch of the walk alone (the old per-level walk, no field record), interleaved so both see the same machine load.
		t0 = TICK_USAGE_REAL
		for(var/i in 1 to 20)
			plain_walk(goal)
		mean = TICK_DELTA_TO_MS(TICK_USAGE_REAL - t0) / 20
		if(mean < best_plain)
			best_plain = mean
	TEST_NOTICE(src, "FLOW_FIELD_COST off route: [round(best, 0.0001)] ms per build (least batch mean of 5 x 20), [cells] cells; the old walk alone, interleaved: [round(best_plain, 0.0001)] ms")
	rel_clear(P, nameof(P.flow_fields))
	var/list/field /*: list(/turf = num) */ = P.flow_field_for(goal)
	var/list/plain /*: list(/turf = num) */ = plain_walk(goal)
	TEST_ASSERT_EQUAL(length(field), length(plain), "the field covers the plain walk's cells")
	for(var/turf/T as anything in plain)
		if(field[T] != plain[T])
			TEST_FAIL("[T.x],[T.y]: field [field[T]], plain walk [plain[T]]")
			break

/// The flow field's per-level breadth-first walk as it was before the seam change (FLOW_RADIUS 14).
/datum/unit_test/exterior_flow_field_cost_off_route/proc/plain_walk(turf/goal) as /list /*returns: list(/turf = num)*/
	var/list/plain /*: list(/turf = num) */ = list()
	plain[goal] = 0
	var/list/frontier /*: list(/turf) */ = list(goal)
	var/head = 1
	while(head <= length(frontier))
		var/turf/cur = frontier[head++]
		if(plain[cur] >= 14)
			continue
		for(var/dir in GLOB.alldirs)
			var/turf/next = get_step(cur, dir)
			if(!next || !isnull(plain[next]) || !ai_flow_passable(cur, next))
				continue
			plain[next] = plain[cur] + 1
			frontier += next
	return plain

// ---- 5. Machinery ----

/// A turret on the deck notices and looks at a body on the page past the seam, and a camera on the deck sees it; a body behind a barrier is not
/// seen.
/datum/unit_test/exterior/seam_turret_and_camera_see/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -8, 44, 12, 56)
	var/obj/machinery/porta_turret/turret = allocate(/obj/machinery/porta_turret, R.owner_turf(4, 50))
	var/obj/machinery/camera/cam = allocate(/obj/machinery/camera, R.owner_turf(4, 52))
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, R.owner_turf(-1, 50))
	var/mob/living/carbon/human/hidden = allocate(/mob/living/carbon/human, R.owner_turf(-1, 46))
	for(var/cy in 44 to 48)
		allocate(/obj/structure/fixture_seam_barrier, R.owner_turf(0, cy))
	TEST_ASSERT(H.z != turret.z, "the body is on the page")
	TEST_ASSERT(turret.mob_nearby(world.view), "the turret notices a body past the seam")
	TEST_ASSERT(H in turret.scan_candidates(), "and looks at it")
	TEST_ASSERT(!(hidden in turret.scan_candidates()), "but not at the one behind the barrier")
	TEST_ASSERT(H in cam.can_see(), "the camera sees the body past the seam")
	TEST_ASSERT(!(hidden in cam.can_see()), "and not the one behind the barrier")
	var/list/chunks /*: list(/datum/mob_chunk|null) */ = mob_chunks_around_seams(get_turf(turret), world.view)
	var/datum/mob_chunk/page_chunk = mob_chunk(MOB_CHUNK_NUMERIC_KEY(H.z, MOB_CHUNK_COORD(H.x), MOB_CHUNK_COORD(H.y)))
	TEST_ASSERT(page_chunk in chunks, "the turret's watched chunks include the page's")

// ---- 6. The A* on the canonical grid ----

/// With no route live the A*'s seam search is the plain search: on a fixed maze on the test floor both return the same path, turf for turf.
/datum/unit_test/exterior_astar_identity_off_route

/datum/unit_test/exterior_astar_identity_off_route/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	// A wall across x 1 with one gap at the top: the path from 0,0 to 2,0 must climb around it.
	for(var/wy in 0 to 2)
		allocate(/obj/structure/fixture_seam_barrier, ai_floor(1, wy))
	var/datum/pathfinding/astar/search = new(GLOB.generic_pathfinding_actor, ai_floor(0, 0), ai_floor(2, 0), 0, 64)
	var/list/plain /*: list(/turf) */ = search.search()
	var/list/seams /*: list(/turf) */ = search.search_seams()
	TEST_ASSERT(length(plain) > 3, "the plain search goes around the wall ([length(plain)] turf(s))")
	TEST_ASSERT_EQUAL(length(seams), length(plain), "the seam search finds a path as long")
	for(var/i in 1 to min(length(plain), length(seams)))
		var/turf/a = plain[i]
		var/turf/b = seams[i]
		if(a != b)
			TEST_FAIL("step [i]: plain [a.x],[a.y], seam search [b?.x],[b?.y]")
			break

/// On a route deck the A* reaches a cell of the deck that only a page joins to the start (a wall splits the deck part of the room, the page side
/// is open), and a cell on the page across the seam; each step of both paths is one canonical cell.
/datum/unit_test/exterior/seam_astar_through_page/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -6, 56, 10, 68)
	var/list/floors /*: list(/turf = path) */ = list()
	for(var/fy in 60 to 64)
		floors += seam_floor_row(R, -3, 6, fy)
	for(var/bx in -4 to 7)
		allocate(/obj/structure/fixture_seam_barrier, R.owner_turf(bx, 59))
		allocate(/obj/structure/fixture_seam_barrier, R.owner_turf(bx, 65))
	for(var/by in 60 to 64)
		allocate(/obj/structure/fixture_seam_barrier, R.owner_turf(-4, by))
		allocate(/obj/structure/fixture_seam_barrier, R.owner_turf(7, by))
	for(var/bx in 2 to 6)
		allocate(/obj/structure/fixture_seam_barrier, R.owner_turf(bx, 62))
	var/turf/start = R.owner_turf(4, 64)
	var/turf/goal = R.owner_turf(4, 60)
	TEST_ASSERT_EQUAL(start.z, goal.z, "start and goal are on the deck")
	var/datum/pathfinding/astar/search = new(GLOB.generic_pathfinding_actor, start, goal, 0, 64)
	var/list/path /*: list(/turf) */ = search.search()
	TEST_ASSERT(length(path), "the deck goal behind the wall is reached")
	seam_path_ok(path, start, goal, TRUE)
	// Across the seam: deck to page.
	var/turf/page_goal = R.owner_turf(-2, 64)
	TEST_ASSERT(page_goal.z != start.z, "the second goal is on the page")
	search = new(GLOB.generic_pathfinding_actor, start, page_goal, 0, 64)
	path = search.search()
	TEST_ASSERT_EQUAL(length(path), 7, "the page goal is 6 canonical steps away")
	seam_path_ok(path, start, page_goal, TRUE)
	seam_unfloor(floors)

/// Checks a path from `start` to `goal`: it starts and ends there, each step is one canonical cardinal cell onto an open cell, and (when
/// `via_page`) it passes a cell on another level.
/datum/unit_test/exterior/proc/seam_path_ok(list/path /*: list(/turf) */, turf/start, turf/goal, via_page as num) as null
	TEST_ASSERT_EQUAL(path[1], start, "the path starts at the start")
	TEST_ASSERT_EQUAL(path[length(path)], goal, "and ends at the goal")
	var/crossed = FALSE
	for(var/i in 2 to length(path))
		var/turf/A = path[i - 1]
		var/turf/B = path[i]
		var/list/d /*: list(num) */ = exterior_frame_delta(A, B)
		if(!d || abs(d[1]) + abs(d[2]) != 1 || (locate(/obj/structure/fixture_seam_barrier) in B))
			TEST_FAIL("step [i]: z[A.z] [A.x],[A.y] -> z[B.z] [B.x],[B.y] is not one open canonical cell")
			return
		if(B.z != start.z)
			crossed = TRUE
	if(via_page)
		TEST_ASSERT(crossed, "the path passes the page")

// ---- 7. The camera net's static past a seam ----

/// A camera on the deck makes the cells it sees past the seam visible in their own level's chunk: when the chunk is made after the camera (the
/// chunk's camera list looks through the seam) and when the camera comes after the chunk (majorChunkChange() resolves each canonical cell to its
/// real chunk, seam_chunk_change()).
/datum/unit_test/exterior/seam_cameranet_chunks/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -8, 44, 12, 56)
	var/turf/P = R.owner_turf(-1, 50)
	TEST_ASSERT(P.z != anchor, "the watched cell is on the page")
	var/datum/chunk/camera/chunk = GLOB.cameranet.getChunk(P.x, P.y, P.z)
	chunk.update()
	TEST_ASSERT(!chunk.visibleTurfs[P], "no camera sees the page cell yet")
	var/obj/machinery/camera/cam = allocate(/obj/machinery/camera, R.owner_turf(4, 50))
	TEST_ASSERT(P in cam.can_see(), "the deck camera sees the page cell")
	GLOB.cameranet.addCamera(cam)
	TEST_ASSERT(cam in chunk.cameras, "adding the camera reaches the page's chunk")
	chunk.update()
	TEST_ASSERT(chunk.visibleTurfs[P], "the page cell is visible in its own chunk")
	TEST_ASSERT(!(P in chunk.obscuredTurfs), "and not obscured")
	// A chunk made after the camera finds it through the seam too.
	var/turf/P2 = R.owner_turf(-1, 47)
	if(!GLOB.cameranet.chunkGenerated(P2.x, P2.y, P2.z))
		var/datum/chunk/camera/late = GLOB.cameranet.getChunk(P2.x, P2.y, P2.z)
		TEST_ASSERT(cam in late.cameras, "a chunk made later lists the deck camera")
	GLOB.cameranet.removeCamera(cam)
	TEST_ASSERT(!(cam in chunk.cameras), "removing the camera leaves the page's chunk")

// ---- Cost of the helpers with no route ----

/// What the seam-aware helpers add to the builtins with no live route (one proc call, one length() check, the argument sort): least batch mean
/// of 5 x 500 calls each, reported for the hot-loop review (step 4, scripted rewrites).
/datum/unit_test/exterior_seam_helper_cost_off_route

/datum/unit_test/exterior_seam_helper_cost_off_route/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, ai_floor(2, 2))
	var/turf/far = ai_floor(0, 0)
	var/list/best /*: list(num) */ = list(INFINITY, INFINITY, INFINITY, INFINITY, INFINITY, INFINITY, INFINITY, INFINITY)
	for(var/batch in 1 to 5)
		var/list/t /*: list(num) */ = list()
		var/t0 = TICK_USAGE_REAL
		for(var/i in 1 to 500)
			viewers(7, H)
		t += TICK_USAGE_REAL - t0
		t0 = TICK_USAGE_REAL
		for(var/i in 1 to 500)
			exterior_viewers(7, H)
		t += TICK_USAGE_REAL - t0
		t0 = TICK_USAGE_REAL
		for(var/i in 1 to 500)
			range(3, H)
		t += TICK_USAGE_REAL - t0
		t0 = TICK_USAGE_REAL
		for(var/i in 1 to 500)
			exterior_range(3, H)
		t += TICK_USAGE_REAL - t0
		t0 = TICK_USAGE_REAL
		for(var/i in 1 to 500)
			view(7, H)
		t += TICK_USAGE_REAL - t0
		t0 = TICK_USAGE_REAL
		for(var/i in 1 to 500)
			exterior_seen(7, H)
		t += TICK_USAGE_REAL - t0
		t0 = TICK_USAGE_REAL
		for(var/i in 1 to 500)
			get_dist(H, far)
		t += TICK_USAGE_REAL - t0
		t0 = TICK_USAGE_REAL
		for(var/i in 1 to 500)
			exterior_dist(H, far)
		t += TICK_USAGE_REAL - t0
		for(var/k in 1 to 8)
			best[k] = min(best[k], TICK_DELTA_TO_MS(t[k]) * 1000 / 500)
	TEST_NOTICE(src, "SEAM_HELPER_COST off route (us per call): viewers [round(best[1], 0.01)] / exterior_viewers [round(best[2], 0.01)]; range [round(best[3], 0.01)] / exterior_range [round(best[4], 0.01)]; view [round(best[5], 0.01)] / exterior_seen [round(best[6], 0.01)]; get_dist [round(best[7], 0.01)] / exterior_dist [round(best[8], 0.01)]")
	TEST_ASSERT(seam_same_list(viewers(7, H), exterior_viewers(H, 7)), "exterior_viewers() is viewers() in either argument order")
	TEST_ASSERT(seam_same_list(view(7, H), exterior_seen(H, 7)), "exterior_seen() is view()")
	TEST_ASSERT(seam_same_list(oview(7, H), exterior_oview(7, H)), "exterior_oview() is oview()")
	TEST_ASSERT(seam_same_list(range("5x5", H), exterior_range("5x5", H)), "a text range is range()'s")
	TEST_ASSERT_EQUAL(exterior_dist(H, far), get_dist(H, far), "exterior_dist() is get_dist()")
	TEST_ASSERT_EQUAL(exterior_dist(H, null), get_dist(H, null), "with a missing end too")

/// TRUE when two lists hold the same things in the same order.
/datum/unit_test/proc/seam_same_list(list/a, list/b) as num
	if(length(a) != length(b))
		return FALSE
	for(var/i in 1 to length(a))
		if(a[i] != b[i])
			return FALSE
	return TRUE

// ---- Distances converted from raw get_dist() (continuous_space.md step 4, sixth pass) ----

/// A path step's cost, the vore feed reach and the seven-tile emote gate measure on the canonical grid across a seam: a cell past the seam is one
/// straight step, two cells past it are two, where the raw levels' get_dist() names the backing layout.
/datum/unit_test/exterior/seam_converted_distances/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -6, 26, 6, 34)
	var/turf/here = R.owner_turf(2, 30)
	var/turf/near = R.owner_turf(1, 30)
	var/turf/far = R.owner_turf(0, 30)
	TEST_ASSERT(near.z != here.z, "the neighbour stands on the page")
	TEST_ASSERT(get_dist(here, far) != 2, "get_dist() names the backing layout")
	var/w = ((isnull(here.path_weight) ? here.slowdown : here.path_weight) + (isnull(near.path_weight) ? near.slowdown : near.path_weight)) / 2
	TEST_ASSERT_EQUAL(here.Distance(near), w, "a path step across the seam costs one straight step")
	TEST_ASSERT_EQUAL(here.Distance(far), 2, "the path estimate two cells past the seam is two")
	var/mob/living/carbon/human/actor = allocate(/mob/living/carbon/human, here)
	var/mob/living/carbon/human/other = allocate(/mob/living/carbon/human, far)
	TEST_ASSERT_EQUAL(actor.vore_feed_distance(other, actor), 2, "the feed reach is the canonical distance")
	TEST_ASSERT(emote_beyond_in_view(actor, other, null), "the seven-tile emote gate admits a target past the seam")

/// No live route: the converted path cost is the old one, get_dist() and the raw delta.
/datum/unit_test/exterior_converted_distances_off_route

/datum/unit_test/exterior_converted_distances_off_route/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	var/turf/T = run_loc_floor_bottom_left
	var/turf/E = locate(T.x + 1, T.y, T.z)
	var/turf/D = locate(T.x + 1, T.y + 1, T.z)
	var/turf/F = locate(T.x + 3, T.y + 1, T.z)
	var/we = ((isnull(T.path_weight) ? T.slowdown : T.path_weight) + (isnull(E.path_weight) ? E.slowdown : E.path_weight)) / 2
	var/wd = ((isnull(T.path_weight) ? T.slowdown : T.path_weight) + (isnull(D.path_weight) ? D.slowdown : D.path_weight)) / 2
	TEST_ASSERT_EQUAL(T.Distance(E), we, "a straight step costs its weight")
	TEST_ASSERT_EQUAL(T.Distance(D), 2 * wd, "a diagonal step costs twice its weight")
	TEST_ASSERT_EQUAL(T.Distance(F), get_dist(T, F), "a far cell is get_dist()")
