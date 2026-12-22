// The baked declaration tables (code/engine/declare/baked_tables.dm) hold exactly what the builder made. This world read its tables from
// the bake its image's bake world wrote with the builder (world param declare-tables): every type's table is read, and the read objects are
// written again. Every file must be equal byte for byte (same records, same sharing, same interning keys), so what this world runs on is
// what the builder made. The test also logs how much of the bake the world's boot decoded and what a fresh read of all of it costs.

/datum/unit_test/declare_bake_round_trip

/datum/unit_test/declare_bake_round_trip/Run()
	TEST_ASSERT(!declare_tables_baking(), "a test world reads its tables; only the bake world builds them")
	var/path = world.params?["declare-tables"]
	TEST_ASSERT(path && fexists("[path]/index.json"), "the world was started with its bake ([path])")
	var/list/types = declare_bake_types()

	// What the boot reached: the chunks it decoded and the objects it made, before this test reads anything.
	var/list/world_bake = declare_tables()
	var/list/world_chunks = world_bake["chunks"]
	var/list/world_made = world_bake["made"]
	log_test("declare_bake_round_trip: the boot decoded [declare_bake_count(world_chunks)] of [length(world_chunks)] record chunks and made [declare_bake_count(world_made)] of [length(world_made)] objects")

	// A fresh read of the whole bake, beside the world's own: what reading costs.
	rustg_time_reset("declare_bake")
	var/list/fresh = declare_bake_read(path)
	var/read_ms = rustg_time_milliseconds("declare_bake")
	rustg_time_reset("declare_bake")
	var/declared = 0
	for(var/type in declared_block_types())
		if(declare_bake_table(fresh, type))
			declared++
	var/declared_ms = rustg_time_milliseconds("declare_bake")
	var/list/fresh_chunks = fresh["chunks"]
	var/block_chunks = declare_bake_count(fresh_chunks)
	rustg_time_reset("declare_bake")
	for(var/type in types)
		declare_bake_table(fresh, type)
	var/rest_ms = rustg_time_milliseconds("declare_bake")
	var/list/made_objects = fresh["made"]
	log_test("declare_bake_round_trip: [length(types)] types, [length(made_objects)] records ([declare_bake_count(made_objects)] made)")
	log_test("declare_bake_round_trip: read the files in [read_ms] ms; the [declared] block types' tables in [declared_ms] ms ([block_chunks] of [length(fresh_chunks)] chunks decoded), the rest in [rest_ms] ms")
	var/list/refused = fresh["refused"]
	TEST_ASSERT(!length(refused), "every baked value is one its var admits; refused: [jointext(refused, ", ")]")

	// The world's own tables, written again.
	rustg_time_reset("declare_bake")
	var/list/files = declare_bake_files(declare_bake_data(types, world_bake))
	log_test("declare_bake_round_trip: wrote the world's tables again in [rustg_time_milliseconds("declare_bake")] ms")
	var/list/on_disk = flist("[path]/")
	TEST_ASSERT_EQUAL(length(on_disk), length(files), "the bake holds the files the world's tables make: [jointext(on_disk, ", ")]")
	var/list/differing = list()
	for(var/name in files)
		if(files[name] != file2text("[path]/[name]"))
			differing += name
			rustg_file_write(files[name], "[path].world/[name]")
	// The differing files beside the bake, to compare outside the world (copytext() of a long text is linear in its offset).
	TEST_ASSERT(!length(differing), "the world's tables bake to other files than its bake: [jointext(differing, ", ")] (the world's are in [path].world/)")

/// How many slots of `L` are set.
/datum/unit_test/declare_bake_round_trip/proc/declare_bake_count(list/L) as num
	. = 0
	for(var/v in L)
		if(v)
			.++
