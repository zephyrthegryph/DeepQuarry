/// The inventory of the Preferences tab of character setup (prefs_tab_inventory.json beside the tab's TSX): every control the tab
/// offered before its redesign, by the server action or saved key it sends. The TSX test checks each has a row on the tab; this
/// checks the server side of the same list in every play mode: nothing the server offers is missing from it, nothing in it is gone
/// from the server, and an old toggle said to be merged into a consent mechanic changes that mechanic's own stored setting.
#define PREFS_TAB_INVENTORY_FILE "tgui/packages/tgui/interfaces/fluffstation/PreferencesMenu/editors/prefsTab/prefs_tab_inventory.json"

/datum/unit_test/prefs_tab_inventory

/datum/unit_test/prefs_tab_inventory/Run()
	var/list/inventory = json_decode(file2text(PREFS_TAB_INVENTORY_FILE))
	TEST_ASSERT(islist(inventory) && islist(inventory["entries"]), "the inventory reads as JSON")
	var/list/entries = inventory["entries"]
	var/list/actions = list()
	var/list/adult = list()
	var/list/mechanics = list()
	var/list/pref_keys = list()
	for(var/list/entry as anything in entries)
		switch(entry["kind"])
			if("vore_action")
				actions += entry["action"]
			if("adult")
				adult += entry["pref"]
			if("mechanic")
				mechanics += entry["mechanic"]
			if("pref")
				pref_keys[entry["key"]] = entry["modes"] || inventory["modes"]
	TEST_NOTICE(src, "prefs_tab_inventory: [length(entries)] controls ([length(actions)] vore actions, [length(adult)] adult, [length(mechanics)] mechanics, [length(pref_keys)] prefs)")

	// The same sets as the server's: a new action, setting or mechanic must be added to the inventory, a removed one taken out.
	TEST_ASSERT_EQUAL(json_encode(sortList(actions.Copy())), json_encode(sortList(GLOB.vore_pref_actions.Copy())), "the inventory's vore actions are the tab's (GLOB.vore_pref_actions)")
	TEST_ASSERT_EQUAL(json_encode(sortList(adult.Copy())), json_encode(sortList(assoc_to_keys(GLOB.adult_content_prefs))), "the inventory's adult settings are the tab's")
	TEST_ASSERT_EQUAL(json_encode(sortList(mechanics.Copy())), json_encode(sortList(assoc_to_keys(GLOB.pref_mechanics))), "the inventory's mechanics are the consent mechanics")

	// Every play mode shows both editors and the character preferences the inventory offers it.
	for(var/mode in inventory["modes"])
		var/datum/preferences/test_stub/prefs = palette_test_prefs(mode == "human" ? null : list("play_mode" = mode))
		var/datum/preference_middleware/character_setup/setup = new(prefs)
		var/list/editors = list()
		var/list/widgets = list()
		for(var/list/page as anything in setup.build_category_structure("preferences", FALSE))
			for(var/list/group as anything in page["groups"])
				for(var/list/item as anything in group["items"])
					if(item["type"] == "editor")
						editors += item["key"]
					else
						widgets += item["key"]
		fdel(prefs.path)
		TEST_ASSERT("vore_prefs" in editors, "[mode] mode: the tab has the vore preferences ([json_encode(editors)])")
		TEST_ASSERT("vore_rules" in editors, "[mode] mode: the tab has the consent settings and rules ([json_encode(editors)])")
		for(var/key in pref_keys)
			var/list/modes = pref_keys[key]
			if(mode in modes)
				TEST_ASSERT(key in widgets, "[mode] mode: [key] is on the tab ([json_encode(widgets)])")
			else
				TEST_ASSERT(!(key in widgets), "[mode] mode: [key] is not offered, as the inventory says")
		TEST_NOTICE(src, "prefs_tab_inventory: [mode] mode has editors [json_encode(editors)] and prefs [json_encode(widgets)]")

	// An old toggle merged into a mechanic changes that mechanic's stored setting: they are one decision, so one control.
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/datum/preference_editor/vore_prefs/editor = GLOB.preference_editors_by_key["vore_prefs"]
	var/datum/vore_look/panel = H.vore_panel_ensure()
	var/list/read = panel.get_preference_data(H)
	for(var/list/entry as anything in entries)
		if(entry["kind"] != "vore_action")
			continue
		var/reads = entry["reads"]
		if(!findtext(reads, ".") && !findtext(reads, "|"))
			TEST_ASSERT(reads in read, "[entry["action"]] reads [reads], which the tab's data carries")
		var/list/merged = entry["merged_into"]
		if(!length(merged))
			continue
		var/list/before = list()
		for(var/id in merged)
			before[id] = pref_setting(H, id)
		TEST_ASSERT_EQUAL(editor.apply_action(H, entry["action"], list()), PREF_UPDATE_ACCEPTED, "[entry["action"]] is accepted")
		var/changed = FALSE
		for(var/id in merged)
			if(pref_setting(H, id) != before[id])
				changed = TRUE
		TEST_ASSERT(changed, "[entry["action"]] changes the setting of [json_encode(merged)]: the same stored decision")

	// A control moved off the tab to the belly editor (moved_to "belly_editor"): each side it names is set on a belly through the same
	// action, and the selected belly's option data (the belly editor's) shows it there.
	var/made_belly = FALSE
	for(var/list/entry as anything in entries)
		if(entry["moved_to"] != "belly_editor")
			continue
		TEST_ASSERT(!length(entry["rows"]), "[entry["action"]] moved to the belly editor has no row on the tab")
		if(!made_belly)
			op_ui_act(H, panel, "newbelly", list("val" = "Inventory Belly"))
			made_belly = TRUE
		var/obj/belly/target = vore_spont_test_belly(H, "Inventory Belly")
		TEST_ASSERT_NOTNULL(target, "a belly to hold the moved control")
		set_vore_selected(H, target)
		op_ui_act(H, panel, "change_vore_tab", list("tab" = 2)) // the Options sub-tab, where the belly editor shows it
		for(var/side in entry["belly_sides"])
			TEST_ASSERT_EQUAL(editor.apply_action(H, entry["action"], list("attribute" = side, "val" = target.name)), PREF_UPDATE_ACCEPTED, "[entry["action"]] [side] is accepted")
		var/list/shown = panel.get_selected_data(H)?["belly_option_data"]?["spont_sides"]
		TEST_ASSERT_EQUAL(json_encode(shown), json_encode(entry["belly_sides"]), "the belly editor shows every side of [entry["action"]] on the belly")

#undef PREFS_TAB_INVENTORY_FILE
