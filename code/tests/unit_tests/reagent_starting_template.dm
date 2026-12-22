// T8: a holder whose starting reagents are a per-type constant is filled from its declaration's shared template in one pass. These check the
// result is what adding them one by one gives, and that two fresh holders share nothing a write could reach.

// Only held during the synchronous construction probe. Count actual add calls
// by identity so nested holders of the same type are never counted as one.
GLOBAL_LIST(reagent_fill_counts)

/obj/item/fixture_reagent_single
	var/fill_notices = 0 as num

CAPABILITIES(/obj/item/fixture_reagent_single)
	reagents(40, starts = list(REAGENT_ID_COLA = 10), tint = TRUE)

/obj/item/fixture_reagent_single/on_reagent_change(changetype)
	. = ..()
	fill_notices++

/obj/item/fixture_reagent_paint

CAPABILITIES(/obj/item/fixture_reagent_paint)
	reagents(40, starts = list(REAGENT_ID_PLASTICIDE = 1, REAGENT_ID_WATER = 3, REAGENT_ID_MARKERINKRED = 1))

/datum/unit_test/construction_reagent_fills/Run()
	var/was_fast = GLOB.reagent_single_template
	var/obj/item/fixture_reagent_single/control
	var/obj/item/fixture_reagent_single/fast
	try
		GLOB.reagent_single_template = FALSE
		control = allocate(/obj/item/fixture_reagent_single)
		GLOB.reagent_single_template = TRUE
		fast = allocate(/obj/item/fixture_reagent_single)
	catch(var/exception/e)
		GLOB.reagent_single_template = was_fast
		throw e
	GLOB.reagent_single_template = was_fast
	TEST_ASSERT_EQUAL(fast.fill_notices, 1, "Single-dose construction calls the holder once")
	TEST_ASSERT_EQUAL(fast.fill_notices, control.fill_notices, "The ordinary callback count is unchanged")
	TEST_ASSERT_EQUAL(fast.reagents.total_volume, control.reagents.total_volume, "Same dose")
	TEST_ASSERT_EQUAL(fast.reagents.master_id, control.reagents.master_id, "Same master")
	TEST_ASSERT_EQUAL(fast.reagents.tint, control.reagents.tint, "Same tint")
	TEST_ASSERT_EQUAL(fast.color, control.color, "The holder takes the same colour")
	var/list/counts = list()
	GLOB.reagent_fill_counts = counts
	try
		allocate(/obj/item/storage/firstaid/o2)
	catch(var/exception/e)
		GLOB.reagent_fill_counts = null
		throw e
	GLOB.reagent_fill_counts = null
	var/additions = 0
	var/singles = 0
	for(var/datum/reagents/H as anything in counts)
		additions += counts[H]
		if(counts[H] == 1)
			singles++
		TEST_ASSERT_EQUAL(H.my_atom.reagents, H, "Each dose belongs to its container")
		for(var/datum/reagent/R as anything in H.reagent_list)
			TEST_ASSERT_EQUAL(R.holder, H, "The dose has its own holder")
			TEST_ASSERT_EQUAL(H.get_reagent(R.id), R, "The id index points to the owned dose")
	log_test("CONSTRUCTION_CHEM: oxygen kit [additions] additions across [length(counts)] holders, [singles] single-dose")
	TEST_ASSERT(singles > 0, "Nested kit construction uses individual holders")
	var/obj/item/paint = allocate(/obj/item/fixture_reagent_paint)
	TEST_ASSERT_EQUAL(paint.reagents.get_data(REAGENT_ID_PAINT), "#FE191A", "A reactive declaration still produces paint with the rule's colour")
	var/obj/item/container = allocate(/obj/item)
	container.create_reagents(5)
	var/datum/reagents/B = container.reagents
	TEST_ASSERT_EQUAL(B.add_reagent(REAGENT_ID_BLOOD, 2, list("species" = "a"), TRUE, TRUE, FALSE), 1, "First dose accepted")
	var/datum/reagent/first = B.get_reagent(REAGENT_ID_BLOOD)
	TEST_ASSERT(first.from_belly && !first.dialysis_returnable, "Dose flags survive linking")
	TEST_ASSERT_EQUAL(B.add_reagent(REAGENT_ID_BLOOD, 1, list("species" = "a"), TRUE), 1, "Compatible dose merges")
	TEST_ASSERT_EQUAL(first.volume, 3, "Merge increments the first dose")
	TEST_ASSERT_EQUAL(B.add_reagent(REAGENT_ID_BLOOD, 4, list("species" = "b"), TRUE), 1, "An incompatible dose takes remaining space")
	TEST_ASSERT_EQUAL(length(B.reagent_list), 2, "Distinct blood types stay separate")
	TEST_ASSERT_EQUAL(B.get_reagent(REAGENT_ID_BLOOD), first, "First entry retains the index")
	TEST_ASSERT_EQUAL(B.total_volume, 5, "Capacity is enforced in order")
	TEST_ASSERT_EQUAL(B.add_reagent(REAGENT_ID_WATER, 1), 0, "A full holder refuses the next addition")

/// Three inert starting reagents: one pass from the template (a single reagent goes add by add, no cheaper in one pass).
/obj/item/fixture_reagent_template_probe

CAPABILITIES(/obj/item/fixture_reagent_template_probe)
	reagents(40, add = list(REAGENT_ID_COLA = 10, REAGENT_ID_SPACEUP = 10, REAGENT_ID_DRGIBB = 10))

/datum/unit_test/reagent_starting_template_matches_adds

/datum/unit_test/reagent_starting_template_matches_adds/Run()
	for(var/path in list(/obj/item/fixture_reagent_template_probe))
		var/obj/item/fresh = allocate(path)
		var/datum/capability/lib/reagents/C = null
		var/datum/type_table/T = type_table_store[path]
		for(var/datum/centry/E as anything in compiled_entries(T, ENTRY_CAPABILITY))
			if(istype(E.item, /datum/capability/lib/reagents))
				C = E.item
		TEST_ASSERT_NOTNULL(C, "[path] declares reagents()")
		TEST_ASSERT_EQUAL(length(C.template_cache), 3, "[path]'s starting reagents are a shared template")
		var/obj/item/manual = allocate(/obj/item)
		manual.create_reagents(fresh.reagents.maximum_volume)
		for(var/id in C.template_cache)
			manual.reagents.add_reagent(id, C.template_cache[id], null, TRUE) // as preinit adds an inert set: no settle
		TEST_ASSERT_EQUAL(fresh.reagents.total_volume, manual.reagents.total_volume, "[path]: same total as adding one by one")
		TEST_ASSERT_EQUAL(fresh.reagents.tint, manual.reagents.tint, "[path]: same tint")
		TEST_ASSERT_EQUAL(fresh.reagents.master_id, manual.reagents.master_id, "[path]: same master reagent")
		TEST_ASSERT_EQUAL(length(fresh.reagents.reagent_list), length(manual.reagents.reagent_list), "[path]: same reagents")
		for(var/datum/reagent/R as anything in manual.reagents.reagent_list)
			TEST_ASSERT_EQUAL(fresh.reagents.get_reagent_amount(R.id), R.volume, "[path]: same amount of [R.id]")
			var/datum/reagent/reagent = fresh.reagents.get_reagent(R.id)
			TEST_ASSERT_EQUAL(reagent?.holder, fresh.reagents, "[path]: [R.id] belongs to its own holder")

/datum/unit_test/reagent_starting_template_holders_independent

/datum/unit_test/reagent_starting_template_holders_independent/Run()
	var/obj/item/reagent_containers/food/drinks/cans/cola/A = allocate(/obj/item/reagent_containers/food/drinks/cans/cola)
	var/obj/item/reagent_containers/food/drinks/cans/cola/B = allocate(/obj/item/reagent_containers/food/drinks/cans/cola)
	TEST_ASSERT(A.reagents.reagent_list != B.reagents.reagent_list, "two fresh cans have their own reagent lists")
	TEST_ASSERT(A.reagents.get_reagent(REAGENT_ID_COLA) != B.reagents.get_reagent(REAGENT_ID_COLA), "and their own cola")
	A.reagents.remove_reagent(REAGENT_ID_COLA, 10)
	A.reagents.add_reagent(REAGENT_ID_WATER, 5)
	TEST_ASSERT_EQUAL(A.reagents.total_volume, 25, "the written can changed")
	TEST_ASSERT_EQUAL(B.reagents.total_volume, 30, "the other can did not")
	TEST_ASSERT(!B.reagents.has_reagent(REAGENT_ID_WATER), "nor took the water")
	var/obj/item/reagent_containers/food/drinks/cans/cola/C = allocate(/obj/item/reagent_containers/food/drinks/cans/cola)
	TEST_ASSERT_EQUAL(C.reagents.get_reagent_amount(REAGENT_ID_COLA), 30, "a can made after the writes still starts with 30 of cola")
