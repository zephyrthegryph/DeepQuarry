GLOBAL_LIST_EMPTY(d7_endings)

/obj/item/pen/fixture_d7_delete_probe
CAPABILITIES(/obj/item/pen/fixture_d7_delete_probe)
	on_ending(PROC_REF(record_admin_ending))
/obj/item/pen/fixture_d7_delete_probe/proc/record_admin_ending(cause, datum/by) as null
	GLOB.d7_endings += list(list(cause, by))

/datum/unit_test/d7_sdql_delete/Run()
	set_global(nameof(GLOB.coalesce_runs), GLOB.coalesce_runs)
	set_global(nameof(GLOB.d7_endings), list())
	test_driver_begin()
	var/mob/living/carbon/human/actor = allocate(/mob/living/carbon/human, test_floor())
	var/obj/item/pen/fixture_d7_delete_probe/target = allocate(/obj/item/pen/fixture_d7_delete_probe, actor)
	var/obj/item/pen/untouched = allocate(/obj/item/pen, actor)
	var/datum/SDQL_parser/parser = allocate(/datum/SDQL_parser, SDQL2_tokenize("DELETE /obj/item/pen/fixture_d7_delete_probe FROM usr.contents", actor))
	var/list/tree = parser.parse(actor)
	TEST_ASSERT(!parser.error, "The real parser accepts a bounded inventory deletion query")
	var/datum/SDQL2_query/defaults = allocate(/datum/SDQL2_query, list())
	var/datum/SDQL2_query/query = allocate(/datum/SDQL2_query, tree, FALSE, TRUE, defaults.options, FALSE, actor)
	query.admin_run(actor)
	TEST_ASSERT(run_until(CALLBACK(src, PROC_REF(query_finished), query)), "The actual yielding deletion query finishes")
	TEST_ASSERT(QDELETED(target), "The matched real item is deleted")
	TEST_ASSERT(!QDELETED(untouched), "An unmatched item stays alive")
	TEST_ASSERT_EQUAL(untouched.loc, actor, "Deletion does not move unmatched inventory")
	TEST_ASSERT_EQUAL(length(GLOB.d7_endings), 1, "The matched item ends once")
	var/list/ending = GLOB.d7_endings[1]
	TEST_ASSERT_EQUAL(ending[1], END_ENGINE, "Administrative deletion preserves qdel's original engine cause")
	TEST_ASSERT_NULL(ending[2], "Administrative deletion preserves the original unassigned ending source")

/datum/unit_test/d7_sdql_delete/proc/query_finished(datum/SDQL2_query/query) as num
	return !QDELETED(query) && query.finished

/// Real input/menu projection of the static table's formerly interleaved bindings.
/datum/unit_test/silicon/d7_vending_input_order

/datum/unit_test/silicon/d7_vending_input_order/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = make_human(T)
	var/mob/living/silicon/robot/R = make_borg(T)
	var/mob/living/silicon/ai/AI = make_ai(T)
	AI.forceMove(T)
	var/obj/machinery/vending/nifsoft_shop/V = allocate(/obj/machinery/vending/nifsoft_shop, T)
	TEST_ASSERT(V.has_logs, "The actual NIF vendor really offers its log route")
	for(var/mob/actor in list(H, R, AI))
		var/datum/op_resolution/resolution = op_resolve(actor, V, null, ORIGIN_CLICK, actor_authority(actor), GESTURE_CLICK)
		var/list/click_keys = list()
		for(var/datum/op_cand/C as anything in op_resolution_matches(resolution))
			click_keys += C.oplan.key
		TEST_ASSERT(!("drag_buckle" in click_keys), "A plain click never includes the drag binding")
		if("check_logs" in click_keys)
			TEST_ASSERT(click_keys.Find("ui_open") && click_keys.Find("ui_open") < click_keys.Find("check_logs"), "A matching log click remains below opening the window")
		var/list/menu_keys = list()
		var/list/hidden = list()
		for(var/list/row as anything in op_menu(actor, V, null, hidden))
			menu_keys += row["key"]
		if(actor_authority(actor) & AUTH_PHYSICAL)
			TEST_ASSERT("ui_open" in menu_keys, "Each actor at the vendor retains the vendor window menu row")
		else
			// The vendor's window is physical only (vending.dm extends ui_open with req_on_authority(AUTH_PHYSICAL)): a remote actor's Menu hides it
			// as a row that can never apply to who it is (FAILS_HIDDEN), rather than greying it.
			var/hidden_by = null
			for(var/list/hid as anything in hidden)
				if(hid["key"] == "ui_open")
					hidden_by = hid["hidden_by"]
			TEST_ASSERT(!("ui_open" in menu_keys) && hidden_by == "req_on_authority", "A remote actor's Menu hides the physical-only vendor window ([actor.type]: [hidden_by])")
		if("check_logs" in menu_keys)
			TEST_ASSERT(menu_keys.Find("ui_open") < menu_keys.Find("check_logs"), "The real log menu row remains below opening the window")
		if(actor == H)
			TEST_ASSERT("check_logs" in click_keys, "The human's actual plain click includes the log fallback")
			TEST_ASSERT("check_logs" in menu_keys, "The real human menu includes the existing log row")
