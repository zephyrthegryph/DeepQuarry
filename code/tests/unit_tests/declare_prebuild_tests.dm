// Per-object work stays inside its region (doc/rewrite/proposals/generated_station_regions.md): the declaration tables are read by a job
// after boot (SSatoms table_warm_start(), declare_tables_read_some() in code/engine/declare/baked_tables.dm), and the engine's diagnostic counters (the shared
// caches' misses/builds/evictions, rel_set()'s specialized-path hits) are shared writes only while engine_counting is on.

/// An item type nothing in the world makes before declare_prebuild_first_init_builds_no_table does: its table must be read by the warm-up job all the same.
/obj/item/prebuild_never_made
	name = "prebuild fixture"
	var/obj/item/partner

CAPABILITIES(/obj/item/prebuild_never_made)
	ref_one(nameof(partner), /obj/item)

/// The test's way to put engine_counting back (defer_cleanup()): it is a real global, which set_global() does not reach.
/proc/engine_counting_restore(value) as null
	engine_counting = value

/// What a first use builds, counted: the read bake's objects, the declaration and block table caches, the registered links, the tables
/// still without their own-entry memo, the static tables, and the per-type tables made from an instance.
/proc/declare_prebuild_counts() as /list /*returns: list(text = num)*/
	var/missing_memos = 0
	for(var/datum/type_table/T as anything in cache_test_tables())
		if(isnull(T.own_entries))
			missing_memos++
	var/datum/shared_cache/statics = SHARED_CACHE(static_tables)
	var/datum/shared_cache/owns = SHARED_CACHE(own_table)
	var/datum/shared_cache/lists = SHARED_CACHE(type_lists)
	return list(
		"bake records made" = declare_bake_made_count(declare_tables()),
		"type tables" = length(type_table_cache()),
		"block tables" = length(type_blocks_cache()),
		"links" = length(link_decls_cache()),
		"tables without own-entry memo" = missing_memos,
		"static tables" = statics.entry_count(),
		"ownership tables" = owns.entry_count(),
		"lifeform plans" = length(lifeform_plans),
		"ctor plans" = length(ctor_plans),
		"init plans" = length(init_plan_cache()),
		"type lists" = lists.entry_count(),
	)

/// The keys of declare_prebuild_counts() that need no instance: what the prebuild covers for every type.
/proc/declare_prebuild_instance_free_keys() as /list /*returns: list(text)*/
	return list("bake records made", "type tables", "block tables", "links", "tables without own-entry memo", "static tables")

/// The tables the warm-up job read ahead equal what a lazy read of the same bake makes: a sample of the bake's types (every 64th, and the fixture
/// nothing made) written from this world's read and from a fresh one are the same text (records, sharing, order, interning keys), each
/// sampled table dumps the same, and its own-entry memo equals the computation on the lazily read table.
/datum/unit_test/declare_prebuild_equals_lazy

/datum/unit_test/declare_prebuild_equals_lazy/Run()
	TEST_ASSERT(!declare_tables_baking(), "a test world reads its tables")
	SSatoms.table_warm_drain() // the post-boot table warm-up job, run to its end
	var/list/B = declare_tables()
	var/path = world.params?["declare-tables"]
	TEST_ASSERT(path && fexists("[path]/index.json"), "the world was started with its bake ([path])")
	var/list/types = B["types"]
	var/missing = 0
	var/list/sample /*: list(path) */ = list()
	var/i = 0
	for(var/type_text in types)
		var/type = text2type(type_text)
		if(!type)
			continue
		if(!type_table_store?[type])
			missing++
		if(++i % 64 == 1)
			sample += type
	TEST_ASSERT_EQUAL(missing, 0, "the warm-up job read every baked type's table")
	sample |= /obj/item/prebuild_never_made
	var/list/fresh = declare_bake_read(path)
	rustg_time_reset("declare_prebuild_test")
	var/list/from_world = declare_bake_files(declare_bake_data(sample, B))
	var/list/from_fresh = declare_bake_files(declare_bake_data(sample, fresh))
	log_test("declare_prebuild_equals_lazy: [length(sample)] of [length(types)] types written from both reads in [rustg_time_milliseconds("declare_prebuild_test")] ms")
	for(var/name in from_world)
		TEST_ASSERT(from_world[name] == from_fresh[name], "[name]: the sample written from the prebuilt tables differs from the lazily read ones")
	for(var/type in sample)
		var/datum/type_table/P = type_table_store[type]
		var/datum/type_table/F = declare_bake_table(fresh, type)
		TEST_ASSERT(P && F, "[type]: a table in both reads")
		TEST_ASSERT_EQUAL(table_dump(P), table_dump(F), "[type]: the prebuilt table dumps as the lazily read one")
		TEST_ASSERT(!isnull(P.own_entries), "[type]: the own-entry memo was made by the table warm-up job")
		var/list/memo = P.own_entries
		var/list/lazy = table_own_entries_compute(F)
		TEST_ASSERT_EQUAL(length(memo), length(lazy), "[type]: the own-entry memo has the lazily computed count")
		for(var/n in 1 to length(lazy))
			TEST_ASSERT(own_entries_same(memo[n], lazy[n]), "[type]: own entry [n] equals the lazily computed one")

/// After the warm-up job, a new atom of a type the map initialized builds nothing, and one of a type nothing made builds no declaration table (no bake
/// record, table, block, link, memo or static table). An ownership table, lifeform plan or ctor plan needs an instance, so the never-made
/// type still builds those on its first init: logged, the open part of the plan.
/datum/unit_test/declare_prebuild_first_init_builds_no_table

/datum/unit_test/declare_prebuild_first_init_builds_no_table/Run()
	SSatoms.table_warm_drain() // the post-boot table warm-up job, run to its end
	var/seen_type = null
	var/candidates = 0
	for(var/obj/item/I in world)
		if(QDELETED(I) || !_scs_own_table[I.type] || I.type == /obj/item/prebuild_never_made)
			continue
		candidates++
		seen_type = I.type // the map made one, and with it its starting occupants: their types are seen too
		break
	TEST_ASSERT(seen_type, "the map initialized some item ([candidates] items with an ownership table)")
	var/datum/type_table/never = type_table_store?[/obj/item/prebuild_never_made]
	TEST_ASSERT(never, "the never-made type's table was read by the warm-up job")
	TEST_ASSERT(!isnull(never.own_entries), "and its own-entry memo made by the table warm-up job")
	TEST_ASSERT(isnull(ctor_plans?[/obj/item/prebuild_never_made]), "nothing made the fixture before this test")

	var/list/before = declare_prebuild_counts()
	allocate(seen_type)
	var/list/after_seen = declare_prebuild_counts()
	for(var/key in before)
		TEST_ASSERT_EQUAL(after_seen[key], before[key], "a new [seen_type] built nothing: [key]")

	allocate(/obj/item/prebuild_never_made)
	var/list/after_never = declare_prebuild_counts()
	var/list/instance_built /*: list(text) */ = list()
	for(var/key in after_seen)
		if(key in declare_prebuild_instance_free_keys())
			TEST_ASSERT_EQUAL(after_never[key], after_seen[key], "a never-made type's first init built no declaration table: [key]")
		else if(after_never[key] != after_seen[key])
			instance_built += "[key] +[after_never[key] - after_seen[key]]"
	log_test("declare_prebuild_first_init_builds_no_table: the never-made type's first init built from its instance: [length(instance_built) ? jointext(instance_built, ", ") : "nothing"]")

/// With engine_counting off, a shared cache's recall()/keep() (a miss, a falsy hit, a bounded turn) and rel_set()'s specialized paths leave
/// their counters alone; on, they count.
/datum/unit_test/engine_counting_switch

/datum/unit_test/engine_counting_switch/Run()
	defer_cleanup(null, GLOBAL_PROC_REF(engine_counting_restore), engine_counting)
	set_global("rel_write_shadow", FALSE)
	set_global("rel_write_specialize", TRUE)
	set_global("own_field_memo_off", FALSE)
	var/datum/shared_cache/plain = SHARED_CACHE(sc_test_plain)
	var/datum/shared_cache/falsy = SHARED_CACHE(sc_test_falsy)
	var/datum/shared_cache/bounded = SHARED_CACHE(sc_test_lru)
	for(var/on in list(FALSE, TRUE))
		engine_counting = on
		var/label = on ? "on" : "off"
		INVALIDATE_SHARED_CACHE(sc_test_plain)
		INVALIDATE_SHARED_CACHE(sc_test_lru)
		var/misses = plain.misses
		var/builds = plain.builds
		var/falsy_misses = falsy.misses
		var/evictions = bounded.evictions
		CACHED(sc_test_plain, "count_[label]")
		var/list/known = plain.recall("direct_[label]")
		if(!known)
			plain.keep("direct_[label]", list("direct"))
		CACHED(sc_test_falsy, "count_[label]")
		CACHED(sc_test_falsy, "count_[label]") // a falsy value passes recall() on every lookup
		for(var/k in 1 to 12)
			CACHED(sc_test_lru, "count_[label]_[k]")
		var/plain_hits = GLOB.rel_write_plain_hits
		var/owned_hits = GLOB.rel_write_owned_hits
		var/datum/relation_write_fixture/H = allocate(/datum/relation_write_fixture)
		var/datum/own_test_child/A = new
		var/datum/own_test_child/C = new
		rel_set(H, nameof(H.selected), A)
		rel_set(H, nameof(H.child), C)
		TEST_ASSERT_EQUAL(H.selected, A, "[label]: the reference was written")
		TEST_ASSERT_EQUAL(H.child, C, "[label]: the owned child was written")
		if(on)
			TEST_ASSERT(plain.misses > misses && plain.builds > builds, "on: a miss and a build count")
			TEST_ASSERT(falsy.misses >= falsy_misses + 2, "on: each falsy lookup counts")
			TEST_ASSERT(bounded.evictions > evictions, "on: a bounded cache's turn counts its evictions")
			TEST_ASSERT(GLOB.rel_write_plain_hits > plain_hits && GLOB.rel_write_owned_hits > owned_hits, "on: both specialized writes count")
		else
			TEST_ASSERT_EQUAL(plain.misses, misses, "off: a miss writes no counter")
			TEST_ASSERT_EQUAL(plain.builds, builds, "off: a build writes no counter")
			TEST_ASSERT_EQUAL(falsy.misses, falsy_misses, "off: a falsy lookup writes no counter")
			TEST_ASSERT_EQUAL(bounded.evictions, evictions, "off: a bounded cache's turn writes no counter")
			TEST_ASSERT_EQUAL(GLOB.rel_write_plain_hits, plain_hits, "off: a plain reference write writes no global")
			TEST_ASSERT_EQUAL(GLOB.rel_write_owned_hits, owned_hits, "off: an owned write writes no global")
		rel_set(H, nameof(H.child), null)
