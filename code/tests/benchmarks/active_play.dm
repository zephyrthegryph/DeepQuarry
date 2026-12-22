// Active play on the mapped station: the server cost of what players do, phase by phase, each in its own window (so a
// --profile run dumps one proc profile per phase). Ops are run synchronously where they do not sleep and timed inline
// (ms per op); the window adds what the op left behind for the tick (draws, lighting, atmos, timers).
//   tools/build/build.sh bench --scenario=active_play [--arg=walkers=20] [--arg=steps=40] [--profile]

/datum/benchmark/active_play
	id = "active_play"
	description = "Active play on the station: walking, item use, window data, melee hits, doors, a hull breach"

/datum/benchmark/active_play/Run()
	wait_for_assets()
	wait_fires(SSair, 5)
	var/list/turf/simulated/floor/floors = active_play_station_floors()
	count_metric("ap_station_floors", length(floors), "turfs", "none")
	if(length(floors) < 50)
		fail("too few open station floors ([length(floors)])")
	var/list/mob/living/carbon/human/crew = list()
	// Measure each synchronous call before CHECK_TICK can yield. A VM slice
	// can contain more than one call and includes the surrounding harness.
	var/build_ms = 0
	var/mind_ms = 0
	var/build_peak = 0
	var/cleanup_ms = 0
	var/cleanup_peak = 0
	var/cleaned = 0
	if(profiling)
		world.Profile(PROFILE_CLEAR)
		SSprofiler.StartProfiling()
	for(var/i in 1 to param("walkers", 20))
		var/turf/start = pick(floors)
		var/before_body = TICK_USAGE_REAL
		var/mob/living/carbon/human/H = new(start)
		var/before_mind = TICK_USAGE_REAL
		H.mind_initialize()
		var/after_mind = TICK_USAGE_REAL
		build_ms += TICK_DELTA_TO_MS(before_mind - before_body)
		mind_ms += TICK_DELTA_TO_MS(after_mind - before_mind)
		build_peak = max(build_peak, TICK_DELTA_TO_MS(after_mind - before_body))
		crew += H
		CHECK_TICK
	if(profiling)
		SSprofiler.StopProfiling()
		SSprofiler.DumpFile(allow_yield = FALSE)
	if(length(crew))
		metric("ap_body_ms", build_ms / length(crew), "ms")
		metric("ap_mind_ms", mind_ms / length(crew), "ms")
		metric("ap_crew_creation_peak_ms", build_peak, "ms")
	wait_seconds(5)
	// Which global indexes name the turf and area hops: each one sends every nested content of a mover down own_field_changed()'s full path.
	var/list/hop_flags = list()
	for(var/hop in list(HOP_TURF, HOP_AREA))
		hop_flags[hop] = list(
			"stat_input_keys" = !!GLOB.stat_input_keys?[hop],
			"stat_hop_index" = !!GLOB.stat_hop_index?[hop],
			"stat_sys_vars" = !!GLOB.stat_sys_vars?[hop],
			"derived_read_vars" = !!GLOB.derived_read_vars?[hop],
			"change_hop_keys" = !!GLOB.change_hop_keys?[hop],
			"draw_hop" = !!draw_hop_reads_var(hop),
		)
	detail("ap_hop_flags", hop_flags)
	var/list/nested = list()
	for(var/atom/movable/AM as anything in hop_nested_contents(crew[1]))
		nested["[AM.type]"]++
	detail("ap_walker_nested", nested)
	count_metric("ap_walker_nested_count", length(hop_nested_contents(crew[1])), "atoms", "none")

	// Walking: each crew member takes a step every tick in a direction that stays open.
	var/steps = param("steps", 40)
	var/moved = 0
	var/move_ms = 0
	// Where the walkers' redraw marks come from (refresh_mark()'s probe: caller chains -> marks).
	GLOB.refresh_mark_probe_type = /mob/living/carbon/human
	GLOB.refresh_mark_probe_sources = list()
	begin_window()
	for(var/n in 1 to steps)
		for(var/mob/living/carbon/human/H as anything in crew)
			var/turf/from = H.loc
			var/dir = H.dir
			var/turf/next = get_step(H, dir)
			if(!active_play_walkable(next))
				dir = pick(GLOB.cardinal)
				next = get_step(H, dir)
			if(!active_play_walkable(next))
				continue
			var/stamp = TICK_USAGE_REAL
			H.Move(next, dir)
			move_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
			if(H.loc != from)
				moved++
		stoplag()
	end_window("ap_walk")
	GLOB.refresh_mark_probe_type = null
	var/list/mark_sources = sortTim(GLOB.refresh_mark_probe_sources.Copy(), GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
	if(length(mark_sources) > 25)
		mark_sources.Cut(26)
	detail("ap_walk_human_mark_sources", mark_sources)
	count_metric("ap_walk_steps", moved, "steps", "none")
	metric("ap_walk_us_per_step", moved ? move_ms * 1000 / moved : 0, "us")

	// Item use: pick up a flashlight, toggle it twice, drop it. Each step is timed on its own (pickup, the two toggles, the drop), and the
	// toggles' outcomes are counted (a toggle the light refuses or declines costs the same resolution but runs no effect).
	var/item_ops = 0
	var/item_ms = 0
	var/pickup_ms = 0
	var/toggle_ms = 0
	var/drop_ms = 0
	var/toggled = 0
	var/list/unswitched = list() // why a use left the light as it was: the refusal flashlight_switch_refusal() gives, or "no refusal"
	var/list/obj/item/flashlight/lights = list()
	for(var/mob/living/carbon/human/H as anything in crew)
		lights += new /obj/item/flashlight(H.loc)
	var/list/op_counts = active_play_op_counts()
	begin_window()
	for(var/n in 1 to param("item_rounds", 10))
		active_play_wake(crew)
		for(var/i in 1 to length(crew))
			var/mob/living/carbon/human/H = crew[i]
			var/obj/item/flashlight/F = lights[i]
			if(F.loc != H.loc)
				F.forceMove(H.loc)
			var/stamp = TICK_USAGE_REAL
			H.put_in_hands(F)
			var/picked = TICK_USAGE_REAL
			var/was_on = F.on
			var/why = flashlight_switch_refusal(F, H) || (H.checkClickCooldown() ? "no refusal, stat [H.stat]" : "click cooldown")
			F.attack_self(H)
			if(F.on != was_on)
				toggled++
			else
				unswitched[why] = (unswitched[why] || 0) + 1
			was_on = F.on
			why = flashlight_switch_refusal(F, H) || (H.checkClickCooldown() ? "no refusal, stat [H.stat]" : "click cooldown")
			F.attack_self(H)
			if(F.on != was_on)
				toggled++
			else
				unswitched[why] = (unswitched[why] || 0) + 1
			var/switched = TICK_USAGE_REAL
			H.drop_from_inventory(F, H.loc)
			var/dropped = TICK_USAGE_REAL
			item_ms += TICK_DELTA_TO_MS(dropped - stamp)
			pickup_ms += TICK_DELTA_TO_MS(picked - stamp)
			toggle_ms += TICK_DELTA_TO_MS(switched - picked)
			drop_ms += TICK_DELTA_TO_MS(dropped - switched)
			item_ops++
		stoplag()
	end_window("ap_items")
	metric("ap_item_us_per_use", item_ops ? item_ms * 1000 / item_ops : 0, "us")
	metric("ap_item_pickup_us", item_ops ? pickup_ms * 1000 / item_ops : 0, "us")
	metric("ap_item_toggle_us", item_ops ? toggle_ms * 1000 / (2 * item_ops) : 0, "us")
	metric("ap_item_drop_us", item_ops ? drop_ms * 1000 / item_ops : 0, "us")
	count_metric("ap_item_toggles_switched", toggled, "toggles", "none")
	detail("ap_item_toggles_unswitched", unswitched)
	active_play_op_count_metrics("ap_items", op_counts, item_ops)
	// The same toggles through the collection as it was before the compiled dispatch (GLOB.op_resolver_legacy), in the same world: the A/B.
	var/legacy_ms = 0
	var/legacy_ops = 0
	GLOB.op_resolver_legacy = TRUE
	for(var/n in 1 to param("item_rounds", 10))
		active_play_wake(crew)
		for(var/i in 1 to length(crew))
			var/mob/living/carbon/human/H = crew[i]
			var/obj/item/flashlight/F = lights[i]
			if(F.loc != H.loc)
				F.forceMove(H.loc)
			H.put_in_hands(F)
			var/stamp = TICK_USAGE_REAL
			F.attack_self(H)
			F.attack_self(H)
			legacy_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
			legacy_ops += 2
			H.drop_from_inventory(F, H.loc)
		stoplag()
	GLOB.op_resolver_legacy = FALSE
	metric("ap_item_toggle_legacy_us", legacy_ops ? legacy_ms * 1000 / legacy_ops : 0, "us")
	for(var/obj/item/flashlight/F as anything in lights)
		qdel(F)

	// Window data: what one tgui update of a station machine computes, for a viewer standing next to it.
	var/list/obj/machinery/hosts = list()
	for(var/obj/machinery/M in world)
		var/datum/type_table/table = table_of(M)
		if(isStationLevel(M.z) && length(table.items))
			hosts += M
		CHECK_TICK
	shuffle_inplace(hosts)
	if(length(hosts) > 200)
		hosts.Cut(201)
	count_metric("ap_ui_hosts", length(hosts), "machines", "none")
	var/ui_ms = 0
	var/ui_ops = 0
	var/list/ui_by_type = list()
	var/mob/living/carbon/human/viewer = crew[1]
	begin_window()
	for(var/n in 1 to param("ui_rounds", 5))
		for(var/obj/machinery/M as anything in hosts)
			if(QDELETED(M))
				continue
			viewer.forceMove(get_turf(M))
			var/stamp = TICK_USAGE_REAL
			present_tgui_data(M, viewer, list())
			var/ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
			ui_ms += ms
			ui_by_type["[M.type]"] += ms
			ui_ops++
			CHECK_TICK
		stoplag()
	end_window("ap_ui")
	metric("ap_ui_us_per_update", ui_ops ? ui_ms * 1000 / ui_ops : 0, "us")
	ui_by_type = sortTim(ui_by_type, GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
	if(length(ui_by_type) > 15)
		ui_by_type.Cut(16)
	detail("ap_ui_ms_by_type", ui_by_type)

	// Melee: pairs of crew trade toolbox hits.
	var/list/obj/item/storage/toolbox/boxes = list()
	for(var/i in 1 to length(crew) step 2)
		var/mob/living/carbon/human/A = crew[i]
		var/mob/living/carbon/human/B = crew[min(i + 1, length(crew))]
		B.forceMove(get_turf(A))
		var/obj/item/storage/toolbox/mechanical/T = new(A.loc)
		A.put_in_hands(T)
		A.set_combat_mode(TRUE)
		boxes += T
	var/hits = 0
	var/landed = 0
	var/hit_ms = 0
	var/list/outcomes = list()
	op_counts = active_play_op_counts()
	begin_window()
	for(var/n in 1 to param("hit_rounds", 6))
		for(var/i in 1 to length(crew) step 2)
			var/mob/living/carbon/human/A = crew[i]
			var/mob/living/carbon/human/B = crew[min(i + 1, length(crew))]
			var/obj/item/T = A.get_active_hand()
			if(!T || A == B)
				continue
			STATE_SET(A, cooldowns, next_click, 0)
			var/stamp = TICK_USAGE_REAL
			var/datum/op_result/result = op_resolve_click(A, B, T, GESTURE_CLICK, ORIGIN_CLICK)
			hit_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
			hits++
			if(result)
				landed++
				outcomes["[result.outcome]: [reason_text(result.reason) || "-"]"]++
			else
				outcomes["none"]++
		stoplag()
	end_window("ap_melee")
	count_metric("ap_melee_resolved", landed, "hits", "none")
	metric("ap_melee_us_per_hit", hits ? hit_ms * 1000 / hits : 0, "us")
	detail("ap_melee_outcomes", outcomes)
	active_play_op_count_metrics("ap_melee", op_counts, hits)
	var/legacy_hits = 0
	var/legacy_hit_ms = 0
	GLOB.op_resolver_legacy = TRUE
	for(var/n in 1 to param("hit_rounds", 6))
		for(var/i in 1 to length(crew) step 2)
			var/mob/living/carbon/human/A = crew[i]
			var/mob/living/carbon/human/B = crew[min(i + 1, length(crew))]
			var/obj/item/T = A.get_active_hand()
			if(!T || A == B)
				continue
			STATE_SET(A, cooldowns, next_click, 0)
			var/stamp = TICK_USAGE_REAL
			op_resolve_click(A, B, T, GESTURE_CLICK, ORIGIN_CLICK)
			legacy_hit_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
			legacy_hits++
		stoplag()
	GLOB.op_resolver_legacy = FALSE
	metric("ap_melee_legacy_us_per_hit", legacy_hits ? legacy_hit_ms * 1000 / legacy_hits : 0, "us")

	// Clicks of play, end to end through op_resolve_click() (what the inbox runs for a player's click): an examine (shift-click), the held toolbox
	// used on a crewmate in help stance, the toolbox on the floor, and an empty-handed help click on the crewmate.
	var/list/click_ms = list("examine" = 0, "item_on_mob" = 0, "item_on_floor" = 0, "hand_on_mob" = 0)
	var/click_rounds = 0
	begin_window()
	for(var/n in 1 to param("click_rounds", 5))
		for(var/i in 1 to length(crew) step 2)
			var/mob/living/carbon/human/A = crew[i]
			var/mob/living/carbon/human/B = crew[min(i + 1, length(crew))]
			var/obj/item/T = A.get_active_hand()
			if(!T || A == B)
				continue
			A.set_use_stance(I_HELP)
			STATE_SET(A, cooldowns, next_click, 0)
			var/stamp = TICK_USAGE_REAL
			op_resolve_click(A, B, T, GESTURE_SHIFT, ORIGIN_CLICK, TRUE, TRUE)
			var/t1 = TICK_USAGE_REAL
			STATE_SET(A, cooldowns, next_click, 0)
			op_resolve_click(A, B, T, GESTURE_CLICK, ORIGIN_CLICK, TRUE, TRUE)
			var/t2 = TICK_USAGE_REAL
			STATE_SET(A, cooldowns, next_click, 0)
			op_resolve_click(A, get_turf(A), T, GESTURE_CLICK, ORIGIN_CLICK, TRUE, TRUE)
			var/t3 = TICK_USAGE_REAL
			STATE_SET(A, cooldowns, next_click, 0)
			op_resolve_click(B, A, null, GESTURE_CLICK, ORIGIN_CLICK, TRUE, TRUE)
			var/t4 = TICK_USAGE_REAL
			click_ms["examine"] += TICK_DELTA_TO_MS(t1 - stamp)
			click_ms["item_on_mob"] += TICK_DELTA_TO_MS(t2 - t1)
			click_ms["item_on_floor"] += TICK_DELTA_TO_MS(t3 - t2)
			click_ms["hand_on_mob"] += TICK_DELTA_TO_MS(t4 - t3)
			click_rounds++
			A.set_use_stance(I_HURT)
		stoplag()
	end_window("ap_clicks")
	for(var/kind in click_ms)
		metric("ap_click_[kind]_us", click_rounds ? click_ms[kind] * 1000 / click_rounds : 0, "us")

	// Menu read: the Inspect tab's actions on a crewmate (what inspect_actions_data() computes for a shift-click), with the menu cache cold (a state
	// change of the target since the last read) and warm (read again at once).
	var/menu_reads = 0
	var/menu_cold_ms = 0
	var/menu_warm_ms = 0
	var/menu_rows = 0
	var/builds_before = GLOB.op_menu_builds
	op_counts = active_play_op_counts()
	begin_window()
	for(var/n in 1 to param("menu_rounds", 5))
		for(var/i in 1 to length(crew) step 2)
			var/mob/living/carbon/human/A = crew[i]
			var/mob/living/carbon/human/B = crew[min(i + 1, length(crew))]
			if(A == B)
				continue
			op_menu_cache_clear() // cold: no cached menu at all (a state change of B no longer clears what B's change did not touch)
			var/stamp = TICK_USAGE_REAL
			var/list/data = inspect_actions_data(A, B)
			var/cold_done = TICK_USAGE_REAL
			inspect_actions_data(A, B)
			var/warm_done = TICK_USAGE_REAL
			menu_cold_ms += TICK_DELTA_TO_MS(cold_done - stamp)
			menu_warm_ms += TICK_DELTA_TO_MS(warm_done - cold_done)
			menu_rows += length(data["available"]) + length(data["blocked"])
			menu_reads++
		stoplag()
	end_window("ap_menu")
	metric("ap_menu_cold_us", menu_reads ? menu_cold_ms * 1000 / menu_reads : 0, "us")
	// The first-ever read of a pair: no menu and no kept pass-1 rows.
	var/first_ms = 0
	var/first_reads = 0
	for(var/i in 1 to length(crew) step 2)
		var/mob/living/carbon/human/A = crew[i]
		var/mob/living/carbon/human/B = crew[min(i + 1, length(crew))]
		if(A == B)
			continue
		op_menu_cache_clear()
		GLOB.op_menu_pass1_rows.Cut()
		if(i == 1)
			GLOB.op_menu_pass1_classes.Cut() // the very first pair of its class: the later pairs read the class's rows
		var/stamp = TICK_USAGE_REAL
		inspect_actions_data(A, B)
		first_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
		first_reads++
	metric("ap_menu_first_us", first_reads ? first_ms * 1000 / first_reads : 0, "us")
	// The same first reads with no class to share (every pair's class cleared first): the A/B of the class rows, in one world.
	var/noclass_ms = 0
	var/resolve_ms = 0
	var/noclass_reads = 0
	var/hits_before = GLOB.op_count_menu_class_hits
	for(var/i in 1 to length(crew) step 2)
		var/mob/living/carbon/human/A = crew[i]
		var/mob/living/carbon/human/B = crew[min(i + 1, length(crew))]
		if(A == B)
			continue
		op_menu_cache_clear()
		GLOB.op_menu_pass1_rows.Cut()
		GLOB.op_menu_pass1_classes.Cut()
		var/stamp = TICK_USAGE_REAL
		inspect_actions_data(A, B)
		var/mid = TICK_USAGE_REAL
		op_resolve(A, B, A.get_active_hand(), ORIGIN_MENU, actor_authority(A), null, null, near_misses = FALSE)
		var/done = TICK_USAGE_REAL
		noclass_ms += TICK_DELTA_TO_MS(mid - stamp)
		resolve_ms += TICK_DELTA_TO_MS(done - mid)
		noclass_reads++
	metric("ap_menu_first_noclass_us", noclass_reads ? noclass_ms * 1000 / noclass_reads : 0, "us")
	metric("ap_menu_first_resolve_us", noclass_reads ? resolve_ms * 1000 / noclass_reads : 0, "us")
	count_metric("ap_menu_first_class_hits_seen", hits_before, "reads", "none")
	// How many first reads a pass-1 cache per class (types, grants by key, stance, relation) would answer: the pairs whose class an earlier
	// pair already had. A judge for that idea; nothing reads these classes.
	var/list/classes = list()
	var/class_hits = 0
	var/class_pairs = 0
	for(var/i in 1 to length(crew) step 2)
		var/mob/living/carbon/human/A = crew[i]
		var/mob/living/carbon/human/B = crew[min(i + 1, length(crew))]
		if(A == B)
			continue
		var/class_key = active_play_menu_class(A, B, A.get_active_hand())
		if(classes[class_key])
			class_hits++
		classes[class_key] = TRUE
		class_pairs++
	count_metric("ap_menu_class_hits", class_hits, "pairs", "none")
	count_metric("ap_menu_class_pairs", class_pairs, "pairs", "none")
	count_metric("ap_menu_classes", length(classes), "classes", "none")
	// After an unrelated change of the crewmate (its act generation moves, none of the keys the menu read): is the menu still cached?
	var/unrelated_builds = 0
	var/unrelated_reads = 0
	for(var/i in 1 to length(crew) step 2)
		var/mob/living/carbon/human/A = crew[i]
		var/mob/living/carbon/human/B = crew[min(i + 1, length(crew))]
		if(A == B)
			continue
		inspect_actions_data(A, B) // primes the cache for this pair
		var/before = GLOB.op_menu_builds
		op_changed(B)
		op_changed(A)
		inspect_actions_data(A, B)
		unrelated_builds += GLOB.op_menu_builds - before
		unrelated_reads++
	// What the cached menus depend on: per-key reads by key, whole-entity records by the entity's type (the ones an unrelated change still breaks).
	var/list/dep_kinds = list()
	for(var/cache_key in GLOB.op_menu_cache)
		var/list/entry = GLOB.op_menu_cache[cache_key]
		for(var/id in entry[3])
			var/list/record = entry[3][id]
			for(var/watched_key in record[3])
				dep_kinds["key [watched_key]"]++
			if(!isnull(record[2]))
				var/datum/D = handle_get(record[1])
				dep_kinds["entity [D?.type]"]++
		if(length(entry) >= 6 && entry[6])
			dep_kinds["sampled rows"] += length(entry[6])
	detail("ap_menu_dep_kinds", dep_kinds)
	// Why the rows a cold menu decided were left out: what a visible-rows-only build would skip.
	var/list/hidden_kinds = list()
	if(length(crew) >= 2)
		op_menu_cache_clear()
		var/list/hidden_rows = list()
		op_menu(crew[1], crew[2], crew[1].get_active_hand(), hidden_rows)
		for(var/list/row as anything in hidden_rows)
			hidden_kinds["[row["hidden_by"]]"]++
	detail("ap_menu_hidden_kinds", hidden_kinds)
	count_metric("ap_menu_rebuilds_after_unrelated_change", unrelated_reads ? unrelated_builds / unrelated_reads : 0, "builds")
	metric("ap_menu_warm_us", menu_reads ? menu_warm_ms * 1000 / menu_reads : 0, "us")
	count_metric("ap_menu_rows", menu_reads ? menu_rows / menu_reads : 0, "rows", "none")
	count_metric("ap_menu_builds", GLOB.op_menu_builds - builds_before, "builds")
	active_play_op_count_metrics("ap_menu", op_counts, menu_reads)
	var/legacy_reads = 0
	var/legacy_menu_ms = 0
	GLOB.op_resolver_legacy = TRUE
	for(var/n in 1 to param("menu_rounds", 5))
		for(var/i in 1 to length(crew) step 2)
			var/mob/living/carbon/human/A = crew[i]
			var/mob/living/carbon/human/B = crew[min(i + 1, length(crew))]
			if(A == B)
				continue
			op_menu_cache_clear() // cold: no cached menu at all (a state change of B no longer clears what B's change did not touch)
			var/stamp = TICK_USAGE_REAL
			inspect_actions_data(A, B)
			legacy_menu_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
			legacy_reads++
		stoplag()
	GLOB.op_resolver_legacy = FALSE
	metric("ap_menu_cold_legacy_us", legacy_reads ? legacy_menu_ms * 1000 / legacy_reads : 0, "us")
	for(var/obj/item/T as anything in boxes)
		qdel(T)

	// Doors: station airlocks open and close (async: the animation sleeps).
	var/list/obj/machinery/door/airlock/doors = list()
	for(var/obj/machinery/door/airlock/D in world)
		if(isStationLevel(D.z) && D.density && !D.bolted_at_start)
			doors += D
		CHECK_TICK
	shuffle_inplace(doors)
	if(length(doors) > param("doors", 60))
		doors.Cut(param("doors", 60) + 1)
	count_metric("ap_doors", length(doors), "doors", "none")
	begin_window()
	for(var/n in 1 to param("door_cycles", 3))
		for(var/obj/machinery/door/airlock/D as anything in doors)
			INVOKE_ASYNC(D, TYPE_PROC_REF(/obj/machinery/door/airlock, open), TRUE)
		wait_seconds(2)
		for(var/obj/machinery/door/airlock/D as anything in doors)
			INVOKE_ASYNC(D, TYPE_PROC_REF(/obj/machinery/door/airlock, close), TRUE)
		wait_seconds(2)
	end_window("ap_doors")

	// Breach: open a few station floors that touch space to vacuum and let the air run.
	var/list/turf/breaches = active_play_breach_sites(floors, param("breaches", 3))
	count_metric("ap_breaches", length(breaches), "turfs", "none")
	begin_window()
	for(var/turf/T as anything in breaches)
		T.ChangeTurf(/turf/space)
	wait_seconds(param("breach_seconds", 20))
	end_window("ap_breach")

	if(profiling)
		world.Profile(PROFILE_CLEAR)
		SSprofiler.StartProfiling()
	for(var/mob/living/carbon/human/H as anything in crew)
		var/before_cleanup = TICK_USAGE_REAL
		qdel(H)
		var/elapsed_cleanup = TICK_DELTA_TO_MS(TICK_USAGE_REAL - before_cleanup)
		cleanup_ms += elapsed_cleanup
		cleanup_peak = max(cleanup_peak, elapsed_cleanup)
		cleaned++
		CHECK_TICK
	if(profiling)
		SSprofiler.StopProfiling()
		SSprofiler.DumpFile(allow_yield = FALSE)

	count_metric("ap_crew_cleaned", cleaned, "humans", "none")
	if(cleaned)
		metric("ap_teardown_ms", cleanup_ms / cleaned, "ms")
		metric("ap_teardown_peak_ms", cleanup_peak, "ms")

/proc/active_play_station_floors() as /list
	. = list()
	for(var/turf/simulated/floor/F in world)
		if(isStationLevel(F.z) && active_play_walkable(F))
			. += F
		CHECK_TICK

/proc/active_play_walkable(turf/T) as num
	if(!istype(T, /turf/simulated/floor) || T.density)
		return FALSE
	for(var/atom/movable/A as anything in T)
		if(A.density)
			return FALSE
	return TRUE

/// Station floors with space next to them, `count` of them, spread over the list.
/proc/active_play_breach_sites(list/turf/floors, count as num) as /list
	. = list()
	for(var/turf/simulated/floor/F as anything in shuffle(floors.Copy()))
		for(var/dir in GLOB.cardinal)
			if(istype(get_step(F, dir), /turf/space))
				. += F
				break
		if(length(.) >= count)
			return

/// The resolver's work counters now (resolve.dm): candidates made, reach gates, when() tests, requirement checks, full and compiled resolutions.
/proc/active_play_op_counts() as /list
	return list(
		"cands" = GLOB.op_count_cands,
		"reach" = GLOB.op_count_reach,
		"whens" = GLOB.op_count_whens,
		"requires" = GLOB.op_count_requires,
		"resolves" = GLOB.op_count_resolves,
	)

/// The resolver's work since `before`, per input (`per` inputs), as count metrics under `prefix`.
/datum/benchmark/proc/active_play_op_count_metrics(prefix as text, list/before, per as num) as null
	var/list/now = active_play_op_counts()
	for(var/name in now)
		count_metric("[prefix]_op_[name]_per", per ? (now[name] - before[name]) / per : 0, name)

/// The class a pass-1 cache per class would key a pair on: the three types, their running grants by definition key, the stance and the
/// relation (carried, the distance up to 7 tiles or far, on a turf or in what kind of container).
/proc/active_play_menu_class(mob/actor, atom/target, obj/held) as text
	var/relation = "far"
	var/turf/here = get_turf(actor)
	var/turf/there = get_turf(target)
	if(here && there && here.z == there.z && get_dist(here, there) <= 7)
		relation = "[get_dist(here, there)]|[isturf(target.loc) ? "turf" : "[target.loc?.type]"]"
	return "[actor.type]|[target.type]|[held?.type]|[relation]|[actor.op_input_stance()]|[active_play_grant_keys(actor)]|[active_play_grant_keys(target)]|[active_play_grant_keys(held)]"

/proc/active_play_grant_keys(datum/D) as text
	var/list/keys = list()
	for(var/datum/activation/A as anything in D?.rx?.activations)
		if(!A.dead && A.runs)
			keys += "[A.def.key]"
	return jointext(keys, ",")

/// The crew have no clients, so each Life step puts them to sleep as SSD (life_status_update_status()); a player's client keeps them awake.
/// Woken before each round of item use, so a use in hand is a conscious one (asleep, it does nothing and times nothing real).
/proc/active_play_wake(list/crew /*: list(/mob/living/carbon/human) */) as null
	for(var/mob/living/carbon/human/H as anything in crew)
		H.status_set(STAT_SLEEPING, 0)
		H.set_stat(CONSCIOUS)
