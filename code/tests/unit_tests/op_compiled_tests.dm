// The compiled click (code/engine/parts/dispatch.dm, doc/rewrite/proposals/op_compiled.md): its winner and its order are the full resolver's, and
// the tables it reads go when the holder's grants change. Every click of the test build is also compared by op_click_parity_check(); this test
// drives the shapes the bench reads (a crewmate hit or touched in every stance, a light used in hand, an alt-click, a click on the floor).

/datum/unit_test/op_compiled_click_matches_full

/datum/unit_test/op_compiled_click_matches_full/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/A = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/B = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/toolbox/mechanical/box = allocate(/obj/item/storage/toolbox/mechanical, T)
	var/obj/item/flashlight/light = allocate(/obj/item/flashlight, T)
	TEST_ASSERT(A.put_in_active_hand(box), "the actor holds the toolbox")
	var/compiled_before = GLOB.op_count_compiled
	for(var/stance in list(I_HELP, I_DISARM, I_GRAB, I_HURT))
		A.set_use_stance(stance)
		op_compiled_compare(A, B, box, GESTURE_CLICK, "a toolbox click on a crewmate in stance [stance]")
		op_compiled_compare(A, B, null, GESTURE_CLICK, "an empty-hand click on a crewmate in stance [stance]")
		op_compiled_compare(A, B, box, GESTURE_ALT, "an alt-click on a crewmate in stance [stance]")
		op_compiled_compare(A, T, box, GESTURE_CLICK, "a toolbox click on the floor in stance [stance]")
	A.set_use_stance(I_HELP)
	A.drop_from_inventory(box, T)
	TEST_ASSERT(A.put_in_active_hand(light), "the actor holds the light")
	op_compiled_compare(A, light, light, GESTURE_SELF, "the light used in hand")
	op_compiled_compare(A, box, light, GESTURE_CLICK, "the light clicked on the toolbox")
	TEST_ASSERT(GLOB.op_count_compiled > compiled_before, "the clicks went through the compiled path")

/// The compiled resolution of an input orders the same survivors as op_resolve() and picks the same winner.
/datum/unit_test/proc/op_compiled_compare(mob/actor, atom/target, obj/held, gesture as text, what as text) as null
	var/authority = actor_authority(actor)
	var/datum/op_resolution/compiled = op_click_resolution(actor, target, held, ORIGIN_CLICK, authority, gesture)
	TEST_ASSERT(compiled?.fast, "[what]: the compiled path takes the click")
	var/datum/op_resolution/full = op_resolve(actor, target, held, ORIGIN_CLICK, authority, gesture, null)
	var/datum/op_cand/mine = op_resolution_winner(compiled)
	var/datum/op_cand/theirs = op_resolution_winner(full)
	TEST_ASSERT_EQUAL(mine ? op_cand_keys(list(mine)) : "none", theirs ? op_cand_keys(list(theirs)) : "none", "[what]: the winner and its side")
	op_fast_materialize(compiled)
	TEST_ASSERT_EQUAL(op_cand_keys(compiled.ordered), op_cand_keys(full.ordered), "[what]: the order of the survivors")

/// A holder's providers are dropped when its capability generation moves (a grant attached, ended or restacked); its merged rows are kept while
/// the running grants that bring ops are the same, and made again when one of those changes.
/datum/unit_test/op_compiled_tables_follow_grants

/datum/unit_test/op_compiled_tables_follow_grants/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/A = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/B = allocate(/mob/living/carbon/human, T)
	op_click_resolution(A, B, null, ORIGIN_CLICK, actor_authority(A), GESTURE_CLICK)
	op_resolution_winner(op_click_resolution(A, B, null, ORIGIN_CLICK, actor_authority(A), GESTURE_CLICK))
	var/datum/rx_state/state = A.rx
	TEST_ASSERT(length(state?.activations), "a human holds grants (its body, its species)")
	TEST_ASSERT(state.op_dispatch_memo, "the actor's merged rows are kept after a click")
	TEST_ASSERT(state.op_provider_memo, "the actor's providers are kept after a click")
	// A shape with no responding grants must reuse the type's compiled rows.
	// A shape with grants must never carry another human's activation.
	var/shared_shapes = 0
	for(var/gesture in list(GESTURE_SHIFT, GESTURE_CLICK))
		var/list/intents = list(INTENT_USE)
		var/list/left = op_side_rows(A, table_of(A), CAND_TARGET, ORIGIN_CLICK, actor_authority(A), gesture, intents, null)
		var/list/right = op_side_rows(B, table_of(B), CAND_TARGET, ORIGIN_CLICK, actor_authority(A), gesture, intents, null)
		if(left == right)
			shared_shapes++
		for(var/datum/activation/granted in right[2])
			TEST_ASSERT(granted.holder() == B, "a merged row must belong to its own holder")
	TEST_ASSERT(shared_shapes, "humans can reuse target tables when no grant answers")
	var/list/kept = state.op_dispatch_memo
	state.set_capability_generation(state.capability_generation + 1)
	TEST_ASSERT_NULL(state.op_provider_memo, "a moved capability generation drops the providers")
	op_click_resolution(A, B, null, ORIGIN_CLICK, actor_authority(A), GESTURE_CLICK)
	TEST_ASSERT(state.op_dispatch_memo == kept, "the same op-bearing grants keep the merged rows past a moved generation")
	// The kept list names the op-bearing grants the rows were merged over: one more (or one fewer) than are running makes them again.
	var/list/op_acts = kept[1]
	op_acts += "a grant that has since ended"
	op_click_resolution(A, B, null, ORIGIN_CLICK, actor_authority(A), GESTURE_CLICK)
	TEST_ASSERT(state.op_dispatch_memo != kept, "a change in the op-bearing grants makes the merged rows again")

/// A crewmate's menu is served from the cache on the next read (its rows that sample state are asked again on their own), and a change of what
/// the actor carries inside it (an implant) is seen at once.
/datum/unit_test/op_menu_cached_past_sampled_rows

/datum/unit_test/op_menu_cached_past_sampled_rows/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/A = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/B = allocate(/mob/living/carbon/human, T)
	set_global(nameof(GLOB.op_menu_builds), GLOB.op_menu_builds)
	var/list/first = op_menu(A, B, null)
	var/builds = GLOB.op_menu_builds
	var/list/second = op_menu(A, B, null)
	TEST_ASSERT_EQUAL(GLOB.op_menu_builds, builds, "the second read of a crewmate's menu is a cache hit")
	TEST_ASSERT_EQUAL(json_encode(second), json_encode(first), "and lists the same rows")
	var/obj/item/implant/reagent_generator/imp = allocate(/obj/item/implant/reagent_generator, T)
	TEST_ASSERT(imp.handle_implant(A), "the actor takes an implant")
	op_menu(A, B, null)
	TEST_ASSERT(GLOB.op_menu_builds > builds, "an implant in the actor makes the menu read again")

/// Changing places must re-check reach without keeping dead readers on every step.
/datum/unit_test/op_menu_moving_pair
/datum/unit_test/op_menu_moving_pair/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/A = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/B = allocate(/mob/living/carbon/human, T)
	op_menu_cache_clear()
	var/key = "[SHARED_CACHE_UID(A)]|[SHARED_CACHE_UID(B)]|-"
	var/list/first = op_menu(A, B, null)
	var/list/entry = GLOB.op_menu_cache[key]
	TEST_ASSERT(entry, "the pair has a cached read")
	B.forceMove(get_step(T, NORTH))
	op_menu(A, B, null)
	var/list/moved = GLOB.op_menu_cache[key]
	TEST_ASSERT(moved && moved != entry, "moving replaces the pair's menu in place")
	TEST_ASSERT(moved[7] != entry[7], "the place generation invalidated the old shape")
	B.forceMove(T)
	TEST_ASSERT_EQUAL(json_encode(op_menu(A, B, null)), json_encode(first), "returning to the tile restores the original choices")
	op_menu_cache_clear()

/// Compare uncached menu admission with the full gates, including hints and order.
/datum/unit_test/op_menu_admission_parity
/datum/unit_test/op_menu_admission_parity/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/A = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/B = allocate(/mob/living/carbon/human, T)
	var/obj/item/flashlight/light = allocate(/obj/item/flashlight, T)
	var/obj/machinery/door/airlock/D = allocate(/obj/machinery/door/airlock, get_step(T, EAST))
	var/authority = actor_authority(A)
	TEST_ASSERT(A.put_in_active_hand(light), "hold the light")
	for(var/pass in 1 to 2)
		var/obj/item/held = pass == 1 ? light : null
		if(!held)
			A.drop_from_inventory(light, T)
		for(var/atom/target as anything in list(A, B, D, light, T))
			set_global(nameof(GLOB.op_resolver_legacy), TRUE)
			var/datum/op_resolution/full = op_resolve(A, target, held, ORIGIN_MENU, authority, near_misses = FALSE)
			set_global(nameof(GLOB.op_resolver_legacy), FALSE)
			var/datum/op_resolution/fast = op_resolve(A, target, held, ORIGIN_MENU, authority, near_misses = FALSE)
			TEST_ASSERT_EQUAL(length(fast.all), length(full.all), "same candidates including hints on [target.type]")
			TEST_ASSERT_EQUAL(length(fast.ordered), length(full.ordered), "same survivor count on [target.type]")
			for(var/i in 1 to length(full.all))
				var/datum/op_cand/L = full.all[i]
				var/datum/op_cand/R = fast.all[i]
				TEST_ASSERT(op_cands_same(L, R) && L.dropped_by == R.dropped_by, "gate mismatch on [target.type] row [i]")
			for(var/i in 1 to length(full.ordered))
				var/datum/op_cand/L = full.ordered[i]
				var/datum/op_cand/R = fast.ordered[i]
				TEST_ASSERT(op_cands_same(L, R), "order mismatch on [target.type] row [i]")
