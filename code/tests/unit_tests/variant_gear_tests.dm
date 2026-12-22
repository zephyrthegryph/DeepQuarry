// The neck gaiter loadout picker offers the gaiter family's variants (code/content/gear/loadout_mask.dm), and a loadout saved when the picker
// was a type list (the name of a subtype) or a key still loads.

/// The index of the picker's variant tweak in `G`'s tweaks (0 when it has none).
/proc/test_variant_tweak_index(datum/gear/G) as num
	for(var/i in 1 to length(G.gear_tweaks))
		if(istype(LAZYACCESS(G.gear_tweaks, i), /datum/gear_tweak/variant))
			return i
	return 0

/datum/unit_test/webbing_picker_sync

/datum/unit_test/webbing_picker_sync/Run()
	var/datum/gear/G = GLOB.gear_datums["webbing selector"]
	TEST_ASSERT_NOTNULL(G, "webbing selector is registered")
	var/ti = test_variant_tweak_index(G)
	TEST_ASSERT(ti > 0, "webbing has a selector")
	var/datum/gear_tweak/gt = G.gear_tweaks[ti]
	TEST_ASSERT_EQUAL(gear_tweak_kind(gt), "choice", "webbing uses inline choices")
	TEST_ASSERT(gear_tweak_affects_preview(gt), "selection refreshes mannequin")
	var/datum/preference_editor/loadout/editor = GLOB.preference_editors_by_key["loadout"]
	var/datum/preferences/loadout_test_stub/p = new()
	editor.handle_action(p, "set_loadout_key", list("key" = "_default"), null)
	editor.handle_action(p, "set_body_slot", list("body_slot" = G.slot, "gear" = G.display_name), null)
	var/list/expected = list("webbing vest, brown" = /obj/item/clothing/accessory/storage/brown_vest, "webbing vest, black" = /obj/item/clothing/accessory/storage/black_vest)
	for(var/choice in expected)
		var/result = editor.handle_action(p, "set_tweak_value", list("gear" = G.display_name, "tweak" = ti, "value" = choice), null)
		TEST_ASSERT_EQUAL(result, PREF_UPDATE_ACCEPTED, "accepted [choice]")
		var/list/ui = editor.build_ui_data(p)
		var/list/kit = p.get_loadout_for_job(JOB_INTERN)
		var/obj/item/made = G.spawn_item(containment_floor(), kit[G.display_name])
		TEST_ASSERT(istype(made, expected[choice]), "inherited kit spawns [choice]")
		TEST_ASSERT_EQUAL(ui["icon_data_by_item"][G.display_name]["icon_state"], made.icon_state, "slot tracks [choice]")
		TEST_ASSERT_EQUAL(ui["tweak_meta_by_item"][G.display_name]["[ti]"], choice, "dropdown tracks [choice]")
		qdel(made)
	var/list/merged = p.get_merged_loadout(JOB_INTERN)
	TEST_ASSERT(merged["inherited"][G.display_name], "jobs with no picks inherit default webbing")
	qdel(p, TRUE)

/datum/unit_test/gaiter_picker_spawns_variants

/datum/unit_test/gaiter_picker_spawns_variants/Run()
	var/datum/gear/G = GLOB.gear_datums["neck gaiter selection"]
	TEST_ASSERT_NOTNULL(G, "the gaiter picker is in the loadout")
	var/ti = test_variant_tweak_index(G)
	TEST_ASSERT(ti > 0, "the picker has a variant tweak")
	var/datum/gear_tweak/variant/gt = G.gear_tweaks[ti]
	var/turf/T = containment_floor()
	var/obj/item/clothing/accessory/gaiter/base_type = /obj/item/clothing/accessory/gaiter
	var/base_name = initial(base_type.name)
	TEST_ASSERT(base_name in gt.valid_variants, "the plain gaiter is offered")
	TEST_ASSERT_NULL(gt.valid_variants[base_name], "the plain gaiter has no variant key")
	var/list/table = GLOB.variants_accessory_gaiter
	var/spawned = 0
	for(var/key in table)
		var/list/row = table[key]
		var/shown = row["name"] || key
		TEST_ASSERT_EQUAL(gt.valid_variants[shown], key, "[shown] is offered as variant [key]")
		var/obj/item/clothing/accessory/gaiter/made = G.spawn_item(T, list("[ti]" = shown))
		TEST_ASSERT(istype(made, /obj/item/clothing/accessory/gaiter), "[shown] spawns a gaiter")
		TEST_ASSERT_EQUAL(made.name, shown, "[shown] spawns with its row's name")
		qdel(made)
		spawned++
	TEST_ASSERT(spawned > 0, "some variants were spawned")
	var/obj/item/clothing/accessory/gaiter/plain = G.spawn_item(T, list("[ti]" = base_name))
	TEST_ASSERT_EQUAL(plain.name, base_name, "the plain gaiter spawns plain")
	qdel(plain)

/datum/unit_test/gaiter_picker_migrates_old_saves

/datum/unit_test/gaiter_picker_migrates_old_saves/Run()
	var/datum/gear/G = GLOB.gear_datums["neck gaiter selection"]
	var/ti = test_variant_tweak_index(G)
	TEST_ASSERT(ti > 0, "the picker has a variant tweak")
	var/list/row = GLOB.variants_accessory_gaiter["tan"]
	var/tan_name = row["name"]
	var/list/meta = list("[ti]" = "tan")
	gear_tweaks_migrate_meta(G, meta)
	TEST_ASSERT_EQUAL(meta["[ti]"], tan_name, "a saved variant key becomes the name the picker shows")
	meta = list("[ti]" = uppertext(tan_name))
	gear_tweaks_migrate_meta(G, meta)
	TEST_ASSERT_EQUAL(meta["[ti]"], tan_name, "a name in other capitalization becomes the picker's")
	meta = list("[ti]" = "black half-mask")
	gear_tweaks_migrate_meta(G, meta)
	TEST_ASSERT_EQUAL(meta["[ti]"], "black half-mask", "a name the picker shows stays")
	meta = list("[ti]" = "no such gaiter ever")
	gear_tweaks_migrate_meta(G, meta)
	TEST_ASSERT_EQUAL(meta["[ti]"], "no such gaiter ever", "an unknown value is left for the tweak to ignore")
	var/list/again = meta.Copy()
	gear_tweaks_migrate_meta(G, again)
	TEST_ASSERT_EQUAL(json_encode(again), json_encode(meta), "migrating twice changes nothing")

	// Through the load path.
	var/datum/preference/gear_list/pref = GLOB.preference_entries[/datum/preference/gear_list]
	var/list/entry = list()
	entry[G.display_name] = list("[ti]" = "tan")
	var/list/clean = pref.sanitize(list("_default" = entry), null)
	TEST_ASSERT_EQUAL(clean["_default"][G.display_name]["[ti]"], tan_name, "loading a saved loadout migrates the picker's value")
