// The baked declaration tables (code/engine/declare/baked_tables.dm) hold exactly what the builder made. This world read its tables from
// the bake its image's bake world wrote with the builder (world param declare-tables): every type's table is read, and the read objects are
// written again. The two texts must be equal byte for byte (same records, same sharing, same interning keys), so what this world runs on is
// what the builder made. The test also logs what a fresh read of the whole bake costs, the most a boot can pay for its tables.

/datum/unit_test/declare_bake_round_trip

/datum/unit_test/declare_bake_round_trip/Run()
	TEST_ASSERT(!declare_tables_baking(), "a test world reads its tables; only the bake world builds them")
	var/path = world.params?["declare-tables"]
	TEST_ASSERT(path && fexists(path), "the world was started with its bake ([path])")
	var/text = file2text(path)
	var/list/types = declare_bake_types()

	// A fresh read of the whole bake, beside the world's own: what reading costs.
	rustg_time_reset("declare_bake")
	var/list/fresh = declare_bake_read(text)
	var/decode_ms = rustg_time_milliseconds("declare_bake")
	rustg_time_reset("declare_bake")
	var/declared = 0
	for(var/type in declared_block_types())
		if(declare_bake_table(fresh, type))
			declared++
	var/declared_ms = rustg_time_milliseconds("declare_bake")
	rustg_time_reset("declare_bake")
	for(var/type in types)
		declare_bake_table(fresh, type)
	var/rest_ms = rustg_time_milliseconds("declare_bake")
	var/list/made_objects = fresh["made"]
	var/made = 0
	for(var/datum/D as anything in made_objects)
		if(D)
			made++
	log_test("declare_bake_round_trip: [length(types)] types, [length(made_objects)] records ([made] made), [length(text)] characters")
	log_test("declare_bake_round_trip: json_decode [decode_ms] ms; read the [declared] block types' tables in [declared_ms] ms, the rest in [rest_ms] ms")

	var/list/refused = fresh["refused"]
	TEST_ASSERT(!length(refused), "every baked value is one its var admits; refused: [jointext(refused, ", ")]")

	// The world's own tables, written again.
	var/list/world_bake = declare_tables()
	rustg_time_reset("declare_bake")
	var/again = json_encode(declare_bake_data(types, world_bake))
	log_test("declare_bake_round_trip: wrote the world's tables again in [rustg_time_milliseconds("declare_bake")] ms")
	if(again == text)
		return
	// Where the texts part: the first differing 4096-character chunk, then the character.
	var/at = 1
	while(at <= length(text) && copytext(again, at, at + 4096) == copytext(text, at, at + 4096))
		at += 4096
	while(at <= length(text) && copytext(again, at, at + 1) == copytext(text, at, at + 1))
		at++
	log_test("declare_bake_round_trip: the texts part at [at]: bake ...[copytext(text, max(1, at - 300), at + 300)]... world ...[copytext(again, max(1, at - 300), at + 300)]...")
	var/list/differing = list()
	for(var/type in types)
		var/datum/type_table/read_fresh = declare_bake_table(fresh, type)
		var/datum/type_table/read_world = declare_bake_table(world_bake, type)
		if(read_fresh && read_world && table_dump(read_fresh) != table_dump(read_world))
			differing += "[type]"
			if(length(differing) >= 10)
				break
	var/named = length(differing) ? jointext(differing, ", ") : "none (the difference is below the dump: a var, sharing or an interning key)"
	TEST_FAIL("the world's tables bake to another text than its bake ([length(again)] characters against [length(text)]); tables that dump differently: [named]")
