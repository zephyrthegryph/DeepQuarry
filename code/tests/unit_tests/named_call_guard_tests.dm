// The guard of a call named at run time (code/engine/kernel/named_calls.dm, runtime/docs/typed_contracts.md section 9): what it
// admits and what it refuses. The probe's procs are taken as values here (PROC_REF), so they are in the generated table; its
// `named_guard_unnamed()` is never taken as a value.

/datum/named_guard_probe

/datum/named_guard_probe/proc/named_guard_typed(datum/named_guard_probe/other, amount as num) as num
	return amount

/datum/named_guard_probe/proc/named_guard_unnamed(amount as num) as num
	return amount

/proc/named_guard_global(datum/named_guard_probe/other, amount as num) as num
	return amount

/// A name taken as a value runs, with a fitting argument, null, or anything in an untyped parameter.
/datum/unit_test/named_call_guard_admits

/datum/unit_test/named_call_guard_admits/Run()
	var/datum/named_guard_probe/P = new
	var/name = TYPE_PROC_REF(/datum/named_guard_probe, named_guard_typed)
	TEST_ASSERT_NULL(named_call_refusal(P, name, list(P, 3)), "a fitting argument is admitted")
	TEST_ASSERT_NULL(named_call_refusal(P, name, list(null, "text")), "null fits a typed parameter; an untyped one takes anything")
	TEST_ASSERT(call_named(P, name, P, 7) == 7, "call_named() runs the proc and returns its answer")
	TEST_ASSERT(call_named_list(P, name, list(null, 9)) == 9, "call_named_list() runs the proc with the list as its arguments")
	// A proc path (which ispath() does not count as a path) is checked against the paths the code writes as values.
	var/path = /datum/named_guard_probe/proc/named_guard_typed
	TEST_ASSERT_NULL(named_call_refusal(P, path, list(P, 3)), "a proc path the code writes as a value is admitted")
	TEST_ASSERT_NOTNULL(named_call_refusal(P, path, list(3)), "a proc path's arguments are checked against its parameters")
	TEST_ASSERT(call_named(P, path, P, 5) == 5, "call_named() runs a proc named by its path")
	// A global proc by its path (a reaction's global handler, rx_call_reaction()).
	TEST_ASSERT(call_global_named(GLOBAL_PROC_REF(named_guard_global), list(P, 6)) == 6, "call_global_named() runs a global proc the code writes as a value")
	TEST_ASSERT_NOTNULL(named_call_refusal(null, GLOBAL_PROC_REF(named_guard_global), list(3)), "a global proc's arguments are checked against its parameters")
	qdel(P)

/// A name no code takes as a value, a receiver without the proc, a named argument and an argument of the wrong type are refused.
/datum/unit_test/named_call_guard_refuses

/datum/unit_test/named_call_guard_refuses/Run()
	var/datum/named_guard_probe/P = new
	var/datum/plain = new
	var/name = TYPE_PROC_REF(/datum/named_guard_probe, named_guard_typed)
	var/unnamed = "named_guard_unnamed"
	TEST_ASSERT_NOTNULL(named_call_refusal(P, unnamed, list()), "a proc no code takes as a value is refused")
	TEST_ASSERT_NOTNULL(named_call_refusal(plain, name, list()), "a receiver with no proc of that name is refused")
	TEST_ASSERT_NOTNULL(named_call_refusal(P, name, list(plain)), "an argument that is not the parameter's declared type is refused")
	TEST_ASSERT_NOTNULL(named_call_refusal(P, name, list("amount" = 1)), "a named argument is refused")
	qdel(plain)
	qdel(P)

/// An admin's call: any proc with no arguments; with arguments only a proc the code takes as a value, never run with them dropped.
/datum/unit_test/named_call_guard_admin

/datum/unit_test/named_call_guard_admin/Run()
	var/datum/named_guard_probe/P = new
	var/unnamed = "named_guard_unnamed"
	TEST_ASSERT_NULL(named_call_admin_refusal(P, unnamed, list()), "an admin may call any proc with no arguments")
	TEST_ASSERT_NOTNULL(named_call_admin_refusal(P, unnamed, list(4)), "arguments to a proc no code takes as a value are refused")
	TEST_ASSERT_NULL(named_call_admin_refusal(P, TYPE_PROC_REF(/datum/named_guard_probe, named_guard_typed), list(P, 4)), "arguments to a callable proc are checked and admitted")
	TEST_ASSERT_NOTNULL(named_call_admin_refusal(P, TYPE_PROC_REF(/datum/named_guard_probe, named_guard_typed), list(4, 4)), "a mismatched argument is refused for an admin too")
	qdel(P)

/// The generated init_all_globals() runs every managed global's initializer in the order typesof() lists them, as the by-name loop did.
/datum/unit_test/global_init_order_is_typesof_order/Run()
	var/list/ran_set = list()
	for(var/global_name in GLOB.gvars_datum_init_order)
		ran_set[global_name] = TRUE
	var/list/expected = list()
	var/list/expected_set = list()
	for(var/I in typesof(/datum/controller/global_vars/proc))
		var/name = replacetext("[I]", "/datum/controller/global_vars/proc/", "")
		if(findtext(name, "InitGlobal") == 1)
			var/global_name = copytext(name, length("InitGlobal") + 1)
			if(ran_set[global_name])
				expected += global_name
				expected_set[global_name] = TRUE
	// The order records each initializer when it finishes, once per run. An initializer may run another global's first
	// (build_init_from_table_types() runs the two tables it reads, atom_type_table.dm), which then finishes early and is
	// skipped when its own turn comes; nothing may run later than its turn.
	var/list/seen = list()
	var/next = 1
	for(var/global_name in GLOB.gvars_datum_init_order)
		if(!expected_set[global_name] || seen[global_name])
			continue
		seen[global_name] = TRUE
		while(next <= length(expected) && seen[expected[next]] && expected[next] != global_name)
			next++
		if(next <= length(expected) && expected[next] == global_name)
			next++
		else if(expected.Find(global_name) < next)
			TEST_FAIL("global [global_name] ran after its turn ([expected.Find(global_name)] in typesof() order)")
			return
	TEST_ASSERT_EQUAL(length(seen), length(expected), "every managed global ran at boot")
