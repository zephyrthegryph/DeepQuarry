/// Every body marking a player can pick sits in one of the picker's categories and draws on each body part it lists:
/// the part's icon state exists in its icon (and in the digitigrade icon for a leg or foot when it takes digitigrade legs),
/// and every category holds at least one marking.
/datum/unit_test/dq_marking_catalog_valid

/datum/unit_test/dq_marking_catalog_valid/Run()
	var/list/categories = MARKING_CATEGORIES
	var/list/used = list()
	TEST_ASSERT(length(GLOB.body_marking_styles_list) > 0, "the marking catalog is built")
	for(var/name in GLOB.body_marking_styles_list)
		var/datum/sprite_accessory/marking/M = GLOB.body_marking_styles_list[name]
		TEST_ASSERT(M.category in categories, "[name] ([M.type]) has a picker category (it has [json_encode(M.category)])")
		used[M.category] = TRUE
		TEST_ASSERT(LAZYLEN(M.body_parts), "[name] ([M.type]) lists the body parts it draws on")
		for(var/part in M.body_parts)
			TEST_ASSERT(icon_exists(M.icon, "[M.icon_state]-[part]"), "[name] ([M.type]) has its [part] sprite: [M.icon_state]-[part] in [M.icon]")
			if((part in list(BP_L_LEG, BP_R_LEG, BP_L_FOOT, BP_R_FOOT)) && (M.digitigrade_acceptance & MARKING_DIGITIGRADE_ONLY))
				TEST_ASSERT(icon_exists(M.digitigrade_icon, "[M.icon_state]-[part]"), "[name] ([M.type]) has its digitigrade [part] sprite: [M.icon_state]-[part] in [M.digitigrade_icon]")
	for(var/category in categories)
		TEST_ASSERT(used[category], "the category [category] holds at least one marking")

/// A saved character keeps its markings across the catalog's renames and merges: every old id resolves to a marking that
/// exists, the draw order stays, a renamed marking keeps its zones and colours, and a marking merged into a larger one
/// keeps the parts it covered while the parts it did not cover come in hidden.
/datum/unit_test/dq_marking_saved_ids_resolve

/datum/unit_test/dq_marking_saved_ids_resolve/Run()
	var/list/renames = GLOB.body_marking_renames
	TEST_ASSERT(length(renames) > 0, "the rename table is not empty")
	for(var/old_id in renames)
		TEST_ASSERT(!(old_id in GLOB.body_marking_styles_list), "the old id [old_id] is no longer a marking of its own")
		TEST_ASSERT(renames[old_id] in GLOB.body_marking_styles_list, "the old id [old_id] maps to a real marking ([renames[old_id]])")
	// Every current id loads unchanged.
	for(var/name in GLOB.body_marking_styles_list)
		TEST_ASSERT(!(name in renames), "the current marking [name] is not renamed away")

	// A rename: same zones, same colours.
	var/old_rename = "mole whiskers"
	var/new_rename = renames[old_rename]
	TEST_ASSERT_EQUAL(new_rename, "Mole Whiskers", "the lower-case name was fixed")
	// A merge: the head-only half of a panel set joins the whole set.
	var/old_head = "RACS Spectre FBP Panels (head)"
	var/full = renames[old_head]
	TEST_ASSERT_EQUAL(full, "RACS Spectre FBP Panels", "the head half maps to the whole panel set")
	var/list/saved = list()
	saved["Blush"] = list(BP_HEAD = list("on" = TRUE, "color" = "#111111"), "color" = "#111111")
	saved[old_rename] = list(BP_HEAD = list("on" = TRUE, "color" = "#222222"), "color" = "#222222")
	saved[old_head] = list(BP_HEAD = list("on" = TRUE, "color" = "primary"), "color" = "primary")
	saved["Not A Marking"] = list("color" = "#333333")
	var/list/migrated = migrate_saved_body_markings(saved)
	TEST_ASSERT_EQUAL(migrated[1], "Blush", "an unchanged marking stays first")
	TEST_ASSERT_EQUAL(migrated[2], new_rename, "the renamed marking keeps its place")
	TEST_ASSERT_EQUAL(migrated[3], full, "the merged marking keeps its place")
	TEST_ASSERT(!(old_rename in migrated) && !(old_head in migrated), "no old id is left")
	TEST_ASSERT_EQUAL(migrated[new_rename][BP_HEAD]["color"], "#222222", "the renamed marking keeps its colour")
	TEST_ASSERT(migrated[new_rename][BP_HEAD]["on"], "the renamed marking stays shown")
	var/datum/sprite_accessory/marking/full_style = GLOB.body_marking_styles_list[full]
	for(var/part in full_style.body_parts)
		TEST_ASSERT(islist(migrated[full][part]), "the merged marking has its [part] zone")
		if(part == BP_HEAD)
			TEST_ASSERT(migrated[full][part]["on"], "the head the old marking covered stays shown")
			TEST_ASSERT_EQUAL(migrated[full][part]["color"], "primary", "the head keeps its palette link")
		else
			TEST_ASSERT(!migrated[full][part]["on"], "[part], which the old marking did not cover, comes in hidden")

	// Both halves of a split set saved: one entry, each half's shown zones kept.
	var/list/both = migrate_saved_body_markings(list(
		"Ward - Spirit FBP Panels (body)" = list(BP_TORSO = list("on" = TRUE, "color" = "#00ff00"), "color" = "#00ff00"),
		"Ward - Spirit FBP Panels (head)" = list(BP_HEAD = list("on" = TRUE, "color" = "#0000ff"), "color" = "#0000ff"),
	))
	TEST_ASSERT_EQUAL(length(both), 1, "the two halves become one marking")
	TEST_ASSERT_EQUAL(both["Ward - Spirit FBP Panels"][BP_TORSO]["color"], "#00ff00", "the body half keeps its colour")
	TEST_ASSERT_EQUAL(both["Ward - Spirit FBP Panels"][BP_HEAD]["color"], "#0000ff", "the head half keeps its colour")
	TEST_ASSERT(both["Ward - Spirit FBP Panels"][BP_HEAD]["on"], "the head half stays shown")

	// A zone the marking no longer draws on is dropped.
	var/list/trimmed = migrate_saved_body_markings(list(
		"Bony Arm Plates" = list(BP_L_ARM = list("on" = TRUE, "color" = "#123456"), BP_L_HAND = list("on" = TRUE, "color" = "#123456"), "color" = "#123456"),
	))
	TEST_ASSERT(islist(trimmed["Bony Arm Plates"][BP_L_ARM]), "the arm zone stays")
	TEST_ASSERT(!(BP_L_HAND in trimmed["Bony Arm Plates"]), "the hand zone, which has no sprite, is dropped")

	// Loading through the preference: an old save resolves, and the sanitiser keeps it.
	var/datum/preference/body_markings/pref = GLOB.preference_entries[/datum/preference/body_markings]
	var/datum/preferences/dq_test_stub/P = allocate(/datum/preferences/dq_test_stub)
	var/list/old_save = list()
	old_save[old_head] = list(BP_HEAD = list("on" = TRUE, "color" = "#abcdef"), "color" = "#abcdef")
	var/list/loaded = pref.pref_deserialize(old_save, P)
	loaded = pref.sanitize(loaded, P)
	TEST_ASSERT(full in loaded, "an old save's merged marking survives loading and sanitising")
