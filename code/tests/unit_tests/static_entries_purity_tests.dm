/// A static table built on first use inside a requirement (static_built_of(), code/engine/declare/static_entries.dm) is construction, not
/// the requirement's write; the purity depth comes back exactly, so a real write later in the same requirement still trips PURITY.
/datum/unit_test/static_entry_build_keeps_purity

/datum/unit_test/static_entry_build_keeps_purity/Run()
	var/path = loot_search_table(/obj/structure/loot_pile/maint/junk)
	var/datum/type_table/T = static_table_of(path)
	TEST_ASSERT_NOTNULL(T, "the junk pile's loot table has a static table")
	// Forget the built declaration so this requirement builds it again (put back below).
	var/previous = T.static_built?[ENTRY_LOOT]
	LAZYREMOVE(T.static_built, ENTRY_LOOT)
	set_global(nameof(GLOB.op_pure_violations), list())
	set_global(nameof(GLOB.op_pure_expected), TRUE) // recorded in op_pure_violations, not raised as a runtime
	var/datum/probe = allocate(/datum)
	var/depth_before = GLOB.op_pure_depth
	var/derived_before = GLOB.derived_evaluating
	op_pure_begin()
	var/datum/loot_decl/decl = static_built_of(T, ENTRY_LOOT)
	var/depth_after_build = GLOB.op_pure_depth
	var/violations_after_build = length(GLOB.op_pure_violations)
	state_changed(probe, CHANGE_EXPLICIT, "probe_var") // a real write inside the same requirement
	op_pure_end()
	if(previous)
		LAZYSET(T.static_built, ENTRY_LOOT, previous)
	TEST_ASSERT_NOTNULL(decl, "the requirement built the loot declaration")
	TEST_ASSERT_EQUAL(depth_after_build, depth_before + 1, "the build put the purity depth back")
	TEST_ASSERT_EQUAL(GLOB.op_pure_depth, depth_before, "the requirement's own end restored the depth")
	TEST_ASSERT_EQUAL(GLOB.derived_evaluating, derived_before, "the build put the derived depth back")
	TEST_ASSERT_EQUAL(violations_after_build, 0, "building the static table is not a purity violation")
	TEST_ASSERT_EQUAL(length(GLOB.op_pure_violations), 1, "the real write after the build still trips PURITY")
	TEST_ASSERT(findtext(GLOB.op_pure_violations[1], "probe_var was written inside a condition or requirement"), "the violation names the write: [GLOB.op_pure_violations[1]]")
