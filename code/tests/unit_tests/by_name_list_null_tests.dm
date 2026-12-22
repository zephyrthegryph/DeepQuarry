// The by-name writer's null refusal (tools/analyze/src/gens/var_setters.rs, NOT_NULL): a list var whose every other value is a fresh
// list is never null, so its set_var_by_name() branch refuses null as it refuses any value outside the declaration; a list var some
// code leaves null keeps taking null by name.

/// `by_name_probe_kept` only ever holds a fresh list; `by_name_probe_cleared` is left null by clear_probe().
/datum/fixture_by_name_lists
	var/list/by_name_probe_kept = list("first")
	var/list/by_name_probe_cleared = list("first")

/datum/fixture_by_name_lists/proc/clear_probe() as null
	by_name_probe_cleared = null

/datum/unit_test/by_name_writer_refuses_null_for_a_never_null_list

/datum/unit_test/by_name_writer_refuses_null_for_a_never_null_list/Run()
	var/datum/fixture_by_name_lists/D = new
	var/list/before = D.by_name_probe_kept
	TEST_ASSERT(D.requires_list_by_name("by_name_probe_kept"), "the relation initializer sees a required list")
	TEST_ASSERT(!D.requires_list_by_name("by_name_probe_cleared"), "the relation initializer sees a nullable list")
	// The refusal is read here, not reported as a writer's bug.
	GLOB.declare_report_capture = list()
	var/written = D.set_var_by_name("by_name_probe_kept", null)
	var/list/refusals = GLOB.declare_report_capture
	GLOB.declare_report_capture = null
	TEST_ASSERT(!written, "a by-name null write to a list that is never null is refused")
	TEST_ASSERT_EQUAL(length(refusals), 1, "the refusal is the by-name writer's own, logged as any refused write")
	TEST_ASSERT(findtext(refusals[1], "by_name_probe_kept"), "it names the var: [refusals[1]]")
	TEST_ASSERT(D.by_name_probe_kept == before, "the list is unchanged")
	TEST_ASSERT_EQUAL(length(D.by_name_probe_kept), 1, "and keeps its element")
	var/list/other = list("second", "third")
	TEST_ASSERT(D.set_var_by_name("by_name_probe_kept", other), "a by-name write of another list is accepted")
	TEST_ASSERT(D.by_name_probe_kept == other, "and stored")
	TEST_ASSERT(D.set_var_by_name("by_name_probe_cleared", null), "a list some code leaves null takes null by name")
	TEST_ASSERT_NULL(D.by_name_probe_cleared, "and holds it")
	own_start_from_proc(D, "by_name_probe_kept", null)
	TEST_ASSERT(islist(D.by_name_probe_kept) && !length(D.by_name_probe_kept), "an empty starts result still provides a required list")
	TEST_ASSERT_EQUAL(length(other), 2, "the source list was detached before replacement")
	own_list_emptied(D, "by_name_probe_kept")
	TEST_ASSERT(islist(D.by_name_probe_kept), "cleanup preserves a required list")
	D.clear_probe()
	qdel(D)
