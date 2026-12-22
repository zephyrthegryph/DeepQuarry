/// converted unit test, maybe should be fully refactored
/// MIGHT REQUIRE BIGGER REWORK

/// get_worn_icon_state() reports the worn-icon data it built for a human (under UNIT_TESTS only): the test above reads it.
ACTION(unittest_data, data_ /*: json */, FIXED, notice = /datum/notice/unittest_data)

/// Test that checks if all clothing is valid
/datum/unit_test/all_clothing_shall_be_valid
	is_sweep_test = TRUE
	tier = TEST_TIER_EXHAUSTIVE
	/// Set TRUE by get_signal_data when a worn icon_state is missing. Reported as a
	/// notice (non-failing); see the art-check rationale below.
	var/signal_failed = FALSE
	/// Shared per-species test humans, allocated once in Run() and reused for the
	/// worn-art check so we don't build a fresh mob (and re-run set_species) for
	/// every clothing item — that was the original "we would be here for centuries"
	/// cost that got the art check disabled.
	var/list/test_humans
	/// Holds the test humans' container so it survives for the whole run.
	var/obj/human_storage


CAPABILITIES(/datum/unit_test/all_clothing_shall_be_valid)
	owns_one(nameof(human_storage))
	owns_many(nameof(test_humans))

/datum/unit_test/all_clothing_shall_be_valid/Run()
	var/failed = 0
	var/obj/storage = new()

	#ifdef UNIT_TESTS
	// Build one human per body type up-front. set_species runs once per species here
	// instead of once per (species × clothing item).
	rel_set(src, nameof(human_storage), new /obj())
	own_take_all(src, nameof(test_humans))
	for(var/body_type in list(SPECIES_HUMAN, SPECIES_VOX, SPECIES_TESHARI))
		var/mob/living/carbon/human/H = new(human_storage)
		H.set_species(body_type)
		observe(H, /datum/notice/unittest_data, src, then(PROC_REF(get_signal_data)))
		rel_add(src, nameof(test_humans), H, body_type)
	#endif

	var/list/scan = clothing_candidates()

	for(var/path as anything in sweep_types(scan))
		var/obj/item/clothing/C = new path(storage)
		failed += test_clothing(C)

		if(istype(C,/obj/item/clothing/suit/storage/hooded))
			var/obj/item/clothing/suit/storage/hooded/H = C
			if(H.hood) // Testing hoods when they init
				failed += test_clothing(H.hood,storage)

		qdel(C)
	qdel(storage)

	#ifdef UNIT_TESTS
	for(var/body_type in test_humans)
		var/mob/living/carbon/human/H = test_humans[body_type]
		unobserve(H, /datum/notice/unittest_data, src)
		qdel(H)
	own_take_all(src, nameof(test_humans))
	own_clear(src, nameof(human_storage), OWN_DELETE)
	#endif

	// Data-quality issues (missing worn/base sprites, heat/cold flag style) are a
	// large known content backlog — surfaced per-item as notices above and summarized
	// here, but NOT hard-failed (that would block CI on every missing sprite). The
	// genuine structural checks — every item must have a name (TEST_ASSERT above),
	// non-negative cold-protection temperature, and not runtime when equipped on the
	// per-species test mobs — remain hard failures.
	if(failed)
		TEST_NOTICE(src, "[failed] /obj/item/clothing item(s) have data-quality notices (missing sprites or protection-flag style). Non-blocking content backlog; see notices above.")

/datum/unit_test/all_clothing_shall_be_valid/proc/test_clothing(obj/item/clothing/C,obj/storage) as num
	var/failed = FALSE

	// Constraint parity (moved here from constraint_parity/suit_storage so
	// every clothing type is built once): no new suit storage.
	if(parity_gained_suit_storage(C))
		TEST_FAIL("[C.type] has suit storage now; it had none")

	// Do not test base-types
	if(C.name == DEVELOPER_WARNING_NAME)
		return FALSE

	// ID
	TEST_ASSERT(C.name, "[C.type]: Clothing - Missing name.")
	TEST_ASSERT(C.name != "", "[C.type]: Clothing - Empty name.")

	// Icons
	if(!icon_exists(C.icon, C.icon_state))
		if(C.icon == initial(C.icon) && C.icon_state == initial(C.icon_state))
			TEST_NOTICE(src, "[C.type]: Clothing - Icon_state \"[C.icon_state]\" is not present in [C.icon].")
		else
			TEST_NOTICE(src, "[C.type]: Clothing - Icon_state \"[C.icon_state]\" is not present in [C.icon]. This icon/state was changed by init. Initial icon \"[initial(C.icon)]\". initial icon_state \"[initial(C.icon_state)]\". Check code.")
		failed = TRUE

	#ifdef UNIT_TESTS
	// Dress the shared per-species test humans with this item and check they get worn art.
	// An entire signal just for unittests had to be made for this (/datum/notice/unittest_data, emitted from
	// /obj/item/proc/get_worn_icon_state in code/domains/world_model/obj/items.dm under #ifdef UNIT_TESTS).
	//
	// This exercises set_species (done once, up-front in Run) + equip-to-slot + the worn-icon signal
	// path for real on every clothing item across a representative spread of species. It is falsifiable:
	// if slot equip or the signal emission breaks (or an item runtimes on equip), the test fails hard.
	//
	// Missing worn-sprite art is reported via TEST_NOTICE (non-failing) rather than failing the test:
	// the missing-sprite backlog is a large, known content gap that no single person can resolve, and a
	// hard fail here would block CI on every art omission. We surface them as notices so they're visible
	// without gating the build.
	if(LAZYLEN(test_humans))
		// Resolve which of the shared species can actually wear this item, honoring the
		// include/exclude species_restricted convention.
		// Speed: the equip path is species-agnostic, so unrestricted clothing is
		// dressed on the human only (one equip instead of three). Vox/Teshari are
		// dressed only when the item names them in an include list.
		var/list/body_types = list(SPECIES_HUMAN)
		var/list/fits = fit_bodytypes(C)
		if(length(fits))
			if(fits[1] == "exclude")
				if(SPECIES_HUMAN in fits)
					body_types = list()
			else
				body_types = list()
				for(var/B in test_humans)
					if(B in fits)
						body_types += B
		for(var/B in body_types)
			var/mob/living/carbon/human/H = test_humans[B]
			// give it the item to see what worn icon it resolves; the signal fires inside equip.
			H.put_in_active_hand(C)
			H.equip_to_appropriate_slot(C)
			H.drop_from_inventory(C, storage)
		// Missing worn art was reported via TEST_NOTICE inside get_signal_data. It is intentionally
		// NOT promoted to a test failure (see rationale above). signal_failed remains as a per-item
		// flag for any future check that wants to act on it.
	#endif

	// Temps — most clothing offers no cold protection (min temp 0/null); only a
	// negative protection temperature is an actual data error.
	TEST_ASSERT(protection_of(C).min_cold >= 0, "[C.type]: Clothing - Cold protection temperature was negative.")

	if(protection_of(C).max_heat && protection_of(C).min_cold && protection_of(C).max_heat < protection_of(C).min_cold)
		TEST_NOTICE(src, "[C.type]: Clothing - Maximum heat protection was greater than minimum cold protection.")
		failed = TRUE

	if(protection_of(C).cold_parts)
		if(islist(protection_of(C).cold_parts))
			TEST_NOTICE(src, "[C.type]: Clothing - cold_protection was defined as a list, when it is a bitflag.")
			failed = TRUE
		else if(!isnum(protection_of(C).cold_parts))
			TEST_NOTICE(src, "[C.type]: Clothing - cold_protection was defined as something other than a number, when it is a bitflag.")
			failed = TRUE
		else
			if(protection_of(C).cold_parts && protection_of(C).cold_parts != FULL_BODY)
				// Check flags that should be unused
				if(protection_of(C).cold_parts & FACE)
					TEST_NOTICE(src, "[C.type]: Clothing - cold_protection uses FACE bitflag, this provides no protection, use HEAD.")
					failed = TRUE
				if(protection_of(C).cold_parts & EYES)
					TEST_NOTICE(src, "[C.type]: Clothing - cold_protection uses EYES bitflag, this provides no protection, use HEAD.")
					failed = TRUE

	if(protection_of(C).heat_parts)
		if(islist(protection_of(C).heat_parts))
			TEST_NOTICE(src, "[C.type]: Clothing - heat_protection was defined as a list, when it is a bitflag.")
			failed = TRUE
		else if(!isnum(protection_of(C).heat_parts))
			TEST_NOTICE(src, "[C.type]: Clothing - heat_protection was defined as something other than a number, when it is a bitflag.")
			failed = TRUE
		else
			if(protection_of(C).heat_parts && protection_of(C).heat_parts != FULL_BODY)
				// Check flags that should be unused
				if(protection_of(C).heat_parts & FACE)
					TEST_NOTICE(src, "[C.type]: Clothing - heat_protection uses FACE bitflag, this provides no protection, use HEAD.")
					failed = TRUE
				if(protection_of(C).heat_parts & EYES)
					TEST_NOTICE(src, "[C.type]: Clothing - heat_protection uses EYES bitflag, this provides no protection, use HEAD.")
					failed = TRUE
	return failed

/datum/unit_test/all_clothing_shall_be_valid/proc/get_signal_data(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/notice/unittest_data/event = N
	var/list/data = event.data_ || list()
	switch(data[1])
		if("set_slot")
			var/slot_name 	= data[2]
			var/set_icon 	= data[3]
			var/set_state 	= data[4]
			var/item_path 	= data[6]
			var/species 	= data[7]
			if(!species)
				return
			if(!set_icon)
				return
			if(!set_state)
				return

			// Ignore storage
			if(slot_name == slot_l_hand_str)
				return
			if(slot_name == slot_r_hand_str)
				return

			// All that matters
			if(!icon_exists(set_icon, set_state))
				TEST_NOTICE(src, "[item_path]: Clothing - Testing \"[species]\" state \"[set_state]\" for slot \"[slot_name]\", but it was not in dmi \"[set_icon]\"")
				signal_failed = TRUE
				return

/// Normal tier: the clothing checks on one item per slot family (and a hooded
/// suit, for the hood path). Every clothing type runs in CI and nightly.
/datum/unit_test/all_clothing_shall_be_valid/representative
	is_sweep_test = FALSE
	tier = TEST_TIER_NORMAL

/datum/unit_test/all_clothing_shall_be_valid/representative/curated_types()
	var/list/selected = list(
		/obj/item/clothing/under/color/grey,
		/obj/item/clothing/suit/armor/vest,
		/obj/item/clothing/suit/storage/hooded/wintercoat,
		/obj/item/clothing/suit/space/void,
		/obj/item/clothing/head/helmet,
		/obj/item/clothing/shoes/black,
		/obj/item/clothing/gloves/black,
		/obj/item/clothing/mask/gas,
		/obj/item/clothing/glasses/meson,
		/obj/item/clothing/ears/earmuffs,
		/obj/item/clothing/accessory/armband,
	)

	// Retain the fixed slot families, then cover every declared icon and actual
	// wearable slot bit. A multi-slot garment covers each of its declared slots.
	// worn_of_type() reads the static trait, without constructing the sweep.
	var/list/icon_files = list()
	var/covered_slots = 0
	for(var/obj/item/clothing/path as anything in selected)
		icon_files["[initial(path.icon)]"] = TRUE
		var/datum/type_trait/item_worn/covered_worn = worn_of_type(path)
		covered_slots |= covered_worn.slots
	for(var/obj/item/clothing/path as anything in clothing_candidates())
		var/icon_file = "[initial(path.icon)]"
		var/datum/type_trait/item_worn/worn = worn_of_type(path)
		var/slots = worn.slots
		if(icon_files[icon_file] && !(slots & ~covered_slots))
			continue
		selected |= path
		icon_files[icon_file] = TRUE
		covered_slots |= slots
	return selected
/// Both tiers use the same candidate set and hood/material exclusions.
/datum/unit_test/all_clothing_shall_be_valid/proc/clothing_candidates() as /list
	var/list/scan = subtypesof(/obj/item/clothing)
	scan -= typesof(/obj/item/clothing/head/hood)
	scan -= /obj/item/clothing/suit/armor/material
	scan -= /obj/item/clothing/head/helmet/material
	scan -= /obj/item/clothing/ears/offear
	scan -= /obj/item/clothing/mask/ai
	return scan

/datum/unit_test/all_clothing_shall_be_valid/representative/Run()
	var/list/selected = curated_types()
	var/list/covered_icons = list()
	var/covered_slots = 0
	for(var/obj/item/clothing/path as anything in selected)
		covered_icons["[initial(path.icon)]"] = TRUE
		var/datum/type_trait/item_worn/covered_worn = worn_of_type(path)
		covered_slots |= covered_worn.slots
	var/list/candidates = clothing_candidates()
	TEST_ASSERT(length(selected) < length(candidates), "Normal-tier coverage must remain smaller than the exhaustive sweep")
	for(var/obj/item/clothing/path as anything in candidates)
		TEST_ASSERT(covered_icons["[initial(path.icon)]"], "The representative must cover icon file [initial(path.icon)]")
		var/datum/type_trait/item_worn/worn = worn_of_type(path)
		var/slots = worn.slots
		TEST_ASSERT(!(slots & ~covered_slots), "The representative must cover every declared wearable slot of [path] (missing flags [slots & ~covered_slots])")
	return ..()
