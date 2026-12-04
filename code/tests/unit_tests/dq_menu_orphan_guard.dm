// The orphan guard of the right-click popup's removal (phase 4): the popup listed every op a pick by key could reach, so an op whose only input was a
// plain menu() could be found there. With the popup gone such an op is reached only from the shift-click Inspect tab's Actions list. That is right for
// some ops (a rare setting, a second action of a type whose Alt-click is taken, a medical action on a body row) and wrong for the rest, so an op whose
// only player input is a plain menu() must say which it is: menu(inspect_only = TRUE) (the Inspect actions are its home on purpose) or menu(by_key = TRUE)
// (the game's own input names it by key: a container window's button, a HUD button, a right click). Anything else fails here, with the op's line.
// No baseline: every block type's table is built without an instance (table_of_type(), as dq_declare_every_block_compiles does) and every op read.

/// The player inputs a plan has besides a plain menu(): a list of texts (empty: none). `named_by_input` holds the op keys an input entry of the type
/// (click_on(), double_click_on(), drag_onto(), hover()) names as its handler.
/proc/dq_menu_op_inputs(datum/op_plan/P, list/named_by_input)
	. = list()
	if(named_by_input[P.key])
		. += "an input entry names it"
	for(var/datum/entry/part/bind/B as anything in P.bindings)
		switch(B.bind_kind)
			if(BIND_AI)
				continue // an AI controller or a script, no player
			if(BIND_MENU)
				if(B.args?["hint_tool"])
					continue // no input of its own: the hint of its tool() line
				if(istext(B.args?["button"]) || istext(B.args?["bind"]))
					. += "an ability button or keybinding"
				else if(length(op_answers(P, B)))
					. += "an intent (answers())"
			else
				. += B.bind_kind

/// Which opt-ins a plan's menu() bindings write: list("inspect_only" = TRUE, "by_key" = TRUE) as set.
/proc/dq_menu_op_opt_ins(datum/op_plan/P)
	. = list()
	for(var/datum/entry/part/bind/B as anything in P.bindings)
		if(B.bind_kind != BIND_MENU)
			continue
		if(B.args?["inspect_only"])
			.["inspect_only"] = TRUE
		if(B.args?["by_key"])
			.["by_key"] = TRUE

/datum/unit_test/dq_menu_orphan_guard

/datum/unit_test/dq_menu_orphan_guard/Run()
	var/started = REALTIMEOFDAY
	var/list/old_capture = GLOB.declare_report_capture
	GLOB.declare_report_capture = list() // a table that reports while it builds is dq_declare_every_block_compiles' failure, not this one's
	var/list/orphans = list()
	var/list/stale = list()
	var/list/inspect_only = list()
	var/list/by_key = list()
	var/list/seen = list()
	var/tables = 0
	var/menu_ops = 0
	var/fixtures = 0
	for(var/type in declared_block_types())
		var/datum/type_table/T = table_of_type(type)
		if(!T)
			continue
		var/datum/op_index/index = op_index_of_table(T)
		if(!length(index?.ordered))
			continue
		tables++
		var/list/named_by_input = list()
		for(var/datum/centry/C as anything in T.items)
			var/datum/entry/E = C.item
			if(istype(E) && E.kind == ENTRY_INPUT && istext(E.args?["handler"]))
				named_by_input[E.args["handler"]] = TRUE
		for(var/datum/op_plan/P as anything in index.ordered)
			var/has_menu = FALSE
			for(var/datum/entry/part/bind/B as anything in P.bindings)
				if(B.bind_kind == BIND_MENU)
					has_menu = TRUE
					break
			if(!has_menu)
				continue
			// The tests' own fixtures (this file's probe, the menu applicability probe) declare plain menu() ops on purpose: the guard is about the game.
			if(findtext(P.origin, "code/tests/"))
				fixtures++
				continue
			// One verdict per declaration and its inputs: an op inherited by a thousand subtypes is read once, but a subtype that adds an input entry
			// naming it (or re-declares its inputs) is read again.
			var/list/inputs = dq_menu_op_inputs(P, named_by_input)
			var/list/opt_ins = dq_menu_op_opt_ins(P)
			var/verdict_key = "[P.origin]|[P.key]|[length(inputs) ? "in" : "none"]|[jointext(opt_ins, ",")]"
			if(seen[verdict_key])
				continue
			seen[verdict_key] = TRUE
			menu_ops++
			var/where = "[type] \"[P.key]\" ([P.label || "no label"], [P.origin])"
			if(length(inputs))
				if(length(opt_ins))
					stale[where] = "[jointext(opt_ins, " and ")] beside [jointext(inputs, ", ")]"
				continue
			if(opt_ins["inspect_only"])
				inspect_only[where] = TRUE
			else if(opt_ins["by_key"])
				by_key[where] = TRUE
			else
				orphans[where] = TRUE
	GLOB.declare_report_capture = old_capture
	log_test("dq_menu_orphan_guard: read [menu_ops] menu() ops in [tables] tables in [(REALTIMEOFDAY - started) / 10] s ([fixtures] test fixture ops skipped): [length(inspect_only)] Inspect-only, [length(by_key)] picked by key, [length(orphans)] orphaned, [length(stale)] stale opt-ins")
	for(var/where in inspect_only)
		log_test("MENU INSPECT-ONLY|[where]")
	for(var/where in by_key)
		log_test("MENU BY-KEY|[where]")
	TEST_ASSERT(menu_ops > 0, "the tables hold menu() ops to read")
	TEST_ASSERT(fixtures > 0, "the test fixtures are told apart by where they are declared (P.origin names the file)")
	for(var/where in orphans)
		TEST_FAIL("[where]: its only player input is a plain menu(), which only the Inspect tab's actions reach now. Give it an input (menu(button =) on its own mob or a carried item, answers(INTENT_X) for the Alt-click, gesture(GESTURE_DRAG) for a drag, gesture(GESTURE_ALT_RIGHT), a ui_act() window button), or write menu(inspect_only = TRUE) when the Inspect actions are its home, or menu(by_key = TRUE) when the game's own input picks it by key")
	for(var/where in stale)
		TEST_FAIL("[where]: [stale[where]]: the opt-in is for an op with no other input; delete it")

/// The guard itself: an op with only a plain menu() is an orphan, the two opt-ins and a real input each clear it, and an opt-in beside a real input is stale.
/obj/dq_orphan_probe

CAPABILITIES(/obj/dq_orphan_probe)
	op("orphan", menu(), label("Orphan"), then(PROC_REF(probe_done)))
	op("home", menu(inspect_only = TRUE), label("Home"), then(PROC_REF(probe_done)))
	op("keyed", menu(by_key = TRUE), label("Keyed"), then(PROC_REF(probe_done)))
	op("alt", menu(), answers(INTENT_TOGGLE), label("Alt"), then(PROC_REF(probe_done)))
	op("clicked", inputs(hand(), menu()), label("Clicked"), then(PROC_REF(probe_done)))
	op("named", menu(), label("Named"), then(PROC_REF(probe_done)))
	op("stale", inputs(hand(), menu(inspect_only = TRUE)), label("Stale"), then(PROC_REF(probe_done)))
	op("hinted", inputs(tool(TOOL_WELDER), menu(hint_tool = TRUE)), label("Hinted"), then(PROC_REF(probe_done)))
	op("scripted", inputs(ai(), menu()), label("Scripted"), then(PROC_REF(probe_done)))
	double_click_on("named")

/obj/dq_orphan_probe/proc/probe_done(datum/act/op/A)
	return OP_OK

/datum/unit_test/dq_menu_orphan_guard_probe

/datum/unit_test/dq_menu_orphan_guard_probe/Run()
	var/datum/type_table/T = table_of_type(/obj/dq_orphan_probe)
	TEST_ASSERT_NOTNULL(T, "the probe has a table")
	var/list/named_by_input = list()
	for(var/datum/centry/C as anything in T.items)
		var/datum/entry/E = C.item
		if(istype(E) && E.kind == ENTRY_INPUT && istext(E.args?["handler"]))
			named_by_input[E.args["handler"]] = TRUE
	var/datum/op_index/index = op_index_of_table(T)
	var/list/want_inputs = list("orphan" = FALSE, "home" = FALSE, "keyed" = FALSE, "alt" = TRUE, "clicked" = TRUE, "named" = TRUE, "stale" = TRUE, "hinted" = TRUE, "scripted" = FALSE)
	for(var/key in want_inputs)
		var/datum/op_plan/P = index.by_key[key]
		TEST_ASSERT_NOTNULL(P, "the probe declares [key]")
		if(!P)
			continue
		var/list/inputs = dq_menu_op_inputs(P, named_by_input)
		TEST_ASSERT_EQUAL(length(inputs) ? TRUE : FALSE, want_inputs[key], "[key] has an input of its own: [json_encode(inputs)]")
	TEST_ASSERT(dq_menu_op_opt_ins(index.by_key["home"])["inspect_only"], "inspect_only is read off the menu() binding")
	TEST_ASSERT(dq_menu_op_opt_ins(index.by_key["keyed"])["by_key"], "by_key is read off the menu() binding")
	TEST_ASSERT(!length(dq_menu_op_opt_ins(index.by_key["orphan"])), "a plain menu() opts in to nothing")
	TEST_ASSERT(dq_menu_op_opt_ins(index.by_key["stale"])["inspect_only"], "an opt-in beside a click is still read (and so caught as stale)")
	// the opt-ins change nothing else: the Inspect-only op is listed and runs by key like any menu() op
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/dq_orphan_probe/probe = allocate(/obj/dq_orphan_probe, run_loc_floor_bottom_left)
	var/listed = FALSE
	for(var/list/row as anything in op_menu(H, probe, null))
		if(row["key"] == "home")
			listed = TRUE
	TEST_ASSERT(listed, "an Inspect-only op is among the Inspect actions")
	var/datum/op_result/R = perform_op(H, probe, "keyed", null, ORIGIN_MENU)
	TEST_ASSERT(test_op_committed(R), "a by-key op runs by key: [R?.outcome] [R?.reason]")
