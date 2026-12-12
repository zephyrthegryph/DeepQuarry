// Every CAPABILITIES block compiles clean. The bake world builds every type's table once per image and the build refuses a bake with any
// declaration report (code/engine/declare/baked_tables.dm, tools/build/build.ts ensureDeclareBake()), so a declaration error fails the
// build before any test runs. This world reads the tables: the sweep checks that every block type (declared_block_types(), generated)
// has one through table_of_type(), which makes no instance, that they hold entries, and that an instance reads the same table; a report
// made here (a table read that compiled something) still fails it.

/datum/unit_test/declare_every_block_compiles

/datum/unit_test/declare_every_block_compiles/Run()
	var/list/old_capture = GLOB.declare_report_capture
	GLOB.declare_report_capture = list()
	var/started = REALTIMEOFDAY
	var/compiled = 0
	var/list/uncovered = list()
	for(var/type in declared_block_types())
		if(type_blocks_cache()[type])
			continue
		if(!table_of_type(type))
			uncovered += type
			continue
		compiled++
	var/list/reports = GLOB.declare_report_capture
	GLOB.declare_report_capture = old_capture
	log_test("declare_every_block_compiles: compiled [compiled] block types in [(REALTIMEOFDAY - started) / 10] s; not covered: [length(uncovered) ? jointext(uncovered, ", ") : "none"]")
	for(var/message in reports)
		TEST_FAIL("declaration error: [message]")
	TEST_ASSERT(!length(uncovered), "every block type has a table without an instance, uncovered: [jointext(uncovered, ", ")]")
	// A table built without an instance is the real one: every block type's table has items, and a known type's instance-free chain is the
	// chain its instance brings (an empty table here once passed this sweep and was cached for every later test in the world).
	var/list/empty = list()
	for(var/type in declared_block_types())
		var/datum/type_table/T = table_of_type(type)
		if(T && !length(T.items) && !length(T.caps))
			empty += type
	TEST_ASSERT(length(empty) < length(declared_block_types()) / 2, "most block types compile to entries, [length(empty)] of [length(declared_block_types())] are empty: [jointext(empty.Copy(1, min(length(empty), 20) + 1), ", ")]")
	var/datum/type_table/known = table_of_type(/obj/e1_fixture)
	TEST_ASSERT(length(known?.items), "the e1 fixture's instance-free table has entries")
	var/list/by_proc = list()
	var/list/block_procs = list()
	for(var/at = /obj/e1_fixture; at; at = type_parent_of(at))
		if(declared_entries_procs()[at])
			block_procs.Insert(1, declared_entries_procs()[at])
	for(var/block_proc in block_procs)
		call(block_proc)(by_proc)
	var/obj/e1_fixture/F = new(run_loc_floor_bottom_left)
	var/list/by_instance = list()
	F.declared_entries(by_instance)
	TEST_ASSERT_EQUAL(length(by_proc), length(by_instance), "the instance-free chain is the instance's chain")
	TEST_ASSERT(table_of(F) == known, "the instance reads the table built without one")
	qdel(F)

/// A click_on() handler that is neither a proc of the type nor an op key is a build error.
/datum/unit_test/declare_silent_mistakes_are_loud

/datum/unit_test/declare_silent_mistakes_are_loud/Run()
	var/list/old_capture = GLOB.declare_report_capture
	GLOB.declare_report_capture = list()
	table_compile(/obj/e1_fixture, null, list(click_on("no_such_handler")), "inputfile.dm:5")
	var/list/errors = GLOB.declare_report_capture
	TEST_ASSERT_EQUAL(length(errors), 1, "an unknown click handler is one error, got [json_encode(errors)]")
	if(length(errors))
		TEST_ASSERT(findtext(errors[1], "[RULE_INPUT_HANDLER]") && findtext(errors[1], "no_such_handler") && findtext(errors[1], "inputfile.dm:5"), "it names rule, handler and line: [errors[1]]")
	GLOB.declare_report_capture = list()
	table_compile(/obj/e1_fixture, null, list(entry_of("op", "toggle"), click_on("toggle"), click_on("examine")), "inputfile.dm:6")
	TEST_ASSERT_EQUAL(length(GLOB.declare_report_capture), 0, "an op key or a proc is a valid handler, got [json_encode(GLOB.declare_report_capture)]")
	// extend() of a tag: one some op carries resolves, any other number past TAG_BASE is a declaration error (the generated tag registry).
	GLOB.declare_report_capture = list()
	table_compile(/obj/e1_fixture, null, list(extend(TAG_CONTROL, needs(req_empty_hand())), extend(TAG_UI, needs(req_empty_hand()))), "inputfile.dm:7")
	TEST_ASSERT_EQUAL(length(GLOB.declare_report_capture), 0, "a declared tag resolves, got [json_encode(GLOB.declare_report_capture)]")
	GLOB.declare_report_capture = list()
	table_compile(/obj/e1_fixture, null, list(extend(TAG_BASE + 900, needs(req_empty_hand()))), "inputfile.dm:8")
	TEST_ASSERT_EQUAL(length(GLOB.declare_report_capture), 1, "a tag no op carries is one error, got [json_encode(GLOB.declare_report_capture)]")
	TEST_ASSERT(declared_op_tags()["[TAG_POD_ENTER]"], "the registry lists a tag a library op carries")
	GLOB.declare_report_capture = old_capture

/// A fixture parent that declares a relation, and a child under it by parent_type (its path's text parent is /datum): the shape of /datum/prompt
/// under /datum/request. Nothing else builds their tables, so the sweep in the test below is their first build.
/datum/table_reparent_base
	var/datum/target

CAPABILITIES(/datum/table_reparent_base)
	ref_one(nameof(target))

/datum/table_reparented
	parent_type = /datum/table_reparent_base
	var/datum/other

CAPABILITIES(/datum/table_reparented)
	ref_one(nameof(other))

/// A sweep of every block type's table (table_of_type(), no instance) changes nothing a later lookup sees: a type whose parent is set with
/// parent_type keeps its parent's relations. The instance-free walk once followed the path text (type2parent), compiled /datum/prompt's block on
/// nothing instead of /datum/request's and cached it, and every later prompt lost `subject`.
/datum/unit_test/declare_sweep_keeps_parent_type_relations

/datum/unit_test/declare_sweep_keeps_parent_type_relations/Run()
	var/list/old_capture = GLOB.declare_report_capture
	GLOB.declare_report_capture = list()
	for(var/type in declared_block_types())
		table_of_type(type)
	var/list/reports = GLOB.declare_report_capture
	GLOB.declare_report_capture = old_capture
	for(var/message in reports)
		if(findtext(message, "table_build_chain("))
			TEST_FAIL("the sweep built a block on the wrong parent: [message]")
	TEST_ASSERT_EQUAL(type_parent_of(/datum/prompt), /datum/request, "the real parent of /datum/prompt is /datum/request")
	TEST_ASSERT_EQUAL(type_parent_of(/datum/table_reparented), /datum/table_reparent_base, "the real parent honours parent_type")
	var/datum/type_table/prompt_block = type_blocks_cache()[/datum/prompt]
	TEST_ASSERT_EQUAL(prompt_block?.parent_owner_type, /datum/request, "the /datum/prompt block is compiled on /datum/request's")
	var/datum/type_table/fixture_block = type_blocks_cache()[/datum/table_reparented]
	TEST_ASSERT_EQUAL(fixture_block?.parent_owner_type, /datum/table_reparent_base, "the fixture child's block is compiled on its parent_type's")
	// After the sweep, a fresh instance of each still resolves its inherited relation and can be written through it.
	var/datum/prompt/text/P = new
	TEST_ASSERT(own_entry(P, "subject"), "a prompt made after the sweep still declares the request's subject relation")
	var/obj/item/thing = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/request/as_request = P // subject is declared on /datum/request, P's parent through parent_type
	rel_set(as_request, nameof(as_request.subject), thing)
	TEST_ASSERT_EQUAL(as_request.subject, thing, "the prompt's subject is written through its relation")
	rel_set(as_request, nameof(as_request.subject), null)
	qdel(P)
	var/datum/table_reparented/F = new
	TEST_ASSERT(own_entry(F, "target"), "the fixture child made after the sweep keeps its parent's relation")
	TEST_ASSERT(own_entry(F, "other"), "the fixture child keeps its own relation")
	var/datum/table_reparent_base/as_base = F
	rel_set(as_base, nameof(as_base.target), thing)
	TEST_ASSERT_EQUAL(as_base.target, thing, "the inherited relation is written through")
	rel_set(as_base, nameof(as_base.target), null)
	qdel(F)
