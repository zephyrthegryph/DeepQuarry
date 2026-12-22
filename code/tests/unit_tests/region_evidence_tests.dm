// RustyDream region evidence on real generated stations (doc/rewrite/proposals/generated_station_regions.md, phases 2-6;
// runtime/docs/STATUS.md, "Region evidence on generated stations"). Opt-in: it runs only in a RustyDream world started with
// the world params region-evidence=<mode> and rustydream-stations=1, with the runtime switches the mode needs
// (BWORLD_REGION_INDEX, BWORLD_REGION_SCOPE, BWORLD_REGION_RETIRE, BWORLD_STATION_TRACE). Anywhere else it does nothing.
//
//   ticks   two ports built, a census, the scope counters zeroed, the world left to tick, a second census
//   cycles  a bystander port, then the same seed built and released region-evidence-cycles times with a carried item and
//           two disconnected bodies aboard (one on the floor, one shut in a locker); each release dumps the survivors' state and
//           an audit of what the station left in the engine's tables (with rustydream-region-retire=1 the decks are retired
//           in bulk, else wiped; region-evidence-refuse=1 protects a deck machine so the runtime refuses and the ordinary
//           wipe runs after the refusal)
//   late    deferred station tickets in flight while their station is released; the level's next occupant then runs
//   persist a port saved at its release (release_site(save_as =), phase 7) with a disconnected body aboard (evacuated, never saved), then
//           restored onto other levels (restore_station()); the restored decks are compared with the station as it was saved
//           (needs rustydream-region-persist=1 and BWORLD_REGION_PERSIST=1; files go to data/expedition_stations/ unless
//           BWORLD_REGION_SAVES names another directory; region-evidence-difficulty=2 builds a two-deck port)
//
// Reports go to region-evidence-out (default data/region-evidence) as text and JSON files, and to the test log.

/datum/unit_test/region_evidence
	// The final clinic drain is part of the test. Three level resets alone
	// can exceed six minutes on a busy host. Keep the supervisor bounded.
	timeout = 200
	/// Where the reports go.
	var/out = "data/region-evidence" as text
	/// Objects of the station being released, held by a plain list the way a monitor or a watch list holds them, from before the release
	/// until the cycle's survivors dump and census have read them. Then they are let go: after a wipe they are deleted objects, and a plain
	/// list still naming one five minutes later is a hard delete whose reference search (unbounded in a test build) stalls the run past its
	/// cap (`cycles-wipe-41`/`-42`: a /obj/machinery/generated_station_data_relay of cycle 1, searched for at world.time 3370-3410).
	var/list/watched //: list(/atom|null)
	/// Slots each cycle's audit found taken by a type of leak_types: the next audit explains each new one (leak_report()).
	var/alist/leak_seen
	/// The types whose new slots a cycle's audit explains: what the retirement cycles were seen to grow by (runtime/docs/STATUS.md).
	var/static/list/leak_types = list(/datum/rx_state, /datum/sense_sub, /datum/heat_edge_record, /datum/borrow, /datum/gas_mixture/turf) //: list(path)

/datum/unit_test/region_evidence/Run()
	var/mode = world.params["region-evidence"]
	if(!mode || world.params["rustydream-stations"] != "1")
		return
	out = world.params["region-evidence-out"] || out
	log_test("REGION EVIDENCE mode=[mode] out=[out] retire=[world.params["rustydream-region-retire"] || 0]")
	switch(mode)
		if("ticks")
			evidence_ticks()
		if("cycles")
			evidence_cycles()
		if("late")
			evidence_late()
		if("persist")
			evidence_persist()
		else
			TEST_FAIL("Unknown region-evidence mode [mode]")

/datum/unit_test/region_evidence/proc/param_num(name as text, fallback as num) as num
	var/v = text2num(world.params[name])
	return isnum(v) ? v : fallback

/// A port built in one call with a fixed seed (the same reservation, planning, materialization, commissioning and
/// publication as a flown expedition), or null.
/datum/unit_test/region_evidence/proc/build_port(kind, seed as num) as /datum/expedition_site
	var/datum/expedition_mission/mission = new kind(EXP_DIFF_LOW)
	var/list/result = list()
	var/started = REALTIMEOFDAY
	rustg_time_reset("region-evidence-build")
	SSexpedition.generate_site_async(mission, EXP_DIFF_LOW, null, null, null, list("seed" = seed), result)
	var/us = rustg_time_microseconds("region-evidence-build")
	var/datum/expedition_site/site = result["site"]
	log_test("REGION BUILD [kind] seed=[seed] z=[site?.z_level] levels=[json_encode(site?.deck_levels)] us=[us] wall_ds=[REALTIMEOFDAY - started] crew=[length(site?.station_defense?.agents)]")
	return site

/// Lets the world tick for `ds` deciseconds of real time, in one-second sleeps.
/datum/unit_test/region_evidence/proc/tick_for(ds as num) as null
	var/until = REALTIMEOFDAY + ds
	var/started_time = world.time
	while(REALTIMEOFDAY < until)
		sleep(1 SECONDS)
	log_test("REGION TICKED [ds] ds real time, world.time [started_time] -> [world.time]")

/datum/unit_test/region_evidence/proc/census(tag as text, cap = 40 as num) as text
	var/handle = RUNTIME_API("region_census")
	rustg_time_reset("region-evidence-census")
	var/report /*: text */ = RUSTG_CALL(handle)(cap)
	var/us = rustg_time_microseconds("region-evidence-census")
	rustg_file_write(report, "[out]/[tag].txt")
	var/first = copytext(report, 1, findtext(report, "\n"))
	log_test("REGION CENSUS [tag] call_us=[us] [first]")
	return report

/datum/unit_test/region_evidence/proc/retire_call(command as text, arg = null) /*returns: text|num*/
	var/handle = RUNTIME_API("region_retire")
	return RUSTG_CALL(handle)(command, arg)

// ---- ticks: phase 2 census and phase 5 escapes on ticking stations ----

/datum/unit_test/region_evidence/proc/evidence_ticks() as null
	var/datum/expedition_site/A = build_port(/datum/expedition_mission/port/fuel, param_num("region-evidence-seed", 4242))
	var/datum/expedition_site/B = build_port(/datum/expedition_mission/port/clinic, param_num("region-evidence-seed2", 777))
	TEST_ASSERT(A?.z_level && B?.z_level, "The ports were not built")
	release_site_at_teardown(A, "region evidence")
	release_site_at_teardown(B, "region evidence")
	// region-evidence-ports=N (default 2): N stations alive at once, the extra ones alternating fuel and clinic ports on seeds
	// 4242 + 1000 * i (phase 6's timing with more groups per section; EXP_MAX_SITE_ZLEVELS bounds it at 8 single-deck ports).
	var/static/list/kinds /*: list(path) */ = list(/datum/expedition_mission/port/fuel, /datum/expedition_mission/port/clinic)
	var/extra = param_num("region-evidence-ports", 2) - 2
	for(var/i in 1 to extra)
		var/datum/expedition_site/S = build_port(kinds[(i % 2) + 1], param_num("region-evidence-seed", 4242) + 1000 * i)
		TEST_ASSERT(S?.z_level, "Extra port [i] was not built")
		release_site_at_teardown(S, "region evidence")
	census("ticks-census-built")
	retire_call("scope_reset")
	tick_for(param_num("region-evidence-ticks", 300))
	census("ticks-census-ticked")

// ---- cycles: phase 4, the ordinary wipe or bulk retirement on identical seeds ----

/datum/unit_test/region_evidence/proc/evidence_cycles() as null
	var/cycles = param_num("region-evidence-cycles", 3)
	var/seed = param_num("region-evidence-seed", 4242)
	var/datum/expedition_site/bystander = build_port(/datum/expedition_mission/port/clinic, param_num("region-evidence-seed2", 777))
	TEST_ASSERT(bystander?.z_level, "The bystander port was not built")
	release_site_at_teardown(bystander, "region evidence")
	watched = list()
	var/list/memory = list()
	for(var/cycle in 1 to cycles)
		// The bystander is never assigned to a vessel: a run of more than about seven cycles outlives the five minutes the lifecycle poll
		// keeps an unassigned port (expedition_controller.dm, "unassigned before deployment"), so its generation is stamped again.
		STAMP(bystander, generated_at, CLOCK_WORLD)
		var/datum/expedition_site/A = build_port(/datum/expedition_mission/port/fuel, seed)
		TEST_ASSERT(A?.z_level, "Cycle [cycle]: the port was not built")
		var/z = A.z_level
		// What was built, before anything ticks: compared across cycles (the level's next occupant against its first build).
		rustg_file_write(level_fingerprint(z), "[out]/build-[cycle].txt")
		tick_for(param_num("region-evidence-ticks", 50))
		// Survivors: a disconnected player's body aboard, carrying a product taken off a display.
		var/turf/aboard = A.landing() || get_turf(A.station_defense?.merchant)
		var/mob/living/carbon/human/body = new(aboard)
		var/datum/mind/mind = new /datum/mind("region_evidence_body")
		body.mind = mind
		var/obj/item/kit = take_product(A)
		if(kit)
			kit.forceMove(body)
		// A second disconnected body, shut in a locker: evacuation moves the locker with it. (Not a key alone: in RustyDream a
		// mob given a ckey with no connection reads a client in one place and none in the next, play_ambience().)
		var/obj/structure/closet/locker = new(aboard)
		var/mob/living/carbon/human/keyed = new(locker)
		var/datum/mind/keyed_mind = new /datum/mind("region_evidence_locker_body")
		keyed.mind = keyed_mind
		var/obj/machinery/protected_machine
		if(param_num("region-evidence-refuse", 0))
			for(var/obj/machinery/M in A.station_materialization?.infrastructure)
				protected_machine = M
				retire_call("protect", M)
				break
		// A plain list holding station objects, as a monitor would.
		var/list/held = list()
		for(var/obj/machinery/M in A.station_materialization?.infrastructure)
			held += M
			if(length(held) >= 16)
				break
		watched += held
		var/release_started = REALTIMEOFDAY
		// Where the ticks of the window go (B of the plan's phase 4 gap): the tick ledger's totals now, read again once the deck is pooled.
		var/list/ledger_before = ledger_mark()
		// The destroy postcondition (leak_check.dm) runs on every destroy in a test build and never in production: its time in the
		// window is reported beside the reuse, and the reuse less it is what a production teardown would at most take.
		var/postcondition_before = GLOB.lifecycle_postcondition_ms
		rustg_time_reset("region-evidence-release")
		var/released = SSexpedition.release_site(A, "region evidence cycle [cycle]")
		var/release_us = rustg_time_microseconds("region-evidence-release")
		TEST_ASSERT(released, "Cycle [cycle]: release refused")
		var/waited = 0
		while(!((z in SSexpedition.free_z) && !SSexpedition.teardown_z["[z]"]) && waited < 3000)
			sleep(1 SECONDS)
			waited += 10
		var/pooled_ds = REALTIMEOFDAY - release_started
		var/postcondition_ms = GLOB.lifecycle_postcondition_ms - postcondition_before
		// Tick time taken out of the job shortens the wall time by at least as much (the job runs in most ticks of the window), so the
		// reuse less the check's own time is an upper bound on a production teardown's.
		var/pooled_without_check_ds = pooled_ds - postcondition_ms / 100
		var/list/ledger = ledger_since(ledger_before, pooled_ds)
		// A protection is the declarer's to lift: the wiped machine may outlive the wipe as a deleted object still named
		// somewhere (still labelled with the level), and it would refuse the next occupant's retirement.
		if(protected_machine)
			retire_call("unprotect", protected_machine)
			protected_machine = null
		var/list/dump = survivors(cycle, z, bystander, body, kit, held)
		dump["keyed"] = list("live" = !QDELETED(keyed), "z_is_released" = keyed?.z == z, "on_turf" = isturf(keyed?.loc), "locker_live" = !QDELETED(locker))
		dump["audit"] = audit_tables(z, list(body, keyed, kit, bystander, SSexpedition))
		dump["leaks"] = leak_report(param_num("region-evidence-leak-cap", 4))
		dump["release_call_us"] = release_us
		dump["pooled_after_ds"] = pooled_ds
		dump["postcondition_ms"] = postcondition_ms
		dump["pooled_without_check_ds"] = pooled_without_check_ds
		dump["tick_ledger"] = ledger
		dump["pooled"] = (z in SSexpedition.free_z) ? 1 : 0
		dump["retire_status"] = SSexpedition.region_retire_status(z)
		dump["retire_report"] = retire_call("report")
		rustg_file_write(json_encode(dump), "[out]/cycle-[cycle].json")
		log_test("REGION CYCLE [cycle] z=[z] release_us=[release_us] pooled_after_ds=[pooled_ds] postcondition_ms=[round(postcondition_ms)] pooled_without_check_ds=[round(pooled_without_check_ds, 0.1)] status=[dump["retire_status"]]")
		log_test("REGION CYCLE [cycle] LEDGER [ledger["summary"]]")
		var/report = census("cycle-[cycle]-census", 10)
		memory += copytext(report, 1, findtext(report, "\n"))
		// The watch list has been read (survivors(), the census): it lets go of the cycle's objects (see `watched`).
		watched.Cut()
		held = null
		// The survivors go before the next cycle, so the census measures what the cycles retain.
		qdel(kit)
		body.mind = null
		qdel(body)
		qdel(mind)
		keyed.mind = null
		qdel(keyed)
		qdel(keyed_mind)
		qdel(locker)
	rustg_file_write(json_encode(memory), "[out]/cycles-memory.json")

/// Takes a product off one of the port's displays (out of the display's goods), or null.
/// The tick ledger's running totals (ledger.dm): per category ms, the kernel's windows, what BYOND ran outside them, the map send, the
/// ticks; and every row's ms, so ledger_since() can name what grew.
/datum/unit_test/region_evidence/proc/ledger_mark() as /list
	var/datum/km_ledger/L = GLOB.km_ledger
	var/list/cats = list()
	for(var/i in 1 to KM_CAT_COUNT)
		cats += L.lo[i] + L.hi[i]
	var/list/rows = list()
	for(var/i in 1 to KM_CAT_COUNT)
		var/list/cat_rows = L.rows[i]
		for(var/a in cat_rows)
			var/list/by_a = cat_rows[a]
			for(var/b in by_a)
				var/list/row = by_a[b]
				rows["[i]|[km_ledger_describe(a, b)]"] = row[KL_MS] + row[KL_MS_HI]
	return list(
		"cats" = cats,
		"rows" = rows,
		"window" = L.window_lo + L.window_hi,
		"post" = L.post_lo + L.post_hi,
		"idle" = L.idle_lo + L.idle_hi,
		"map" = L.map_lo + L.map_hi,
		"ticks" = L.ticks,
		"world_ticks" = L.world_ticks,
		"real" = REALTIMEOFDAY,
	)

/// What the ticks spent since `mark` (ledger_mark()), over `wall_ds` of real time: per category ms (largest first), the kernel's windows, BYOND's
/// time outside them and the map send, the ticks, and the 12 rows that grew most. "summary" is the one-line form the test log carries.
/datum/unit_test/region_evidence/proc/ledger_since(list/mark, wall_ds as num) as /list
	var/list/now = ledger_mark()
	var/list/names /*: list(list(text)) */ = km_ledger_names()
	var/list/cats_before = mark["cats"]
	var/list/cats_now = now["cats"]
	var/list/by_cat = list()
	for(var/i in 1 to KM_CAT_COUNT)
		var/ms = round(cats_now[i] - cats_before[i])
		if(ms > 0)
			by_cat[names[i][1]] = ms
	by_cat = sortTim(by_cat, GLOBAL_PROC_REF(cmp_numeric_dsc), associative = TRUE)
	var/list/rows_before = mark["rows"]
	var/list/rows_now = now["rows"]
	var/list/grew = list()
	for(var/key in rows_now)
		var/ms = round(rows_now[key] - rows_before[key])
		if(ms >= 5)
			grew[key] = ms
	grew = sortTim(grew, GLOBAL_PROC_REF(cmp_numeric_dsc), associative = TRUE)
	if(length(grew) > 12)
		grew.Cut(13)
	var/list/top = list()
	for(var/key in grew)
		var/i = text2num(copytext(key, 1, findtext(key, "|")))
		top += "[names[i][1]]: [copytext(key, findtext(key, "|") + 1)] [grew[key]] ms"
	var/list/report = list(
		"wall_ms" = round(wall_ds * 100),
		"kernel_window_ms" = round(now["window"] - mark["window"]),
		"after_kernel_ms" = round(now["post"] - mark["post"]),
		"ticks_kernel_skipped_ms" = round(now["idle"] - mark["idle"]),
		"map_send_ms" = round(now["map"] - mark["map"]),
		"kernel_ticks" = now["ticks"] - mark["ticks"],
		"world_ticks" = now["world_ticks"] - mark["world_ticks"],
		"by_category_ms" = by_cat,
		"top_rows" = top,
	)
	var/list/cat_text = list()
	for(var/key in by_cat)
		cat_text += "[key] [by_cat[key]]"
	report["summary"] = "wall [report["wall_ms"]] ms, [report["world_ticks"]] ticks ([report["kernel_ticks"]] closed by the kernel): kernel windows [report["kernel_window_ms"]] ms ([jointext(cat_text, ", ")]), after the kernel [report["after_kernel_ms"]] ms, ticks the kernel skipped [report["ticks_kernel_skipped_ms"]] ms, map send [report["map_send_ms"]] ms; grew most: [jointext(top, "; ")]"
	return report

/datum/unit_test/region_evidence/proc/take_product(datum/expedition_site/port) as /obj/item
	var/mob/living/simple_mob/humanoid/port_clerk/clerk = port.station_defense?.merchant
	for(var/obj/structure/port_display/rack as anything in clerk?.cases)
		for(var/obj/item/product in rack.goods)
			own_take_member(rack, nameof(rack.goods), product)
			return product
	return null

/// The survivors' state after a release, for a diff between the wipe and bulk retirement on the same seed.
/datum/unit_test/region_evidence/proc/survivors(cycle as num, z as num, datum/expedition_site/bystander, mob/living/body, obj/item/kit, list/held) as /list
	var/list/dump = list("cycle" = cycle, "z" = z)
	dump["body"] = list("live" = !QDELETED(body), "z_is_released" = body?.z == z, "on_turf" = isturf(body?.loc), "contents" = types_of(body?.contents))
	dump["kit"] = kit ? list("type" = "[kit.type]", "name" = kit.name, "live" = !QDELETED(kit), "with_body" = kit.loc == body, "contents" = types_of(kit.contents), "reagents" = kit.reagents?.total_volume) : null
	var/list/held_state = list("null" = 0, "deleted" = 0, "live" = 0)
	for(var/datum/thing as anything in held)
		if(isnull(thing))
			held_state["null"]++
		else if(QDELETED(thing))
			held_state["deleted"]++
		else
			held_state["live"]++
	dump["held_list"] = held_state
	var/list/registries = list()
	for(var/id in GLOB.registry_members)
		var/list/members = GLOB.registry_members[id]
		var/nulls = 0
		var/deleted = 0
		var/on_z = 0
		for(var/datum/m as anything in members)
			if(isnull(m))
				nulls++
			else if(!isdatum(m))
				continue
			else if(QDELETED(m))
				deleted++
			else if(isatom(m))
				var/atom/A = m
				if(A.z == z)
					on_z++
		registries[id] = list(length(members), nulls, deleted, on_z)
	dump["registries"] = registries
	dump["expedition"] = list("stations" = length(SSexpedition.stations), "sites" = length(SSexpedition.sites), "free_z" = SSexpedition.free_z?.Copy(), "teardown" = length(SSexpedition.teardown_z))
	dump["bystander"] = list("live" = !QDELETED(bystander), "registered" = SSexpedition.site_on_level(bystander.z_level) == bystander, "infrastructure" = length(bystander.station_materialization?.infrastructure), "doors" = length(bystander.station_materialization?.doors), "furnishings" = length(bystander.station_materialization?.furnishings), "crew" = length(bystander.station_defense?.agents), "till" = bystander.station_defense?.merchant?.till?.money)
	// The released level: what is left on it.
	var/area/space/space_area = generated_station_space_area()
	var/turfs = 0
	var/not_space = 0
	var/not_space_area = 0
	var/movables = 0
	for(var/turf/T as anything in block(locate(1, 1, z), locate(world.maxx, world.maxy, z)))
		turfs++
		if(!istype(T, /turf/space))
			not_space++
		if(T.loc != space_area)
			not_space_area++
		movables += length(T.contents)
	dump["level"] = list("turfs" = turfs, "not_space" = not_space, "not_space_area" = not_space_area, "movables" = movables)
	return dump

/// What a released station left in the engine's per-slot tables: handle slots still taken but naming nothing (a retirement's slots not
/// freed), slots naming a datum still on the level, reverse-index rows on `survivors` keyed by a slot that names nothing, and the sizes
/// of the slot-keyed and uid-keyed tables (they must not grow cycle over cycle).
/datum/unit_test/region_evidence/proc/audit_tables(z as num, list/survivors) as /list
	var/dangling = 0
	var/on_level = 0
	var/taken = 0
	var/list/slot_types = list() // type -> taken slots naming one: diffed across cycles, it names what a cycle leaves
	for(var/id in 1 to length(handle_data))
		if(!slot_taken(id))
			continue
		taken++
		var/datum/D = handle_data[id]
		if(D)
			slot_types[D.type] += 1
		if(isnull(D))
			if(isnull(handle_ta[id]))
				dangling++
			continue
		var/turf/T = isatom(D) ? get_turf(D) : null
		if(T?.z == z)
			on_level++
	var/stale_rows = 0
	for(var/datum/S as anything in survivors)
		if(!isdatum(S) || QDELETED(S))
			continue
		for(var/source_ref in S.refs_in)
			var/datum/source = slot_datum(source_ref)
			if(!source || QDELETED(source))
				stale_rows++
	var/lazy_rows = 0
	for(var/feature in GLOB.lazy_state_tables)
		var/alist/rows = GLOB.lazy_state_tables[feature]
		lazy_rows += length(rows)
	var/per_type_rows = 0
	for(var/key in GLOB.per_type_copies)
		var/alist/copies = GLOB.per_type_copies[key]
		per_type_rows += length(copies)
	return list("slot_types" = slot_types, "slots_taken" = taken, "slots_dangling" = dangling, "slots_on_level" = on_level, "stale_reverse_rows" = stale_rows, "lazy_state_rows" = lazy_rows, "per_type_rows" = per_type_rows, "capability_records" = length(GLOB.capability_runtime_records), "init_open" = length(init_open))

/// The slots of leak_types taken now that were not at the last call: per type, how many, and for the first `cap` of each the runtime's
/// account of who holds it (region_retire("why")) and its non-null vars. The first call only records.
/datum/unit_test/region_evidence/proc/leak_report(cap as num) as /list
	var/alist/now = alist()
	var/list/report = list()
	for(var/id in 1 to length(handle_data))
		if(!slot_taken(id))
			continue
		var/datum/D = handle_data[id]
		if(!D)
			continue
		var/kind
		for(var/T in leak_types)
			if(istype(D, T))
				kind = "[T]"
				break
		if(!kind)
			continue
		now[id] = TRUE
		if(!leak_seen || leak_seen[id])
			continue
		var/list/row = report[kind]
		if(!row)
			row = list("new" = 0, "seen" = list())
			report[kind] = row
		row["new"] += 1
		var/list/seen = row["seen"]
		if(length(seen) >= cap)
			continue
		var/list/fields = list()
		for(var/v in D.vars)
			var/value = D.get_var_by_name(v)
			if(isnull(value) || v == "vars" || v == "type" || v == "parent_type" || v == "tag")
				continue
			var/datum/held = isdatum(value) ? value : null
			fields += "[v]=[held ? "[held.type]" : (islist(value) ? "list([length(value)])" : "[value]")]"
			if(length(fields) >= 16)
				break
		seen += list(list("slot" = id, "why" = "[retire_call("why", D)]", "fields" = fields))
	var/first = isnull(leak_seen)
	leak_seen = now
	if(first)
		return list("recorded" = length(now))
	for(var/kind in report)
		var/list/row = report[kind]
		log_test("REGION LEAK [kind] +[row["new"]]")
		for(var/list/one as anything in row["seen"])
			log_test("REGION LEAK [kind] slot [one["slot"]]: [one["why"]] | [jointext(one["fields"], " ")]")
	return report

/// Every non-bare turf of level `z` and every movable on it (nested contents too, 4 deep): type, place and key vars, one line each, unsorted
/// (data/region-evidence/compare_builds.py compares two as multisets).
/datum/unit_test/region_evidence/proc/level_fingerprint(z as num) as text
	var/list/lines = list()
	for(var/turf/T as anything in block(locate(1, 1, z), locate(world.maxx, world.maxy, z)))
		var/list/held = contents_of(T)
		if(istype(T, /turf/space) && !length(held))
			continue
		lines += "[T.type] [T.x],[T.y] area=[T.loc?.type] dir=[T.dir] icon_state=[T.icon_state] density=[T.density]"
		fingerprint_contents(T, lines, 1)
	return jointext(lines, "\n")

/datum/unit_test/region_evidence/proc/fingerprint_contents(atom/holder, list/lines, depth as num) as null
	for(var/atom/movable/AM as anything in contents_of(holder))
		lines += "[AM.type] [AM.x],[AM.y] depth=[depth] name=[AM.name] dir=[AM.dir] icon_state=[AM.icon_state] anchored=[AM.anchored] density=[AM.density] layer=[AM.layer]"
		if(depth < 4)
			fingerprint_contents(AM, lines, depth + 1)

/datum/unit_test/region_evidence/proc/types_of(list/things) as /list
	. = list()
	for(var/atom/A in things)
		. += "[A.type]"

// ---- persist: phase 7, a port's region saved at its release and restored onto another level ----

/datum/unit_test/region_evidence/proc/evidence_persist() as null
	var/seed = param_num("region-evidence-seed", 4242)
	// region-evidence-difficulty=2 builds a medium port: two decks, saved and restored as one region.
	var/difficulty = param_num("region-evidence-difficulty", EXP_DIFF_LOW)
	var/name = "region_evidence_[seed]_d[difficulty]"
	var/list/report = list("name" = name, "persist" = SSexpedition.region_persist_refusal() || "on", "difficulty" = difficulty)
	var/datum/expedition_mission/mission = new /datum/expedition_mission/port/fuel(difficulty)
	var/list/result = list()
	SSexpedition.generate_site_async(mission, difficulty, null, null, null, list("seed" = seed), result)
	var/datum/expedition_site/A = result["site"]
	log_test("REGION BUILD [mission.type] seed=[seed] difficulty=[difficulty] levels=[json_encode(A?.deck_levels)]")
	TEST_ASSERT(A?.z_level, "The port was not built")
	var/datum/expedition_station/station = SSexpedition.station_of_level(A.z_level)
	var/list/levels = station.levels.Copy()
	report["levels"] = levels
	tick_for(param_num("region-evidence-ticks", 50))
	// A disconnected player's body aboard, carrying a product: a protected occupant, evacuated before anything is saved.
	var/turf/aboard = A.landing() || get_turf(A.station_defense?.merchant)
	var/mob/living/carbon/human/body = new(aboard)
	var/datum/mind/mind = new /datum/mind("region_evidence_persist_body")
	body.mind = mind
	var/obj/item/kit = take_product(A)
	kit?.forceMove(body)
	// The station as it will be saved: the body taken off first (the release would do it), then each deck's fingerprint.
	TEST_ASSERT(!length(SSexpedition.evacuate_levels(levels)), "The body could not be evacuated")
	var/list/before = station_fingerprint(levels)
	rustg_file_write(jointext(before, "\n"), "[out]/persist-saved.txt")
	report["saved_lines"] = length(before)
	report["saved_digest"] = rustg_hash_string(RUSTG_HASH_SHA256, jointext(sortList(before.Copy()), "\n"))
	var/started = REALTIMEOFDAY
	TEST_ASSERT(SSexpedition.release_site(A, "region evidence persist", FALSE, name), "The release was refused")
	report["save_asked"] = station.save_result
	var/waited = 0
	while(station.save_result == "queued" && waited < 600)
		sleep(1)
		waited++
	report["save"] = station.save_result
	report["save_answer_ds"] = REALTIMEOFDAY - started
	waited = 0
	while(!levels_pooled(levels) && waited < 3000)
		sleep(1 SECONDS)
		waited += 10
	report["pooled_after_ds"] = REALTIMEOFDAY - started
	report["retire_status"] = SSexpedition.region_retire_status(levels[1])
	report["body"] = list("live" = !QDELETED(body), "off_level" = !(get_z(body) in levels), "kit_with_body" = kit?.loc == body)
	log_test("REGION PERSIST save [name] of [json_encode(levels)]: [report["save"]] (answered after [report["save_answer_ds"]] ds, pooled after [report["pooled_after_ds"]] ds)")
	rustg_file_write(json_encode(report), "[out]/persist.json")
	if(copytext(report["save"], 1, 7) != "saved:")
		TEST_FAIL("The station's region was not saved: [report["save"]]")
		return
	// Restore onto other levels: the released levels are held out of the pool for the call, so the station takes others or grows the stack.
	SSexpedition.free_z -= levels
	var/datum/expedition_station/restored = SSexpedition.restore_station(name, length(levels))
	SSexpedition.free_z |= levels
	report["restore_asked"] = restored?.restore_result || "refused (see the world log)"
	TEST_ASSERT(restored, "The restore was refused before it reached the runtime")
	started = REALTIMEOFDAY
	waited = 0
	while(restored.restore_result == "queued" && waited < 600)
		sleep(1)
		waited++
	report["restore"] = restored.restore_result
	report["restore_answer_ds"] = REALTIMEOFDAY - started
	report["restored_state"] = restored.state_name(restored.state)
	var/list/rlevels = restored.levels?.Copy() || list()
	report["restored_levels"] = rlevels
	report["same_levels"] = json_encode(rlevels) == json_encode(levels)
	log_test("REGION PERSIST restore [name] onto [json_encode(rlevels)] (saved from [json_encode(levels)]): [report["restore"]]")
	rustg_file_write(json_encode(report), "[out]/persist.json")
	if(copytext(report["restore"], 1, 10) != "restored:")
		TEST_FAIL("The save was not restored: [report["restore"]]")
		return
	// The restored decks against the station as saved, as multisets of lines (coordinates are per level, decks by their index).
	var/list/after = station_fingerprint(rlevels)
	rustg_file_write(jointext(after, "\n"), "[out]/persist-restored.txt")
	report["restored_digest"] = rustg_hash_string(RUSTG_HASH_SHA256, jointext(sortList(after.Copy()), "\n"))
	var/list/only_saved = before.Copy()
	var/list/only_restored = list()
	for(var/line in after)
		var/at /*: num */ = only_saved.Find(line)
		if(at)
			only_saved.Cut(at, at + 1)
		else
			only_restored += line
	report["restored_lines"] = length(after)
	report["only_saved"] = length(only_saved)
	report["only_restored"] = length(only_restored)
	report["only_saved_first"] = only_saved.Copy(1, min(length(only_saved), 40) + 1)
	report["only_restored_first"] = only_restored.Copy(1, min(length(only_restored), 40) + 1)
	// The protected body was never part of the station: one body with that mind, off every level.
	var/bodies = 0
	for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if(H.mind == mind)
			bodies++
	report["bodies_with_mind"] = bodies
	// The DM's records of the restored station (not rebound by design yet).
	report["records"] = list("site_registered" = !isnull(SSexpedition.site_on_level(rlevels[1])), "station_of_level" = SSexpedition.station_of_level(rlevels[1]) == restored)
	rustg_file_write(json_encode(report), "[out]/persist.json")
	// The restored station ticks for a while: what its stale engine slots and native handles do.
	var/runtimes_before /*: num */ = GLOB.total_runtimes
	tick_for(param_num("region-evidence-ticks", 50))
	report["runtimes_while_restored_ticked"] = GLOB.total_runtimes - runtimes_before
	report["ended"] = SSexpedition.end_restored_station(restored, "region evidence done", TRUE)
	waited = 0
	while(report["ended"] && (restored in SSexpedition.stations) && waited < 600)
		sleep(1)
		waited++
	report["reclaimed"] = !(restored in SSexpedition.stations)
	TEST_ASSERT(report["ended"] && report["reclaimed"], "Inspection decks did not complete retirement")
	rustg_file_write(json_encode(report), "[out]/persist.json")
	log_test("REGION PERSIST [json_encode(report)]")
	body.mind = null
	qdel(kit)
	qdel(body)
	qdel(mind)
	TEST_ASSERT_EQUAL(bodies, 1, "The protected body was duplicated or lost by the save and restore")
	TEST_ASSERT(!length(only_saved) && !length(only_restored), "The restored decks differ from the station as saved: [length(only_saved)] lines only in the save, [length(only_restored)] only in the restore")

/// Every deck's fingerprint, each line prefixed with its deck number (the decks' order in `levels`).
/datum/unit_test/region_evidence/proc/station_fingerprint(list/levels) as /list
	. = list()
	for(var/i in 1 to length(levels))
		for(var/line in splittext(level_fingerprint(levels[i]), "\n"))
			. += "deck[i] [line]"

/datum/unit_test/region_evidence/proc/levels_pooled(list/levels) as num
	for(var/z in levels)
		if(!(z in SSexpedition.free_z) || SSexpedition.teardown_z["[z]"])
			return FALSE
	return TRUE

// ---- late: station tickets in flight while their station is released ----

/datum/unit_test/region_evidence/proc/evidence_late() as null
	var/seed = param_num("region-evidence-seed", 4242)
	var/datum/expedition_site/A = build_port(/datum/expedition_mission/port/fuel, seed)
	var/datum/expedition_site/B = build_port(/datum/expedition_mission/port/clinic, param_num("region-evidence-seed2", 777))
	TEST_ASSERT(A?.z_level && B?.z_level, "The ports were not built")
	release_site_at_teardown(B, "region evidence")
	var/z = A.z_level
	var/handle = RUNTIME_API("station_batch")
	var/list/report = list()
	// 1. Both stations' shifts in flight; A is released before the join.
	var/list/rows = list()
	var/list/roster = list()
	for(var/datum/expedition_site/port in list(A, B))
		COOLDOWN_RESET(port.station_defense, next_shift)
		port.station_defense.prepare_shift(rows, roster)
	var/list/a_rows = list()
	var/list/a_roster = list()
	var/list/b_rows = list()
	var/list/b_roster = list()
	for(var/i in 1 to length(rows))
		if(rows[i][1] == z)
			a_rows += list(rows[i])
			a_roster += roster[i]
		else
			b_rows += list(rows[i])
			b_roster += roster[i]
	var/list/a_before = crew_state(a_roster)
	var/ticket_a = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), a_rows, TRUE)
	var/ticket_b = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), b_rows, TRUE)
	var/ticket_mixed = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), rows, TRUE)
	TEST_ASSERT(SSexpedition.release_site(A, "region evidence late tickets"), "Release refused")
	var/list/got_a = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), ticket_a)
	var/list/got_b = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), ticket_b)
	var/list/got_mixed = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), ticket_mixed)
	report["a_rows"] = length(a_rows)
	report["b_rows"] = length(b_rows)
	report["a_join"] = isnull(got_a) ? "null" : "published [length(got_a)]"
	report["b_join"] = isnull(got_b) ? "null" : "published [length(got_b)]"
	report["mixed_join"] = isnull(got_mixed) ? "null" : "published [length(got_mixed)]"
	report["a_crew_unchanged"] = json_encode(crew_state(a_roster)) == json_encode(a_before)
	log_test("REGION LATE release with tickets in flight: a=[report["a_join"]] b=[report["b_join"]] mixed=[report["mixed_join"]] a_crew_unchanged=[report["a_crew_unchanged"]]")
	// 2. A ticket of the released station submitted after the release, joined in a later tick.
	var/list/late_rows = list()
	for(var/list/row in a_rows)
		late_rows += list(row.Copy())
	var/ticket_late = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), late_rows, TRUE)
	sleep(1)
	var/list/got_late = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), ticket_late)
	report["after_release_join"] = isnull(got_late) ? "null" : "published [length(got_late)]"
	report["after_release_ticket"] = ticket_late || 0
	var/epoch_handle = RUNTIME_API("station_epoch")
	report["closed_at_release"] = RUSTG_CALL(epoch_handle)(z, "closed")
	// 3. The level's next occupant: the same seed once the level is pooled; its own shift runs and matches serial.
	var/waited = 0
	while(!((z in SSexpedition.free_z) && !SSexpedition.teardown_z["[z]"]) && waited < 3000)
		sleep(1 SECONDS)
		waited += 10
	report["pooled_after_ds"] = waited
	var/datum/expedition_site/C = build_port(/datum/expedition_mission/port/fuel, seed)
	TEST_ASSERT(C?.z_level, "The next occupant was not built")
	release_site_at_teardown(C, "region evidence")
	report["next_z"] = C.z_level
	report["next_same_level"] = C.z_level == z
	var/list/c_rows = list()
	var/list/c_roster = list()
	COOLDOWN_RESET(C.station_defense, next_shift)
	C.station_defense.prepare_shift(c_rows, c_roster)
	var/list/c_before = crew_state(c_roster)
	var/list/serial = list()
	for(var/i in 1 to length(c_rows))
		serial += expedition_crew_tick(arglist(c_rows[i]))
	var/list/c_expected = crew_state(c_roster)
	restore_crew(c_roster, c_before)
	var/ticket_c = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), c_rows, TRUE)
	var/list/got_c = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), ticket_c)
	report["next_join"] = isnull(got_c) ? "null" : "published [length(got_c)]"
	report["next_matches_serial"] = !isnull(got_c) && json_encode(got_c) == json_encode(serial) && json_encode(crew_state(c_roster)) == json_encode(c_expected)
	report["next_rows"] = length(c_rows)
	rustg_file_write(json_encode(report), "[out]/late.json")
	log_test("REGION LATE [json_encode(report)]")
	TEST_ASSERT(isnull(got_a) && isnull(got_mixed), "A ticket of a released station published")
	TEST_ASSERT(isnull(got_late) && !ticket_late, "A ticket submitted after the release was accepted")
	TEST_ASSERT(report["next_matches_serial"], "The level's next occupant did not match serial execution")

/datum/unit_test/region_evidence/proc/crew_state(list/roster) as /list
	. = list()
	for(var/datum/generated_station_defender_agent/member as anything in roster)
		if(!member)
			. += list(null)
			continue
		. += list(list(member.hunger, member.fatigue, member.trust, member.evacuating, member.announce_break, member.announce_evac))

/datum/unit_test/region_evidence/proc/restore_crew(list/roster, list/state) as null
	for(var/i in 1 to length(roster))
		var/datum/generated_station_defender_agent/member = roster[i]
		member.hunger = state[i][1]
		member.fatigue = state[i][2]
		member.trust = state[i][3]
		member.evacuating = state[i][4]
		member.announce_break = state[i][5]
		member.announce_evac = state[i][6]
