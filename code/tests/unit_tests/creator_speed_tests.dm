// The character setup's tab answers: every listed tab has a page, nothing a tab shows is built inside its answer (catalogs are built by
// a job, the preview renders on a fresh tick), the pAI and Shadekin settings of the old Game tab are where their players reach them, and
// the preview mannequin keeps its body for an edit that does not change it.

#define CREATOR_TEST_RENDER_KEY "preferences_preview_render"

/// A clientless character on the fixture save with `overrides`, its window on the character setup.
/proc/creator_test_prefs(list/overrides /*: list(text = text) */) as /datum/preferences/test_stub
	var/datum/preferences/test_stub/P = palette_test_prefs(overrides)
	P.set_current_window(PREFERENCE_TAB_CHARACTER_PREFERENCES)
	return P

/// The keys of the widgets in `group` of tab `category`, as the page builder lays them out for this character.
/proc/creator_test_group_keys(datum/preference_middleware/character_setup/setup, category as text, group as text) as /list
	var/list/keys = list()
	for(var/list/page as anything in setup.build_category_structure(category, FALSE))
		for(var/list/page_group as anything in page["groups"])
			if(page_group["group"] != group)
				continue
			for(var/list/item as anything in page_group["items"])
				keys += item["key"]
	return keys

/// Opens the window and walks every tab in each play mode (human, robot, pAI) and for a Shadekin: no tab is listed without a page, no
/// answer builds a catalog (the job does, and the next answer carries it), and no answer is slow.
/datum/unit_test/creator_tabs_walk

/datum/unit_test/creator_tabs_walk/Run()
	var/list/cases = list(
		"human" = list("species" = SPECIES_HUMAN),
		"robot" = list("play_mode" = "robot"),
		"pai" = list("play_mode" = "pai"),
		"shadekin" = list("species" = SPECIES_SHADEKIN),
	)
	for(var/case_name in cases)
		var/datum/preferences/test_stub/P = creator_test_prefs(cases[case_name])
		var/datum/preference_middleware/character_setup/setup = new(P)
		var/mode = P.read_preference(/datum/preference/text/human/play_mode) || "human"
		var/list/index = character_category_index(mode, P)
		TEST_ASSERT(length(index), "[case_name]: the window has tabs")
		TEST_ASSERT(!("game" in index), "[case_name]: there is no Game tab: [json_encode(index)]")
		// The window opens: its first answer builds the open tab's page if it must and starts the job that builds the other pages and
		// the catalogs; the player clicks the tabs after it ran.
		P.open_category = index[1]
		setup.note_category_selected(index[1], "unpooled", TRUE)
		setup.get_ui_data(null, null)
		var/open_deadline = world.time + 30 SECONDS
		UNTIL(!P.catalog_build_running || world.time > open_deadline)
		TEST_ASSERT(P.creator_pages_built_inline <= 1, "[case_name]: only the open tab's page was built in an answer ([P.creator_pages_built_inline])")
		var/pages_inline_at_open = P.creator_pages_built_inline
		var/list/timings = list()
		for(var/category in index)
			TEST_ASSERT_EQUAL(length(setup.build_category_structure(category, FALSE)), 1, "[case_name]: tab [category] has a page")
			P.open_category = category
			setup.note_category_selected(category, "unpooled", TRUE)
			var/list/answer = setup.get_ui_data(null, null)
			TEST_ASSERT_EQUAL(answer["open_category"], category, "[case_name]: the answer shows [category]")
			TEST_ASSERT(!(category in answer["gone_categories"]), "[case_name]: [category] is not called gone")
			TEST_ASSERT_NOTNULL(answer["category_patch"]?[category], "[case_name]: the answer carries [category]'s page")
			timings += "[category] [round(answer["catalog_build_ms"], 0.1)] ms"
			TEST_ASSERT(answer["catalog_build_ms"] < 40, "[case_name]: the answer for [category] took [round(answer["catalog_build_ms"], 0.1)] ms (PREFS_UI_SLOW)")
		TEST_ASSERT_EQUAL(P.creator_catalogs_built_inline, 0, "[case_name]: no answer built a catalog")
		TEST_ASSERT_EQUAL(P.creator_pages_built_inline, pages_inline_at_open, "[case_name]: no tab switch built a page")
		// The catalogs the answers asked for are built by the job; the next answer carries the open tab's.
		var/deadline = world.time + 30 SECONDS
		UNTIL(!P.catalog_build_running || world.time > deadline)
		TEST_ASSERT(!P.catalog_build_running, "[case_name]: the catalog job finished")
		TEST_ASSERT_EQUAL(P.creator_catalogs_built_inline, 0, "[case_name]: still none built inline")
		P.open_category = index[1]
		setup.note_category_selected(index[1], "unpooled", TRUE)
		var/list/after_build = setup.get_ui_data(null, null)
		var/list/patch = after_build["editor_static_patch"]
		var/carried = FALSE
		for(var/editor_key in patch)
			if(!isnull(patch[editor_key]))
				carried = TRUE
		TEST_ASSERT(carried, "[case_name]: once built, the [index[1]] tab's catalogs go out")
		TEST_NOTICE(src, "CREATOR_TABS [case_name]: [P.creator_answers_sent] answers, [P.creator_catalogs_built_in_job] catalogs built by the job, [P.creator_catalogs_built_inline] inline, pages [P.creator_pages_built_in_job] by the job and [P.creator_pages_built_inline] inline; [jointext(timings, ", ")]")
		fdel(P.path)
		qdel(P, TRUE)

/// The old Game tab's settings are where their players reach them, under the same saved keys: the pAI card on Identity in pAI mode only,
/// the Shadekin flicker on Looks for a Shadekin only; ignore shoes has no button and no tab.
/datum/unit_test/creator_game_tab_settings_moved

/datum/unit_test/creator_game_tab_settings_moved/Run()
	var/list/pai_keys = list("Pai_Name", "Pai_Desc", "Pai_Role", "Pai_Ad", "Pai_Comments", "Pai_EyeColor", "Pai_Chassis", "Pai_Emotion")
	var/list/pai_types = list(/datum/preference/text/pai_name, /datum/preference/text/pai_description, /datum/preference/text/pai_role, /datum/preference/text/pai_ad, /datum/preference/text/pai_comments, /datum/preference/color/pai_eye_color, /datum/preference/text/pai_chassis, /datum/preference/text/pai_emotion)
	var/list/flicker_types = list(/datum/preference/color/living/flicker_color, /datum/preference/numeric/living/flicker_time, /datum/preference/numeric/living/flicker_break_chance, /datum/preference/numeric/living/flicker_distance)
	var/list/flicker_keys = list("flicker_color", "flicker_time", "flicker_break_chance", "flicker_distance")
	for(var/i in 1 to length(pai_types))
		var/datum/preference/pref = GLOB.preference_entries[pai_types[i]]
		TEST_ASSERT_EQUAL(pref.savefile_key, pai_keys[i], "[pai_types[i]] keeps its saved key")
	for(var/i in 1 to length(flicker_types))
		var/datum/preference/pref = GLOB.preference_entries[flicker_types[i]]
		TEST_ASSERT_EQUAL(pref.savefile_key, flicker_keys[i], "[flicker_types[i]] keeps its saved key")

	var/datum/preferences/test_stub/pai = creator_test_prefs(list("play_mode" = "pai"))
	var/datum/preference_middleware/character_setup/pai_setup = new(pai)
	var/list/pai_card = creator_test_group_keys(pai_setup, "identity", "pai")
	for(var/datum/preference/pai_type as anything in pai_types)
		var/datum/preference/pref = GLOB.preference_entries[pai_type]
		TEST_ASSERT(pref.savefile_key in pai_card, "a pAI sets [pref.savefile_key] on Identity: [json_encode(pai_card)]")

	var/datum/preferences/test_stub/human = creator_test_prefs(list("species" = SPECIES_HUMAN))
	var/datum/preference_middleware/character_setup/human_setup = new(human)
	TEST_ASSERT(!length(creator_test_group_keys(human_setup, "identity", "pai")), "a human has no pAI card settings")
	TEST_ASSERT(!length(creator_test_group_keys(human_setup, "appearance", "shadekin")), "a human has no flicker settings")

	var/datum/preferences/test_stub/kin = creator_test_prefs(list("species" = SPECIES_SHADEKIN))
	var/datum/preference_middleware/character_setup/kin_setup = new(kin)
	var/list/flicker = creator_test_group_keys(kin_setup, "appearance", "shadekin")
	for(var/key in flicker_keys)
		TEST_ASSERT(key in flicker, "a Shadekin sets [key] on Looks: [json_encode(flicker)]")
	TEST_ASSERT(!length(creator_test_group_keys(kin_setup, "identity", "pai")), "a Shadekin has no pAI card settings")

	var/datum/preference/shoes = GLOB.preference_entries[/datum/preference/toggle/human/ignore_shoes]
	TEST_ASSERT_EQUAL(shoes.savefile_key, "ignore_shoes", "ignore shoes keeps its saved key")
	for(var/datum/preferences/test_stub/P as anything in list(pai, human, kin))
		TEST_ASSERT_NULL(character_pref_page_category(shoes, P, P.read_preference(/datum/preference/text/human/play_mode) || "human"), "ignore shoes is on no page")
		fdel(P.path)
		qdel(P, TRUE)

/// An answer may reach the window before React paints. Test the server's per-shell contract independently.
/datum/unit_test/creator_editor_delivery

/datum/unit_test/creator_editor_delivery/Run()
	var/datum/preferences/test_stub/P = creator_test_prefs(list("species" = SPECIES_HUMAN))
	var/datum/preference_middleware/character_setup/setup = new(P)
	P.open_category = "occupation"
	var/list/first = setup.get_ui_data(null, "first", TRUE)
	TEST_ASSERT(islist(first["editor_data"]["occupation"]), "first window receives occupation data")
	var/list/quiet = setup.get_ui_data(null, "first")
	TEST_ASSERT_NULL(quiet["editor_data"]["occupation"], "unchanged editor omitted")
	var/list/second = setup.get_ui_data(null, "second")
	TEST_ASSERT(islist(second["editor_data"]["occupation"]), "second window has independent delivery")
	P.note_editor_data_changed(/datum/preference/body_markings)
	var/list/unrelated = setup.get_ui_data(null, "first")
	TEST_ASSERT_NULL(unrelated["editor_data"]["occupation"], "markings do not rebuild jobs")
	P.note_editor_data_changed(/datum/preference/player_alt_titles)
	var/list/updated = setup.get_ui_data(null, "first")
	TEST_ASSERT(islist(updated["editor_data"]["occupation"]), "a job title change invalidates its reader")
	var/list/reopened = setup.get_ui_data(null, "first", TRUE)
	TEST_ASSERT(islist(reopened["editor_data"]["occupation"]), "resync resends the editor in a reused shell")
	qdel(setup)
	fdel(P.path)
	qdel(P, TRUE)

/// A tab the window asks for that has no page (selected, prefetched, or left open across a mode change) is named gone in the answer, once.
/datum/unit_test/creator_gone_tab_answered

/datum/unit_test/creator_gone_tab_answered/Run()
	var/datum/preferences/test_stub/P = creator_test_prefs(list("play_mode" = "pai"))
	var/datum/preference_middleware/character_setup/setup = new(P)
	setup.note_category_gone("game", "unpooled", "test")
	LAZYINITLIST(P.prefetch_by_window)
	P.prefetch_by_window["unpooled"] = list("appearance")
	P.open_category = "loadout"
	var/list/answer = setup.get_ui_data(null, null)
	TEST_ASSERT("game" in answer["gone_categories"], "a selected tab with no page is gone: [json_encode(answer["gone_categories"])]")
	TEST_ASSERT("appearance" in answer["gone_categories"], "so is a prefetched one (a pAI has no Looks)")
	TEST_ASSERT("loadout" in answer["gone_categories"], "and the open one a pAI does not have")
	TEST_ASSERT_EQUAL(answer["open_category"], answer["category_index"][1], "the answer opens the first tab")
	TEST_ASSERT(!length(setup.get_ui_data(null, null)["gone_categories"]), "the next answer names nothing gone")
	fdel(P.path)
	qdel(P, TRUE)

/// An edit that changes the preview renders nothing inside the request: it schedules one render on a fresh tick (two edits, one render),
/// and that render keeps the mannequin's body (and an amputated arm) when the edit leaves the body alone; a species change rebuilds it.
/datum/unit_test/creator_preview_deferred

/datum/unit_test/creator_preview_deferred/Run()
	var/datum/preferences/test_stub/P = creator_test_prefs(list("species" = SPECIES_HUMAN))
	var/datum/preference_editor/organs/organs = GLOB.preference_editors_by_key["organs"]
	TEST_ASSERT_EQUAL(organs.handle_action(P, "set_external_status", list("limb" = BP_L_ARM, "status" = "amputated"), null), PREF_UPDATE_ACCEPTED, "the left arm is amputated")
	cancel_after(P, CREATOR_TEST_RENDER_KEY)
	var/prepared_generation = P.preview_generation
	var/prepared_count = P.previews_rendered
	P.render_preview(prepare_only = TRUE)
	TEST_ASSERT_EQUAL(P.preview_generation, prepared_generation, "cold preparation submitted no images")
	TEST_ASSERT_EQUAL(P.previews_rendered, prepared_count, "the preparation step is not a render")
	var/obj/item/organ/external/prepared_chest = P.mannequin_body?.organs_by_name?[BP_TORSO]
	var/started = TICK_USAGE_REAL
	P.render_requested_preview()
	var/first_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	var/mob/living/carbon/human/dummy/mannequin/M = get_mannequin(P.client_ckey)
	var/obj/item/organ/external/chest = M.organs_by_name[BP_TORSO]
	if(prepared_chest)
		TEST_ASSERT_EQUAL(chest, prepared_chest, "the prepared human keeps its original torso")
	var/obj/item/organ/external/arm = M.organs_by_name[BP_L_ARM]
	TEST_ASSERT(!arm || arm.is_stump(), "the arm is gone from the mannequin")

	var/rendered = P.previews_rendered
	var/generation = P.preview_generation
	P.update_preference_by_type(/datum/preference/color/human/hair_color, "#123456")
	P.update_preference_by_type(/datum/preference/color/human/eyes_color, "#654321")
	TEST_ASSERT_EQUAL(P.previews_rendered, rendered, "the edits rendered nothing inside their requests")
	TEST_ASSERT_EQUAL(P.preview_generation, generation, "no render started")
	TEST_ASSERT(after_pending(P, CREATOR_TEST_RENDER_KEY), "one render is scheduled")
	cancel_after(P, CREATOR_TEST_RENDER_KEY)
	started = TICK_USAGE_REAL
	P.render_requested_preview()
	var/kept_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	TEST_ASSERT_EQUAL(P.previews_rendered, rendered + 1, "two edits, one render")
	TEST_ASSERT_EQUAL(M.organs_by_name[BP_TORSO], chest, "a colour edit keeps the mannequin's body")
	arm = M.organs_by_name[BP_L_ARM]
	TEST_ASSERT(!arm || arm.is_stump(), "and the amputated arm stays amputated")

	P.update_preference_by_type(/datum/preference/choiced/species, SPECIES_TAJARAN)
	cancel_after(P, CREATOR_TEST_RENDER_KEY)
	started = TICK_USAGE_REAL
	P.render_requested_preview()
	var/rebuilt_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	TEST_ASSERT_EQUAL(M.species?.name, SPECIES_TAJARAN, "a species change rebuilds the body as the new species")
	TEST_ASSERT_NOTEQUAL(M.organs_by_name[BP_TORSO], chest, "with new parts")
	TEST_NOTICE(src, "CREATOR_PREVIEW first render [round(first_ms, 0.1)] ms, colour edit (body kept) [round(kept_ms, 0.1)] ms, species change (body rebuilt) [round(rebuilt_ms, 0.1)] ms")
	var/deadline = world.time + 15 SECONDS
	UNTIL((!P.preview_jobs_in_flight && !P.data_push_pending) || world.time > deadline)
	fdel(P.path)
	qdel(P, TRUE)

#undef CREATOR_TEST_RENDER_KEY
