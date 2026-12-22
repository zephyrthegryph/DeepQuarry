// Trust-boundary fixes from the 2026-11-30 review: values and ids a client supplies are checked against what the server knows.

// ---------------------------------------------------------------- circuit printer uploads

/// An uploaded assembly's size class is a whole number from tiny to huge; a negative or huge one would credit metal when costed.
/datum/unit_test/review_circuit_size_class_is_validated

/datum/unit_test/review_circuit_size_class_is_validated/Run()
	TEST_ASSERT_EQUAL(circuit_json_size_class(null), ITEMSIZE_SMALL, "none named: small")
	TEST_ASSERT_EQUAL(circuit_json_size_class(ITEMSIZE_LARGE), ITEMSIZE_LARGE, "a real class stands")
	TEST_ASSERT_NULL(circuit_json_size_class(-100000), "a negative one is refused")
	TEST_ASSERT_NULL(circuit_json_size_class(0), "zero is refused")
	TEST_ASSERT_NULL(circuit_json_size_class(ITEMSIZE_HUGE + 1), "past huge is refused")
	TEST_ASSERT_NULL(circuit_json_size_class(2.5), "a fraction is refused")
	TEST_ASSERT_NULL(circuit_json_size_class("3"), "text is refused")
	TEST_ASSERT_NULL(circuit_json_size_class(list(3)), "a list is refused")
	TEST_ASSERT_NULL(circuit_json_size_class(INFINITY), "infinity is refused")
	TEST_ASSERT(circuit_json_index_ok(1) && circuit_json_index_ok(8), "pin indexes in range stand")
	TEST_ASSERT(!circuit_json_index_ok(0) && !circuit_json_index_ok(-1) && !circuit_json_index_ok(1.5) && !circuit_json_index_ok("2") && !circuit_json_index_ok(100000), "others are refused")
	TEST_ASSERT(circuit_json_position_ok(50) && !circuit_json_position_ok(1e9) && !circuit_json_position_ok("50"), "positions are bounded numbers")

/// The printer refuses the upload where it reads it, so no metal is credited and nothing is built.
/datum/unit_test/review_circuit_upload_with_bad_size_is_refused

/datum/unit_test/review_circuit_upload_with_bad_size_is_refused/Run()
	var/obj/item/integrated_circuit_printer/printer = allocate(/obj/item/integrated_circuit_printer, run_loc_floor_bottom_left)
	var/list/good = list("components" = list(list("t" = "x", "i" = 1)), "w_class" = ITEMSIZE_NORMAL)
	TEST_ASSERT_NOTNULL(printer.deserialize_electronic_assembly(json_encode(good)), "a real size class deserializes")
	var/list/bad = list("components" = list(list("t" = "x", "i" = 1)), "w_class" = -100000)
	TEST_ASSERT_NULL(printer.deserialize_electronic_assembly(json_encode(bad)), "a negative one is refused at deserialize")
	bad["w_class"] = "lots"
	TEST_ASSERT_NULL(printer.deserialize_electronic_assembly(json_encode(bad)), "a non-number is refused at deserialize")
	var/metal_before = printer.metal
	printer.import_circuit(null, json_encode(list("components" = list(list("t" = "x", "i" = 1)), "w_class" = -100000, "assembly" = 1)))
	TEST_ASSERT_EQUAL(printer.metal, metal_before, "and the import credits no metal")

// ---------------------------------------------------------------- ghost trap offers

/// Only a ghost that request_player() offered a mob to may take that mob, and the offer lapses.
/datum/unit_test/review_ghost_trap_answers_need_an_offer

/datum/unit_test/review_ghost_trap_answers_need_an_offer/Run()
	test_driver_begin()
	var/datum/ghosttrap/trap = allocate(/datum/ghosttrap)
	var/mob/living/carbon/human/target = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/mob/living/carbon/human/other_target = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/mob/observer/dead/ghost = allocate(/mob/observer/dead, run_loc_floor_bottom_left)
	var/mob/observer/dead/other_ghost = allocate(/mob/observer/dead, run_loc_floor_bottom_left)
	TEST_ASSERT(!trap.offer_open(target, ghost), "nothing was offered yet")
	trap.offer_record(target, ghost)
	TEST_ASSERT(trap.offer_open(target, ghost), "the offered ghost may answer for the mob it was offered")
	TEST_ASSERT(!trap.offer_open(other_target, ghost), "not for another mob")
	TEST_ASSERT(!trap.offer_open(target, other_ghost), "and another ghost may not answer it")
	test_time(GHOSTTRAP_OFFER_LIFETIME + 1 SECOND)
	TEST_ASSERT(!trap.offer_open(target, ghost), "a lapsed offer is closed")
	trap.offers_prune()
	TEST_ASSERT_NULL(trap.offers, "and pruned")
	trap.offer_record(target, ghost)
	trap.offers_clear(target)
	TEST_ASSERT(!trap.offer_open(target, ghost), "a mob that has a player withdraws its offers")
	test_driver_end()

// ---------------------------------------------------------------- the topic rate classes

/// A client picks its window id, so only the server's own facts earn the stat panel's budget or the chunk exemption.
/datum/unit_test/review_topic_rate_class_ignores_client_claims

/datum/unit_test/review_topic_rate_class_ignores_client_claims/Run()
	var/panel_id = "tgui-window-3"
	TEST_ASSERT_EQUAL(topic_rate_class_of(list("tgui" = 1, "window_id" = "statbrowser", "type" = "Set-Tab"), panel_id, FALSE), TOPIC_RATE_NORMAL, "a claimed 'statbrowser' window id earns nothing")
	TEST_ASSERT_EQUAL(topic_rate_class_of(list("window_id" = "statbrowser", "action" = "x"), panel_id, FALSE), TOPIC_RATE_NORMAL, "nor does any href that merely carries the key")
	TEST_ASSERT_EQUAL(topic_rate_class_of(list("tgui" = 1, "window_id" = panel_id, "type" = "Set-Tab"), panel_id, TRUE), TOPIC_RATE_STAT_PANEL, "the client's own stat panel window, a message it sends: its own budget")
	TEST_ASSERT_EQUAL(topic_rate_class_of(list("tgui" = 1, "window_id" = panel_id, "type" = "act"), panel_id, TRUE), TOPIC_RATE_NORMAL, "a type the panel never sends: the normal budget")
	TEST_ASSERT_EQUAL(topic_rate_class_of(list("tgui" = 1, "window_id" = "tgui-window-1", "type" = "Set-Tab"), panel_id, TRUE), TOPIC_RATE_NORMAL, "the panel's types in another window: the normal budget")
	TEST_ASSERT_EQUAL(topic_rate_class_of(list("tgui" = 1, "window_id" = "tgui-window-1", "type" = "Set-Tab"), null, TRUE), TOPIC_RATE_NORMAL, "a client with no stat panel has none to claim")
	TEST_ASSERT_EQUAL(topic_rate_class_of(list("tgui" = 1, "window_id" = "tgui-window-1", "type" = "payloadChunk"), panel_id, TRUE), TOPIC_RATE_CHUNK, "a chunk for a real window is metered by the window and the client")
	TEST_ASSERT_EQUAL(topic_rate_class_of(list("tgui" = 1, "window_id" = "nowhere", "type" = "payloadChunk"), panel_id, FALSE), TOPIC_RATE_NORMAL, "a chunk for no window is not exempt")
	var/list/message = list("tgui" = 1, "window_id" = "browseroutput", "type" = "col/msg", "payload" = json_encode(list("wid" = panel_id, "type" = "Send-Tabs")))
	TEST_ASSERT_EQUAL(topic_rate_class_of(message, panel_id, TRUE, TRUE), TOPIC_RATE_STAT_PANEL, "a docked stat panel uses its own budget")
	TEST_ASSERT_EQUAL(topic_rate_class_of(message, panel_id, TRUE, FALSE), TOPIC_RATE_NORMAL, "a different host cannot claim the column")
	TEST_ASSERT_EQUAL(topic_rate_class_of(message, "other", TRUE, TRUE), TOPIC_RATE_NORMAL, "a different child cannot claim the stat panel")
	message["payload"] = json_encode(list("wid" = panel_id, "type" = "act/ready"))
	TEST_ASSERT_EQUAL(topic_rate_class_of(message, panel_id, TRUE, TRUE), TOPIC_RATE_NORMAL, "actions keep the normal budget")
	message["payload"] = "invalid"
	TEST_ASSERT_EQUAL(topic_rate_class_of(message, panel_id, TRUE, TRUE), TOPIC_RATE_NORMAL, "invalid envelopes stay on the normal path")
	message["type"] = "col/page"
	message["payload"] = json_encode(list("type" = "WM-Error"))
	TEST_ASSERT_EQUAL(topic_rate_class_of(message, panel_id, TRUE, TRUE), TOPIC_RATE_STAT_PANEL, "page startup logs do not consume clicks")
	TEST_ASSERT_EQUAL(topic_rate_class_of(message, panel_id, FALSE, FALSE), TOPIC_RATE_NORMAL, "unknown windows cannot claim the panel budget")

// ---------------------------------------------------------------- modals

/// An answer names the modal it answers; one that was replaced since the client drew it does not land on the new question.
/datum/unit_test/gap/review_modal_answer_names_its_modal

/datum/unit_test/gap/review_modal_answer_names_its_modal/run_gap()
	var/mob/living/carbon/human/H = person()
	var/obj/gap_window/W = allocate(/obj/gap_window, run_loc_floor_bottom_left)
	test_ui(H, W, OP_UI_MODAL_OPEN, list("id" = "note"))
	tgui_modal_window_answer(W, H, "elsewhere", "hello")
	TEST_ASSERT(!length(W.log), "an answer naming another modal ran nothing")
	TEST_ASSERT_NOTNULL(tgui_modal_data(W), "and left the question open")
	test_ui(H, W, OP_UI_MODAL_OPEN, list("id" = "confirm")) // replaces the first
	tgui_modal_window_answer(W, H, "note", "late")
	TEST_ASSERT(!length(W.log), "a late answer to the replaced question did not answer the new one")
	TEST_ASSERT_EQUAL(tgui_modal_data(W)?["id"], "confirm", "which is still open")
	tgui_modal_window_close(W, H, "note")
	TEST_ASSERT_EQUAL(tgui_modal_data(W)?["id"], "confirm", "nor did a late close of the old one end it")
	tgui_modal_window_answer(W, H, "confirm", "1")
	TEST_ASSERT_EQUAL(W.log_text(), "confirmed:1", "the right id answers it")

/// Only the one a question is put to may answer or cancel it, though other viewers share the window.
/datum/unit_test/gap/review_modal_answer_needs_the_answerer

/datum/unit_test/gap/review_modal_answer_needs_the_answerer/run_gap()
	var/mob/living/carbon/human/asked = person()
	var/mob/living/carbon/human/bystander = person()
	var/obj/gap_window/W = allocate(/obj/gap_window, run_loc_floor_bottom_left)
	test_ui(asked, W, OP_UI_MODAL_OPEN, list("id" = "note"))
	tgui_modal_window_answer(W, bystander, "note", "hijacked")
	TEST_ASSERT(!length(W.log), "another viewer's answer ran nothing")
	tgui_modal_window_close(W, bystander, "note")
	TEST_ASSERT_NOTNULL(tgui_modal_data(W), "and another viewer cannot cancel it")
	tgui_modal_window_answer(W, asked, "note", "mine")
	TEST_ASSERT_EQUAL(W.log_text(), "note:mine", "the one asked answers")

// ---------------------------------------------------------------- reads and prompts

/datum/sql_view_probe

/datum/sql_view_probe/proc/arrived(list/result, error as text, key) as null
	return

/// A read with no callback, or one whose arguments went missing (so the callback landed in their place), is refused where it is made.
/datum/unit_test/review_sql_view_refuses_a_missing_argument

/datum/unit_test/review_sql_view_refuses_a_missing_argument/Run()
	var/datum/sql_view_probe/probe = allocate(/datum/sql_view_probe)
	var/reported = 0
	try
		sql_view(probe, "k", "SELECT 1", TYPE_PROC_REF(/datum/sql_view_probe, arrived)) // the arguments left out: the callback is in their place
	catch(var/exception/misplaced)
		reported++
		TEST_ASSERT(findtext(misplaced.name, "arguments"), "the report names the arguments: [misplaced.name]")
	try
		sql_ask(probe, "SELECT 1", null, null)
	catch(var/exception/missing)
		reported++
		TEST_ASSERT(findtext(missing.name, "callback"), "the report names the callback: [missing.name]")
	TEST_ASSERT_EQUAL(reported, 2, "each call reports a runtime instead of dropping its answer")
	TEST_ASSERT_EQUAL(io_job_count(/datum/io_backend/sql), 0, "and starts no job")

/// An arg() with among = reaches its source for every kind of value a client can send.
/datum/among_probe
	var/list/resolved

/datum/among_probe/op_topic_resolve_ref(raw, wanted /*: path */, source)
	LAZYADD(resolved, "[raw]")
	return null

/datum/unit_test/review_among_holds_for_numbers

/datum/unit_test/review_among_holds_for_numbers/Run()
	var/datum/among_probe/holder = allocate(/datum/among_probe)
	var/datum/entry/part/ui_arg/declared = arg("who", schema_ref(/mob), among = TOPIC_IN_MOBS)
	var/list/values = list()
	TEST_ASSERT_NOTNULL(op_validate_args(list(declared), holder, list("who" = 12345), values), "a handle number names nothing among the mobs: refused")
	TEST_ASSERT_EQUAL(jointext(holder.resolved, ","), "12345", "it was looked up in the source, not resolved anywhere")
	TEST_ASSERT_NOTNULL(op_validate_args(list(declared), holder, list("who" = list(1, 2)), values), "a list is refused outright")
	TEST_ASSERT_EQUAL(length(holder.resolved), 1, "without reaching the source")

/// A number a player sends is finite.
/datum/unit_test/review_numbers_from_players_are_finite

/datum/unit_test/review_numbers_from_players_are_finite/Run()
	var/datum/among_probe/holder = allocate(/datum/among_probe)
	var/datum/entry/part/ui_arg/declared = arg("n", num())
	var/list/values = list()
	TEST_ASSERT_NOTNULL(op_validate_args(list(declared), holder, list("n" = INFINITY), values), "infinity is refused")
	TEST_ASSERT_NOTNULL(op_validate_args(list(declared), holder, list("n" = -INFINITY), values), "negative infinity is refused")
	TEST_ASSERT_NULL(op_validate_args(list(declared), holder, list("n" = 5), values), "a plain number stands")
	var/datum/prompt/number/asked = allocate(/datum/prompt/number)
	TEST_ASSERT_NULL(asked.normalize(INFINITY), "a number prompt takes no infinity")
	var/not_a_number = INFINITY - INFINITY
	if(not_a_number != not_a_number)
		TEST_ASSERT_NULL(asked.normalize(not_a_number), "nor NaN")
	TEST_ASSERT_NOTNULL(asked.refusal(asked.normalize(INFINITY)), "an answer that normalised to nothing is refused")
	TEST_ASSERT_EQUAL(asked.normalize("7"), 7, "a plain answer stands")

// ---------------------------------------------------------------- admin tokens

/datum/unit_test/review_admin_tokens_are_long_unique_and_compared_whole

/datum/unit_test/review_admin_tokens_are_long_unique_and_compared_whole/Run()
	var/a = GenerateToken("one")
	var/b = GenerateToken("one")
	TEST_ASSERT_EQUAL(length(a), 64, "a token is 64 characters")
	TEST_ASSERT(a != b, "two tokens made in a row differ")
	var/static/regex/non_hex = regex(@"[^0-9a-f]")
	TEST_ASSERT(!non_hex.Find(a), "and are hex")
	TEST_ASSERT(token_matches(a, a), "a token matches itself")
	TEST_ASSERT(!token_matches(a, b), "and not another")
	TEST_ASSERT(!token_matches(copytext(a, 1, 33), a), "a prefix is not a match")
	TEST_ASSERT(!token_matches(null, a) && !token_matches(a, null) && !token_matches("", ""), "nothing matches nothing")
