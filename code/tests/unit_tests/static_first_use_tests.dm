// Static tables, ownership tables and the transformation rules are built the first time a type is asked for (code/engine/declare/static_entries.dm,
// code/engine/refs/table.dm), not at boot, so a declaration error in a type nothing in a test world asks for would never be reported. These build
// every one and fail on any declaration report, and log the slowest single first use.

/// type => its static table, for every type under a declaring type (every static table built: a test's sweep, not the game's).
/proc/static_every_type() as /list
	RETURN_TYPE(/list)
	. = list()
	for(var/declarer in declared_static_block_procs())
		for(var/type in typesof(declarer))
			if(!.[type])
				.[type] = static_table_of(type)

/// type => its loot declaration, for every type that has one (each built and checked as it is asked for).
/proc/static_every_loot_decl() as /list
	RETURN_TYPE(/list)
	. = list()
	var/list/by_type = static_every_type()
	for(var/type in by_type)
		var/datum/loot_decl/decl = loot_decl_for(type)
		if(decl)
			.[type] = decl

/// Every static block compiles clean, every type under one reads its nearest declarer's table, and the slowest first use is logged.
/datum/unit_test/static_every_block_compiles

/datum/unit_test/static_every_block_compiles/Run()
	var/list/old_capture = GLOB.declare_report_capture
	GLOB.declare_report_capture = list()
	var/started = REALTIMEOFDAY
	var/list/by_type = static_every_type()
	for(var/type in by_type)
		var/datum/type_table/T = by_type[type]
		for(var/datum/centry/C as anything in T.items)
			var/datum/entry/E = C.item
			if(istype(E))
				static_built_of(T, E.kind) // what each kind makes of the table, built as the game would on first use
	xform_ensure()
	var/list/reports = GLOB.declare_report_capture
	GLOB.declare_report_capture = old_capture
	var/list/blocks = declared_static_block_procs()
	log_test("static_every_block_compiles: [length(blocks)] blocks over [length(by_type)] types in [(REALTIMEOFDAY - started) / 10] s; slowest first use [GLOB.static_worst_type] [GLOB.static_worst_us / 1000] ms")
	static_entries_report("static_every_block_compiles")
	for(var/message in reports)
		TEST_FAIL("declaration error: [message]")
	var/missing = 0
	for(var/declarer in blocks)
		var/datum/type_table/T = static_table_of(declarer)
		if(T?.owner_type != declarer)
			missing++
			TEST_FAIL("[declarer] declares a static block but its table is [T ? "[T.owner_type]'s" : "missing"]")
	TEST_ASSERT_EQUAL(missing, 0, "every declaring type has a table of its own")
	TEST_ASSERT(length(xform_all_rules()) > 0, "the transformation rules compiled")

/// The ownership table of every registered datum's type builds clean (the boot used to build them all; now each is built on first use).
/datum/unit_test/own_tables_of_registered_types

/datum/unit_test/own_tables_of_registered_types/Run()
	var/list/old_capture = GLOB.lifecycle_report_capture
	GLOB.lifecycle_report_capture = list()
	var/list/seen = list()
	for(var/datum/D as anything in def_freeze_instances())
		if(seen[D.type])
			continue
		seen[D.type] = TRUE
		own_table_of(D)
	var/list/reports = GLOB.lifecycle_report_capture
	GLOB.lifecycle_report_capture = old_capture
	log_test("own_tables_of_registered_types: [length(seen)] types")
	for(var/message in reports)
		TEST_FAIL("ownership declaration error: [message]")
	TEST_ASSERT(length(seen) > 0, "some datum is registered")
