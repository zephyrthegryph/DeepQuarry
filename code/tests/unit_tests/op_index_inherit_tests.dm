// A subtype table's op index shares its parent's plans (op_inherited_base(), code/engine/parts/plan.dm) instead of rebuilding them.

/// What tells two compiled plans apart: where it came from, its position and tier, and every part folded into it.
/proc/op_plan_text(datum/op_plan/P)
	return "[P.key]|[P.base_key]|[P.origin]|[P.owner]|[P.seq]|[P.tier]|[P.claim_mask]|[P.priority_tier]|[length(P.bindings)]|[length(P.needs)]|[length(P.effects)]|[length(P.steps)]|[length(P.conds)]|[jointext(op_plan_provenance(P), ";")]|[jointext(P.problems || list(), ";")]|[json_encode(P.click_below)]"

/// Every table's op index, as a world reads it from the declaration bake (code/engine/declare/baked_tables.dm: compiled in the bake world,
/// inherited plans shared with the parent's index), equals one built from scratch over the same items. Checked over the /obj/machinery family.
/datum/unit_test/op_index_inherit_parity

/datum/unit_test/op_index_inherit_parity/Run()
	var/list/seen = list()
	var/tables = 0
	var/shared = 0
	for(var/type in declared_entries_procs())
		if(!ispath(type, /obj/machinery))
			continue
		var/datum/type_table/T = table_of_type(type)
		if(!T || seen[T])
			continue
		seen[T] = TRUE
		TEST_ASSERT_NOTNULL(T.op_index, "[type]: the read table carries its compiled op index")
		tables += op_index_inherit_check(T)
		// The plans a subtype inherits are its parent's plan objects, read back shared.
		var/datum/type_table/parent = T.parent_owner_type ? table_of_type(T.parent_owner_type) : null
		var/datum/op_index/mine = T.op_index
		var/datum/op_index/theirs = parent?.op_index
		if(length(mine?.ordered) && length(theirs?.ordered) && mine.ordered[1] == theirs.ordered[1])
			shared++
	TEST_ASSERT(tables > 100, "tables checked ([tables])")
	TEST_ASSERT(shared > 0, "no read table shares a plan with its parent's index")
	log_world("op_index_inherit_parity: [tables] tables; [shared] share their parent's plans")

/// Checks one compiled table's op index against one built from scratch over its items: 1 when it had one, else 0.
/datum/unit_test/op_index_inherit_parity/proc/op_index_inherit_check(datum/type_table/T)
	var/datum/op_index/built = T.op_index
	if(!built)
		return 0
	var/list/extends = list()
	for(var/datum/centry/C as anything in T.items)
		var/datum/entry/E = C.item
		if(istype(E) && E.kind == ENTRY_EXTEND)
			extends += C
	var/datum/op_index/fresh = op_index_build(T, T.items, extends, FALSE)
	TEST_ASSERT_EQUAL(length(built.ordered), length(fresh.ordered), "[T.owner_type]: the number of ops")
	TEST_ASSERT_EQUAL(built.has_clicks, fresh.has_clicks, "[T.owner_type]: has_clicks")
	for(var/i in 1 to length(fresh.ordered))
		TEST_ASSERT_EQUAL(op_plan_text(built.ordered[i]), op_plan_text(fresh.ordered[i]), "[T.owner_type]: op [i]")
	for(var/key in fresh.by_key)
		TEST_ASSERT(built.by_key[key], "[T.owner_type]: op [key] missing")
		TEST_ASSERT_EQUAL(op_plan_text(built.by_key[key]), op_plan_text(fresh.by_key[key]), "[T.owner_type]: by_key [key]")
	return 1

/// The one override rule (table_add_item()): a later declaration of a key replaces the earlier entry at its position, a new key appends. A
/// subtype's re-declared op keeps its parent's place in the op index (the menu and click order), and a re-declared relation keeps its place
/// among the relations. Real types this moved when the rule became one: the /robot tgui modules' ui_open now sits where /datum/tgui_module
/// declares it.
/datum/unit_test/table_override_keeps_position

/datum/unit_test/table_override_keeps_position/Run()
	var/list/old_capture = GLOB.declare_report_capture
	GLOB.declare_report_capture = list()
	var/datum/type_table/parent = table_compile(/obj/e1_fixture, null, list(entry_of("op", "first"), entry_of("op", "middle"), entry_of("op", "last"), ref_one("rel_a"), ref_one("rel_b")), "parent.dm:1")
	var/datum/type_table/child = table_compile(/obj/e1_fixture, parent, list(entry_of("op", "middle"), entry_of("op", "added"), ref_one("rel_a", on_other_deleted = OTHER_DELETE_ME)), "child.dm:1")
	GLOB.declare_report_capture = old_capture
	var/list/keys = list()
	for(var/datum/op_plan/P as anything in op_index_of_table(child).ordered)
		keys += P.key
	TEST_ASSERT_EQUAL(jointext(keys, ","), "first,middle,last,added", "a re-declared op keeps the parent's position, a new one appends")
	var/datum/op_plan/middle = op_index_of_table(child).by_key["middle"]
	TEST_ASSERT_EQUAL(middle?.origin, "child.dm:1", "the re-declaration is the one kept")
	var/list/rels = list()
	var/ops = 0
	for(var/datum/centry/C as anything in child.items)
		var/datum/entry/E = C.item
		if(E.kind == ENTRY_REF_ONE)
			rels += "[E.args["var"]]@[C.origin]"
		if(E.kind == "op")
			ops++
	TEST_ASSERT_EQUAL(jointext(rels, ","), "rel_a@child.dm:1,rel_b@parent.dm:1", "a re-declared relation keeps its position")
	TEST_ASSERT_EQUAL(ops, 4, "the table holds one entry per op key")
	TEST_ASSERT_EQUAL(length(parent.items), 5, "the parent's table is unchanged")
